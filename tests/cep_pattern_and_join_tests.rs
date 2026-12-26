// Copyright (c) 2026 the Sarita project authors

//! Comprehensive integration tests for CEP sequence patterns and temporal joins.

#![allow(clippy::float_cmp, clippy::cast_lossless, clippy::similar_names)]

use sarita_stream::prelude::*;
use std::collections::HashMap;
use std::time::{Duration, SystemTime};

fn make_event(
    id: &str,
    stream: &str,
    etype: &str,
    secs_offset: u64,
    fields: &[(&str, FactValue)],
) -> RuleEvent {
    let mut payload = HashMap::new();
    for (k, v) in fields {
        payload.insert((*k).to_string(), v.clone());
    }
    RuleEvent::new(
        id,
        stream,
        etype,
        SystemTime::UNIX_EPOCH + Duration::from_secs(secs_offset),
        payload,
    )
}

#[test]
fn pattern_builder_and_relaxed_sequence_detection() {
    let pattern = Pattern::new("AttackDetection")
        .within(Duration::from_secs(10))
        .where_stage("PortScan", PatternQuantifier::Once, |ev, _| {
            ev.event_type == "Scan"
        })
        .followed_by("LoginAttempt", PatternQuantifier::Once, |ev, _| {
            ev.event_type == "Login"
        })
        .followed_by("PrivilegeEscalation", PatternQuantifier::Once, |ev, _| {
            ev.event_type == "Sudo"
        });

    let matcher = PatternMatcher::new(pattern);

    // Event 1: PortScan at t=1
    let ev1 = make_event("e1", "sec", "Scan", 1, &[("target", "db".into())]);
    assert!(matcher.ingest(&ev1).is_empty());

    // Event 2: Irrelevant noise event at t=2
    let noise = make_event("n1", "sec", "Heartbeat", 2, &[]);
    assert!(matcher.ingest(&noise).is_empty());

    // Event 3: LoginAttempt at t=3
    let ev2 = make_event("e2", "sec", "Login", 3, &[("user", "admin".into())]);
    assert!(matcher.ingest(&ev2).is_empty());

    // Event 4: PrivilegeEscalation at t=5 (within 10s window)
    let ev3 = make_event("e3", "sec", "Sudo", 5, &[("status", "ok".into())]);
    let matches = matcher.ingest(&ev3);
    assert_eq!(matches.len(), 1);

    let m = &matches[0];
    assert_eq!(m.pattern_id(), "AttackDetection");
    assert_eq!(m.duration(), Duration::from_secs(4));
    assert_eq!(m.event("PortScan").unwrap().id, "e1");
    assert_eq!(m.event("LoginAttempt").unwrap().id, "e2");
    assert_eq!(m.event("PrivilegeEscalation").unwrap().id, "e3");
}

#[test]
fn pattern_strict_contiguity_aborts_on_intervening_event() {
    let pattern = Pattern::new("StrictSeq")
        .within(Duration::from_secs(10))
        .where_stage("Start", PatternQuantifier::Once, |ev, _| {
            ev.event_type == "A"
        })
        .followed_by_strict("Next", PatternQuantifier::Once, |ev, _| {
            ev.event_type == "B"
        });

    let matcher = PatternMatcher::new(pattern);

    let e1 = make_event("1", "s", "A", 1, &[]);
    assert!(matcher.ingest(&e1).is_empty());

    // Intervening non-matching event
    let noise = make_event("2", "s", "Noise", 2, &[]);
    assert!(matcher.ingest(&noise).is_empty());

    // Event B arrives after noise; hypothesis should have aborted
    let e2 = make_event("3", "s", "B", 3, &[]);
    let matches = matcher.ingest(&e2);
    assert!(matches.is_empty());
}

#[test]
fn pattern_ref_bug_019_elimination_overlapping_stage0_quantifier() {
    // Pattern: where A+ -> followedBy B
    let pattern = Pattern::new("OverlappingSeq")
        .within(Duration::from_secs(20))
        .where_stage("A", PatternQuantifier::OneOrMore, |ev, _| {
            ev.event_type == "A"
        })
        .followed_by("B", PatternQuantifier::Once, |ev, _| ev.event_type == "B");

    let matcher = PatternMatcher::new(pattern);

    let a1 = make_event("a1", "s", "A", 1, &[]);
    let a2 = make_event("a2", "s", "A", 2, &[]);
    let b = make_event("b1", "s", "B", 3, &[]);

    assert!(matcher.ingest(&a1).is_empty());
    // a2 loops run 1, and must not
    // drop the overlapping sequence starting at a2.
    assert!(matcher.ingest(&a2).is_empty());

    // When B arrives, BOTH sequences should match:
    // 1. [a1, a2] -> b1
    // 2. [a2] -> b1
    let matches = matcher.ingest(&b);
    assert_eq!(
        matches.len(),
        2,
        "REF-BUG-019 eliminated: both overlapping sequences detected"
    );

    let histories: Vec<usize> = matches.iter().map(|m| m.all_events("A").len()).collect();
    assert!(histories.contains(&2)); // [a1, a2]
    assert!(histories.contains(&1)); // [a2]
}

