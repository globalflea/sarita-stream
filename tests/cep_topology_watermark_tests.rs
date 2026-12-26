// Copyright (c) 2026 the Sarita project authors

//! Integration tests for streaming DAG topology watermark alignment and lifecycle.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, UNIX_EPOCH};

use sarita_stream::cep::RuleEvent;
use sarita_stream::cep::join::{TemporalInterval, TemporalJoinCoordinator, TemporalJoinType};
use sarita_stream::cep::stream::{EventStream, StreamTriggerPolicy};
use sarita_stream::cep::topology::{QueuePolicy, RoutePolicy, StreamTopologyBuilder};
use sarita_stream::cep::watermark::Watermark;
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

#[test]
fn test_multi_input_watermark_alignment_ref_bug_030() {
    let mut builder = StreamTopologyBuilder::new();
    builder.add_stage("producer_a", EventStream::new(StreamTriggerPolicy::Manual));
    builder.add_stage("producer_b", EventStream::new(StreamTriggerPolicy::Manual));
    builder.add_stage("merger", EventStream::new(StreamTriggerPolicy::Manual));

    builder.pipe(
        "producer_a",
        "merger",
        RoutePolicy::Forward,
        QueuePolicy::Unbounded,
    );
    builder.pipe(
        "producer_b",
        "merger",
        RoutePolicy::Forward,
        QueuePolicy::Unbounded,
    );

    let topology = builder.build().unwrap();

    // Advance ONLY producer_a to watermark 100s
    let wm100 = Watermark::new(UNIX_EPOCH + Duration::from_secs(100));
    topology.advance_watermark("producer_a", &wm100);

    // Merger alignment must STALL (return None) because producer_b hasn't emitted
    assert!(
        topology.aligned_watermark("merger").is_none(),
        "watermark alignment must stall until ALL upstream stages emit"
    );

    // Producer_b now emits watermark 150s
    let wm150 = Watermark::new(UNIX_EPOCH + Duration::from_secs(150));
    topology.advance_watermark("producer_b", &wm150);

    // Now alignment computes min(100s, 150s) = 100s
    assert_eq!(topology.aligned_watermark("merger"), Some(wm100));

    // Producer_a advances to 200s, alignment is min(200s, 150s) = 150s
    let wm200 = Watermark::new(UNIX_EPOCH + Duration::from_secs(200));
    topology.advance_watermark("producer_a", &wm200);
    assert_eq!(topology.aligned_watermark("merger"), Some(wm150));

    // Also test with join edges including both left and right stages
    let mut join_builder = StreamTopologyBuilder::new();
    join_builder.add_stage("left_s", EventStream::new(StreamTriggerPolicy::Manual));
    join_builder.add_stage("right_s", EventStream::new(StreamTriggerPolicy::Manual));
    join_builder.add_stage("joined_out", EventStream::new(StreamTriggerPolicy::Manual));

    let coordinator = Arc::new(TemporalJoinCoordinator::new(
        "JoinCoord",
        "left_s",
        "right_s",
        TemporalInterval::forward(Duration::from_secs(5)),
        TemporalJoinType::Inner,
    ));
    join_builder.join("left_s", "right_s", "joined_out", coordinator, None);

    let join_top = join_builder.build().unwrap();
    join_top.advance_watermark("left_s", &wm100);

    // Stalls because right_s hasn't emitted
    assert!(join_top.aligned_watermark("joined_out").is_none());

    join_top.advance_watermark("right_s", &wm150);
    assert_eq!(join_top.aligned_watermark("joined_out"), Some(wm100));
}

#[test]
fn test_topology_start_stop_lifecycle_ref_bug_029() {
    let mut builder = StreamTopologyBuilder::new();
    builder.add_stage("stage_x", EventStream::new(StreamTriggerPolicy::Manual));
    let topology = builder.build().unwrap();

    assert!(!topology.is_running());

    // Ingest while stopped must fail
    let evt = make_test_event("e-x", "stage_x", 1.0);
    let err = topology.ingest(&evt, "stage_x").unwrap_err();
    assert!(err.to_string().contains("Topology is not running"));

    // Start succeeds
    topology.start().expect("start succeeds");
    assert!(topology.is_running());

    // Duplicate start returns error
    let err2 = topology.start().unwrap_err();
    assert!(err2.to_string().contains("Topology is already running"));

    // Ingest now succeeds
    topology
        .ingest(&evt, "stage_x")
        .expect("ingest succeeds when running");

    // Clean stop
    topology.stop();
    assert!(!topology.is_running());
}
