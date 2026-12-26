// Copyright (c) 2026 the Sarita project authors

//! Integration tests for streaming DAG topology and watermark alignment.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, UNIX_EPOCH};

use sarita_stream::cep::RuleEvent;
use sarita_stream::cep::stream::{EventStream, StreamTriggerPolicy};
use sarita_stream::cep::topology::{
    EdgeQueue, MemoryEdgeQueue, QueuePolicy, RoutePolicy, StreamTopologyBuilder,
};
use sarita_stream::model::FactValue;

fn make_test_event(id: &str, stream_id: &str, score: f64) -> RuleEvent {
    let mut payload = HashMap::new();
    payload.insert("score".to_string(), FactValue::Real(score));
    RuleEvent::new(
        id,
        stream_id,
        "MetricEvent",
        UNIX_EPOCH + Duration::from_secs(1),
        payload,
    )
}

fn create_stage_with_sink(sink: Arc<Mutex<Vec<RuleEvent>>>) -> EventStream {
    let mut stream = EventStream::new(StreamTriggerPolicy::Manual);
    stream.set_on_event_ingested(move |evt| {
        sink.lock().unwrap().push(evt.clone());
    });
    stream
}

#[test]
fn test_serial_piping_and_transformation() {
    let mut builder = StreamTopologyBuilder::new();
    let in_sink = Arc::new(Mutex::new(Vec::new()));
    let flt_sink = Arc::new(Mutex::new(Vec::new()));
    let tx_sink = Arc::new(Mutex::new(Vec::new()));

    builder.add_stage("input_stage", create_stage_with_sink(in_sink));
    builder.add_stage("filtered_stage", create_stage_with_sink(flt_sink.clone()));
    builder.add_stage("transformed_stage", create_stage_with_sink(tx_sink.clone()));

    // Filter: score >= 50.0
    builder.pipe(
        "input_stage",
        "filtered_stage",
        RoutePolicy::Filter(Arc::new(
            |evt| matches!(evt.payload.get("score"), Some(FactValue::Real(s)) if *s >= 50.0),
        )),
        QueuePolicy::Unbounded,
    );

    // Transform: double the score
    builder.pipe_transform(
        "filtered_stage",
        "transformed_stage",
        QueuePolicy::Unbounded,
        |evt| {
            let mut new_payload = evt.payload.clone();
            if let Some(FactValue::Real(s)) = new_payload.get_mut("score") {
                *s *= 2.0;
            }
            Some(RuleEvent::new(
                format!("{}-doubled", evt.id),
                "transformed",
                &evt.event_type,
                evt.timestamp,
                new_payload,
            ))
        },
    );

    let topology = builder.build().expect("topology build should succeed");
    topology.start().expect("topology start should succeed");

    // Ingest event with score 20 (should be filtered out at filtered_stage)
    let e_low = make_test_event("e-1", "input_stage", 20.0);
    topology.ingest(&e_low, "input_stage").expect("ingest");

    assert_eq!(flt_sink.lock().unwrap().len(), 0);

    // Ingest event with score 60 (should pass filter and be transformed to 120)
    let e_high = make_test_event("e-2", "input_stage", 60.0);
    topology.ingest(&e_high, "input_stage").expect("ingest");

    assert_eq!(flt_sink.lock().unwrap().len(), 1);
    let tx_events = tx_sink.lock().unwrap();
    assert_eq!(tx_events.len(), 1);
    assert_eq!(
        tx_events[0].payload.get("score"),
        Some(&FactValue::Real(120.0))
    );

    drop(tx_events);
    topology.stop();
    assert!(!topology.is_running());
}