#[test]
fn pattern_negative_condition_suppresses_candidate() {
    let pattern = Pattern::new("OrderWithoutCancel")
        .within(Duration::from_secs(10))
        .where_stage("Order", PatternQuantifier::Once, |ev, _| {
            ev.event_type == "Order"
        })
        .not_followed_by("Cancel", |ev, _| ev.event_type == "Cancel")
        .followed_by("Fulfill", PatternQuantifier::Once, |ev, _| {
            ev.event_type == "Fulfill"
        });

    let matcher = PatternMatcher::new(pattern);

    let order = make_event("o1", "s", "Order", 1, &[]);
    let cancel = make_event("c1", "s", "Cancel", 2, &[]);
    let fulfill = make_event("f1", "s", "Fulfill", 3, &[]);

    assert!(matcher.ingest(&order).is_empty());
    // Cancel condition satisfied -> suppresses the order hypothesis
    assert!(matcher.ingest(&cancel).is_empty());
    // Fulfill arrives, but run was suppressed
    assert!(matcher.ingest(&fulfill).is_empty());
}

#[test]
fn pattern_declarative_grl_parser() {
    let script = r#"
        pattern LoginSpike "Detect Rapid Logins" window 15s contiguity relaxed partitionBy "user" {
            where Attempt: event.type == "Login";
            followedBy Fail: event.status == "Failed";
        }
    "#;

    let patterns = CEPPatternParser::parse_patterns(script).expect("parse pattern");
    assert_eq!(patterns.len(), 1);
    let p = &patterns[0];
    assert_eq!(p.id(), "LoginSpike");
    assert_eq!(p.name(), "Detect Rapid Logins");
    assert_eq!(p.window(), Duration::from_secs(15));
    assert_eq!(p.contiguity(), PatternContiguity::Relaxed);
    assert_eq!(p.stages().len(), 2);

    let matcher = PatternMatcher::new(p.clone());

    let e1 = make_event(
        "1",
        "auth",
        "Login",
        1,
        &[("type", "Login".into()), ("user", "alice".into())],
    );
    let e2 = make_event(
        "2",
        "auth",
        "Login",
        5,
        &[("status", "Failed".into()), ("user", "alice".into())],
    );

    assert!(matcher.ingest(&e1).is_empty());
    let matches = matcher.ingest(&e2);
    assert_eq!(matches.len(), 1);
    assert_eq!(matches[0].partition_key(), "alice");
}

#[test]
fn temporal_join_inner_and_correlation_predicate() {
    let interval = TemporalInterval::forward(Duration::from_secs(5));
    let coordinator = TemporalJoinCoordinator::new(
        "OrderPaymentJoin",
        "Orders",
        "Payments",
        interval,
        TemporalJoinType::Inner,
    )
    .with_left_key_selector(|ev| ev.get("order_id").and_then(|v| v.as_str()).map(Into::into))
    .with_right_key_selector(|ev| ev.get("order_id").and_then(|v| v.as_str()).map(Into::into))
    .with_predicate(|left, right| {
        let l_amt = left.double("amount").unwrap_or(0.0);
        let r_amt = right.double("amount").unwrap_or(0.0);
        (l_amt - r_amt).abs() < f64::EPSILON
    });

    // Left order at t=10
    let order = make_event(
        "ord_1",
        "Orders",
        "Created",
        10,
        &[("order_id", "101".into()), ("amount", 49.99.into())],
    );
    let emitted1 = coordinator.ingest_left(&order);
    assert!(emitted1.is_empty());

    // Right payment at t=12 (within 5s, matching amount)
    let payment = make_event(
        "pay_1",
        "Payments",
        "Received",
        12,
        &[("order_id", "101".into()), ("amount", 49.99.into())],
    );
    let emitted2 = coordinator.ingest_right(&payment);
    assert_eq!(emitted2.len(), 1);
    assert!(emitted2[0].is_matched());
    assert_eq!(coordinator.matches_count(), 1);
}

#[test]
fn temporal_join_outer_delayed_watermark_eviction() {
    let interval = TemporalInterval::forward(Duration::from_secs(10));
    let coordinator = TemporalJoinCoordinator::new(
        "LeftOuterJoin",
        "Orders",
        "Payments",
        interval,
        TemporalJoinType::LeftOuter,
    );

    // Left order at t=10
    let order = make_event("ord_2", "Orders", "Created", 10, &[]);
    coordinator.ingest_left(&order);

    // Advance Right watermark to t=15 (order not yet expired: 15 - 10 = 5 <= 10)
    let wm1 = Watermark::new(SystemTime::UNIX_EPOCH + Duration::from_secs(15));
    let unmatches1 = coordinator.advance_right_watermark(wm1);
    assert!(unmatches1.is_empty());

    // Advance Right watermark to t=25 (order expired: 25 - 10 = 15 > 10)
    let wm2 = Watermark::new(SystemTime::UNIX_EPOCH + Duration::from_secs(25));
    let unmatches2 = coordinator.advance_right_watermark(wm2);
    assert_eq!(unmatches2.len(), 1);
    assert!(!unmatches2[0].is_matched());
    assert_eq!(unmatches2[0].left_event().unwrap().id, "ord_2");
    assert_eq!(coordinator.left_unmatched_count(), 1);
}
