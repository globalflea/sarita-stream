// Copyright (c) 2026 the Sarita project authors

//! Integration tests for in-flight streaming ETL pipelines and micro-batching.

use sarita_stream::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

#[tokio::test]
async fn test_end_to_end_streaming_etl() {
    let generator = GeneratorSource::new("gen_source", Some(30), Duration::ZERO, |index| {
        let mut payload = HashMap::new();
        payload.insert(
            "sensor_id".into(),
            FactValue::String(format!("sensor_{}", index % 3)),
        );
        #[allow(clippy::cast_precision_loss)]
        payload.insert("reading".into(), FactValue::Real((index * 5) as f64));
        payload.insert("raw_flag".into(), FactValue::Integer(1));
        RuleEvent::new(
            format!("evt-{index}"),
            "RawSource",
            "SENSOR_TICK",
            SystemTime::now(),
            payload,
        )
    });

    let stage_a = EventStream::default();
    let stage_b = EventStream::default();
    let sink = Arc::new(InMemoryEventSink::new("output_sink"));

    let mut pipeline = StreamPipelineBuilder::new()
        .add_stage("Ingress", stage_a)
        .add_stage("Transformed", stage_b)
        .pipe_with_transform("Ingress", "Transformed", |raw_event| {
            // Filter out low readings
            if raw_event.double("reading").unwrap_or(0.0) < 50.0 {
                return None;
            }
            Some(
                raw_event
                    .renaming_keys(&[("reading", "value")])
                    .dropping_keys(&["raw_flag"])
                    .enriching(&[("quality", FactValue::String("VERIFIED".into()))], true)
                    .with_event_type("NORMALIZED_TICK"),
            )
        })
        .add_source(generator, "Ingress", None, DeadLetterPolicy::Drop)
        .add_sink(sink.clone(), "Transformed", None)
        .build()
        .expect("pipeline builds successfully");

    pipeline.start().await.expect("pipeline starts");

    // Allow generator and workers to drain
    tokio::time::sleep(Duration::from_millis(150)).await;
    pipeline.stop().await.expect("pipeline stops");

    let loaded = sink.get_events();
    assert!(!loaded.is_empty());
    // Values were index * 5 for index in 0..30. Values >= 50 correspond to index >= 10 (20 events)
    assert_eq!(loaded.len(), 20);

    for event in &loaded {
        assert_eq!(event.event_type(), "NORMALIZED_TICK");
        assert!(event.payload().get("raw_flag").is_none());
        assert_eq!(
            event.payload().get("quality"),
            Some(&FactValue::String("VERIFIED".into()))
        );
        assert!(event.double("value").unwrap_or(0.0) >= 50.0);
    }

    let metrics = pipeline.metrics();
    assert_eq!(metrics.events_ingested, 30);
    assert_eq!(metrics.events_loaded, 20);
}

#[tokio::test]
async fn test_buffered_stream_sink_flushing() {
    let raw_sink = Arc::new(InMemoryEventSink::new("raw"));
    let policy = SinkBatchPolicy::new(
        10,
        Duration::from_millis(100),
        50,
        BackpressureStrategy::Wait,
    )
    .expect("valid policy");
    let buffered = BufferedStreamSink::new(None, raw_sink.clone(), policy);

    // Write 25 events
    for i in 0..25 {
        let mut payload = HashMap::new();
        payload.insert("seq".into(), FactValue::Integer(i));
        let event = RuleEvent::new(i.to_string(), "Test", "TICK", SystemTime::now(), payload);
        buffered.write(event).await.expect("write succeeds");
    }

    // At this point, 2 batches of 10 should have flushed immediately
    let current_flushed = raw_sink.get_events().len();
    assert_eq!(current_flushed, 20);

    // The remaining 5 are sitting in buffer
    let waiting = buffered.buffered_count().await;
    assert_eq!(waiting, 5);

    // Sleep 150ms to allow interval timer to trigger flush of remaining 5
    tokio::time::sleep(Duration::from_millis(150)).await;

    let total_flushed = raw_sink.get_events().len();
    assert_eq!(total_flushed, 25);
    assert_eq!(buffered.total_batches_flushed(), 3);

    buffered.close().await.expect("close succeeds");
}
