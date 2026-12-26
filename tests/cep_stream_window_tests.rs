// Copyright (c) 2026 the Sarita project authors

//! Comprehensive integration tests for Complex Event Processing (CEP) streams and windows.

#![allow(clippy::float_cmp, clippy::cast_lossless)]

use sarita_stream::parser::GRLParser;
use sarita_stream::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

#[test]
fn ring_buffer_operations_and_eviction() {
    let mut rb = RingBuffer::new(3);
    assert_eq!(rb.capacity(), 3);
    assert!(rb.is_empty());

    assert_eq!(rb.push(10), None);
    assert_eq!(rb.push(20), None);
    assert_eq!(rb.push(30), None);
    assert!(rb.is_full());
    assert_eq!(rb.len(), 3);

    // Evict 10
    assert_eq!(rb.push(40), Some(10));
    assert_eq!(rb.to_vec(), vec![20, 30, 40]);
}

#[test]
fn monotonic_deque_min_max_pruning() {
    let mut min_q = MonotonicDeque::new(MonotonicOrder::Increasing);
    min_q.push(15.0, 1);
    min_q.push(10.0, 2);
    min_q.push(12.0, 3);
    assert_eq!(min_q.extremum(), Some(&10.0));

    let mut max_q = MonotonicDeque::new(MonotonicOrder::Decreasing);
    max_q.push(15.0, 1);
    max_q.push(10.0, 2);
    max_q.push(20.0, 3);
    assert_eq!(max_q.extremum(), Some(&20.0));
}

#[test]
fn time_sliding_window_continuous_eviction() {
    let mut window = TimeSlidingWindow::new(
        "Slide1",
        "Sensors",
        Duration::from_secs(10),
        Duration::from_secs(2),
    );
    let base = SystemTime::UNIX_EPOCH + Duration::from_secs(100);

    let mut p1 = HashMap::new();
    p1.insert("Temp".into(), FactValue::Real(22.0));
    let e1 = RuleEvent::new("E1", "Sensors", "Telemetry", base, p1);

    let mut p2 = HashMap::new();
    p2.insert("Temp".into(), FactValue::Real(26.0));
    let e2 = RuleEvent::new(
        "E2",
        "Sensors",
        "Telemetry",
        base + Duration::from_secs(5),
        p2,
    );

    assert!(window.ingest(e1).is_empty());
    assert!(window.ingest(e2).is_empty());
    assert_eq!(window.count(), 2);
    assert_eq!(window.sum("Temp"), 48.0);
    assert_eq!(window.avg("Temp"), 24.0);
    assert_eq!(window.min("Temp"), Some(22.0));
    assert_eq!(window.max("Temp"), Some(26.0));

    // E3 at base + 12s causes E1 to be evicted
    let mut p3 = HashMap::new();
    p3.insert("Temp".into(), FactValue::Real(28.0));
    let e3 = RuleEvent::new(
        "E3",
        "Sensors",
        "Telemetry",
        base + Duration::from_secs(12),
        p3,
    );

    let evicted = window.ingest(e3);
    assert_eq!(evicted.len(), 1);
    assert_eq!(evicted[0].id, "E1");
    assert_eq!(window.count(), 2);
    assert_eq!(window.sum("Temp"), 54.0);
    assert_eq!(window.min("Temp"), Some(26.0));
    assert_eq!(window.max("Temp"), Some(28.0));
}

#[test]
fn count_sliding_window_ring_eviction() {
    let mut window = CountSlidingWindow::new("CountW", "StreamA", 3);
    let now = SystemTime::UNIX_EPOCH;

    for i in 1..=4 {
        let mut p = HashMap::new();
        p.insert("Val".into(), FactValue::Real(i as f64 * 10.0));
        let e = RuleEvent::new(format!("E{i}"), "StreamA", "Metric", now, p);
        let evicted = window.ingest(e);
        if i == 4 {
            assert_eq!(evicted.len(), 1);
            assert_eq!(evicted[0].id, "E1");
        } else {
            assert!(evicted.is_empty());
        }
    }

    assert_eq!(window.count(), 3);
    assert_eq!(window.sum("Val"), 90.0); // 20 + 30 + 40
    assert_eq!(window.avg("Val"), 30.0);
    assert_eq!(window.min("Val"), Some(20.0));
    assert_eq!(window.max("Val"), Some(40.0));
}