#[test]
fn test_fan_out_broadcast_and_fan_in_merge() {
    let mut builder = StreamTopologyBuilder::new();
    let w1_sink = Arc::new(Mutex::new(Vec::new()));
    let w2_sink = Arc::new(Mutex::new(Vec::new()));
    let collector_sink = Arc::new(Mutex::new(Vec::new()));

    builder.add_stage("producer", EventStream::new(StreamTriggerPolicy::Manual));
    builder.add_stage("worker_1", create_stage_with_sink(w1_sink.clone()));
    builder.add_stage("worker_2", create_stage_with_sink(w2_sink.clone()));
    builder.add_stage("collector", create_stage_with_sink(collector_sink.clone()));

    // Fan out from producer to worker_1 and worker_2
    let targets = vec!["worker_1", "worker_2"];
    builder.fan_out("producer", &targets, None);

    // Fan in from worker_1 and worker_2 to collector
    let sources = vec!["worker_1", "worker_2"];
    builder.fan_in("collector", &sources);

    let topology = builder.build().expect("build topology");
    topology.start().expect("start topology");

    let evt = make_test_event("broadcast-1", "producer", 42.0);
    topology.ingest(&evt, "producer").expect("ingest");

    // Both workers received the broadcasted event
    assert_eq!(w1_sink.lock().unwrap().len(), 1);
    assert_eq!(w2_sink.lock().unwrap().len(), 1);

    // Cascaded to collector from both worker_1 and worker_2
    assert_eq!(collector_sink.lock().unwrap().len(), 2);
}

#[test]
fn test_queue_policy_enforcement_ref_bug_031() {
    // 1. DropOldest(2): when pushing 3 items, the first item is evicted
    let drop_oldest_q = MemoryEdgeQueue::new(QueuePolicy::DropOldest(2));
    assert_eq!(drop_oldest_q.policy(), QueuePolicy::DropOldest(2));
    drop_oldest_q.push(make_test_event("e-1", "s", 1.0));
    drop_oldest_q.push(make_test_event("e-2", "s", 2.0));
    drop_oldest_q.push(make_test_event("e-3", "s", 3.0));

    assert_eq!(drop_oldest_q.len(), 2);
    assert_eq!(drop_oldest_q.pop().unwrap().id, "e-2");
    assert_eq!(drop_oldest_q.pop().unwrap().id, "e-3");
    assert!(drop_oldest_q.is_empty());

    // 2. DropNewest(2): when pushing 3 items, the 3rd item is rejected
    let drop_newest_q = MemoryEdgeQueue::new(QueuePolicy::DropNewest(2));
    drop_newest_q.push(make_test_event("e-1", "s", 1.0));
    drop_newest_q.push(make_test_event("e-2", "s", 2.0));
    drop_newest_q.push(make_test_event("e-3", "s", 3.0));

    assert_eq!(drop_newest_q.len(), 2);
    assert_eq!(drop_newest_q.pop().unwrap().id, "e-1");
    assert_eq!(drop_newest_q.pop().unwrap().id, "e-2");
    assert!(drop_newest_q.is_empty());

    // 3. Verify queue attached to topology edge
    let mut builder = StreamTopologyBuilder::new();
    builder.add_stage("q_src", EventStream::new(StreamTriggerPolicy::Manual));
    builder.add_stage("q_dst", EventStream::new(StreamTriggerPolicy::Manual));
    builder.pipe(
        "q_src",
        "q_dst",
        RoutePolicy::Forward,
        QueuePolicy::DropOldest(5),
    );

    let topology = builder.build().unwrap();
    let q = topology
        .edge_queue("q_src", "q_dst")
        .expect("edge queue exists");
    assert_eq!(q.len(), 0);
}

#[test]
fn test_dfs_cycle_detection_rejection() {
    let mut builder = StreamTopologyBuilder::new();
    builder.add_stage("stage_a", EventStream::new(StreamTriggerPolicy::Manual));
    builder.add_stage("stage_b", EventStream::new(StreamTriggerPolicy::Manual));
    builder.add_stage("stage_c", EventStream::new(StreamTriggerPolicy::Manual));

    // Build cycle: A -> B -> C -> A
    builder.pipe(
        "stage_a",
        "stage_b",
        RoutePolicy::Forward,
        QueuePolicy::Unbounded,
    );
    builder.pipe(
        "stage_b",
        "stage_c",
        RoutePolicy::Forward,
        QueuePolicy::Unbounded,
    );
    builder.pipe(
        "stage_c",
        "stage_a",
        RoutePolicy::Forward,
        QueuePolicy::Unbounded,
    );

    // Cycles forbidden by default
    let err = builder
        .build()
        .err()
        .expect("cycle should be detected and rejected");
    assert!(
        err.to_string()
            .contains("Cycle detected in streaming topology")
    );

    // Allow cycles explicitly
    builder.allow_cycles(true);
    let res = builder.build();
    assert!(
        res.is_ok(),
        "topology should build when cycles are permitted"
    );
}