#[test]
fn tumbling_window_ref_bug_018_elimination() {
    let mut window =
        TimeTumblingWindow::new("TumbleW", "Events", Duration::from_secs(10), Duration::ZERO);
    let base = SystemTime::UNIX_EPOCH + Duration::from_secs(100);

    let tumble_count = Arc::new(AtomicUsize::new(0));
    let tumble_clone = Arc::clone(&tumble_count);
    window.set_on_epoch_closed(move |snap, _| {
        if snap.count > 0 {
            tumble_clone.fetch_add(1, Ordering::SeqCst);
        }
    });

    let mut p1 = HashMap::new();
    p1.insert("Load".into(), FactValue::Real(50.0));
    let e1 = RuleEvent::new("E1", "Events", "Status", base + Duration::from_secs(1), p1);
    assert!(window.ingest(e1).is_empty());

    // late event from past epoch (base - 5s) must be discarded
    let mut p_late = HashMap::new();
    p_late.insert("Load".into(), FactValue::Real(9999.0));
    let e_late = RuleEvent::new(
        "Late",
        "Events",
        "Status",
        base - Duration::from_secs(5),
        p_late,
    );
    assert!(window.ingest(e_late).is_empty());
    assert_eq!(window.count(), 1);
    assert_eq!(window.sum("Load"), 50.0); // Uncorrupted by late event

    // Event at base + 11s triggers epoch closure and tumble
    let mut p2 = HashMap::new();
    p2.insert("Load".into(), FactValue::Real(60.0));
    let e2 = RuleEvent::new("E2", "Events", "Status", base + Duration::from_secs(11), p2);
    let evicted = window.ingest(e2);

    assert_eq!(evicted.len(), 1);
    assert_eq!(evicted[0].id, "E1");
    assert_eq!(tumble_count.load(Ordering::SeqCst), 1);
    assert_eq!(window.count(), 1);
    assert_eq!(window.sum("Load"), 60.0);
}

#[test]
fn session_window_inactivity_gap_demarcation() {
    let mut window = SessionWindow::new("SessionW", "User", Duration::from_secs(5));
    let base = SystemTime::UNIX_EPOCH + Duration::from_secs(10);

    let mut p1 = HashMap::new();
    p1.insert("Action".into(), FactValue::String("login".into()));
    let e1 = RuleEvent::new("E1", "User", "auth", base, p1);

    let mut p2 = HashMap::new();
    p2.insert("Action".into(), FactValue::String("click".into()));
    let e2 = RuleEvent::new("E2", "User", "auth", base + Duration::from_secs(2), p2);

    assert!(window.ingest(e1).is_empty());
    assert!(window.ingest(e2).is_empty());
    assert_eq!(window.count(), 2);

    // Event arriving at base + 8s exceeds 5s gap from last event (base + 2s)
    let mut p3 = HashMap::new();
    p3.insert("Action".into(), FactValue::String("search".into()));
    let e3 = RuleEvent::new("E3", "User", "auth", base + Duration::from_secs(8), p3);

    let evicted = window.ingest(e3);
    assert_eq!(evicted.len(), 2);
    assert_eq!(window.count(), 1);
}

#[test]
fn event_stream_pipeline_and_rule_triggering() {
    let mut stream = EventStream::new(StreamTriggerPolicy::OnEveryEvent);

    let window = TimeSlidingWindow::new(
        "TempWindow",
        "HVAC",
        Duration::from_secs(20),
        Duration::ZERO,
    );
    stream.add_window(Box::new(window));

    let grl = r#"
    rule HighHeatAlert "Trigger alarm when temperature exceeds 80" salience 10 {
        when
            Event.Payload.Heat > 80.0
        then
            AlertTriggered = true;
            retract("HighHeatAlert");
    }
    "#;

    let rules = GRLParser::from_script(grl)
        .expect("parser")
        .parse_rules()
        .expect("rules");
    let mut kb = KnowledgeBase::new();
    for rule in rules {
        kb.add_rule(rule);
    }

    let engine = RuleEngine::new();
    let mut context = DataContext::new();
    context.insert("AlertTriggered", false);

    let mut payload = HashMap::new();
    payload.insert("Heat".into(), FactValue::Real(95.0));
    let event = RuleEvent::new(
        "Sensor1",
        "HVAC",
        "Telemetry",
        SystemTime::UNIX_EPOCH + Duration::from_secs(10),
        payload,
    );

    let result = stream
        .ingest(&event, Some(&engine), Some(&kb), Some(&mut context))
        .expect("ingest succeeds");

    assert_eq!(result.rules_fired, 1);
    assert_eq!(
        context.get("AlertTriggered"),
        Some(&FactValue::Boolean(true))
    );
}
