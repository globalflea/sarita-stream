// Copyright (c) 2026 the Sarita project authors

//! Integration tests for schema validation, Dead-Letter Queue (DLQ) routing, and payload projections.

use sarita_stream::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};
use tokio::sync::mpsc;

#[tokio::test]
async fn test_event_projection_helpers() {
    let mut initial_payload = HashMap::new();
    initial_payload.insert("a".into(), FactValue::Integer(10));
    initial_payload.insert("b".into(), FactValue::Real(20.5));
    initial_payload.insert("c".into(), FactValue::String("drop_me".into()));

    let initial = RuleEvent::new(
        "e1",
        "OriginalStream",
        "ORIGINAL_TYPE",
        SystemTime::now(),
        initial_payload,
    );

    // Renaming and dropping
    let step1 = initial
        .renaming_keys(&[("a", "alpha")])
        .dropping_keys(&["c"]);
    assert_eq!(step1.payload().get("alpha"), Some(&FactValue::Integer(10)));
    assert!(step1.payload().get("a").is_none());
    assert!(step1.payload().get("c").is_none());
    assert_eq!(step1.payload().get("b"), Some(&FactValue::Real(20.5)));

    // Enriching with static attributes
    let step2 = step1.enriching(&[("flag", FactValue::Boolean(true))], true);
    assert_eq!(step2.payload().get("flag"), Some(&FactValue::Boolean(true)));

    // Dynamic closure projection
    let step3 = initial.projecting(&[
        ("doubled_a", &|evt| {
            evt.int("a").map(|v| FactValue::Integer(v * 2))
        }),
        ("type", &|evt| {
            Some(FactValue::String(evt.event_type().to_string()))
        }),
    ]);
    assert_eq!(
        step3.payload().get("doubled_a"),
        Some(&FactValue::Integer(20))
    );
    assert_eq!(
        step3.payload().get("type"),
        Some(&FactValue::String("ORIGINAL_TYPE".into()))
    );
    assert!(step3.payload().get("b").is_none());

    // Context enrichment
    let mut context = DataContext::new();
    context.insert("marketRate", 1.25);
    let step4 = initial.enriching_from_context(&context, Some(&["marketRate"]), false);
    assert_eq!(
        step4.payload().get("marketRate"),
        Some(&FactValue::Real(1.25))
    );

    // Type and stream mutation
    let step5 = initial
        .with_event_type("MUTATED")
        .with_stream_id("NEW_STREAM");
    assert_eq!(step5.event_type(), "MUTATED");
    assert_eq!(step5.stream_id(), "NEW_STREAM");
}

#[tokio::test]
async fn test_schema_validation_and_dlq() {
    let schema = EventSchema::new()
        .with_permitted_event_types(["ORDER_PLACED"])
        .with_required_field("userId", ExpectedFactType::String)
        .with_required_field("amount", ExpectedFactType::Number)
        .with_predicate("amount", |fact| match fact {
            FactValue::Real(val) => *val > 0.0,
            FactValue::Integer(val) => *val > 0,
            _ => false,
        });

    let (tx, rx) = mpsc::channel(100);
    let source = ChannelSource::new("test_source", rx);

    let clean_sink = Arc::new(InMemoryEventSink::new("clean_sink"));
    let dlq_sink = Arc::new(InMemoryEventSink::new("dlq_sink"));

    let mut pipeline = StreamPipelineBuilder::new()
        .add_stage("Ingress", EventStream::default())
        .add_stage("Clean", EventStream::default())
        .add_stage("DLQ", EventStream::default())
        .pipe("Ingress", "Clean")
        .add_source(
            source,
            "Ingress",
            Some(schema),
            DeadLetterPolicy::RouteToDeadLetter {
                stage: "DLQ".into(),
            },
        )
        .add_sink(clean_sink.clone(), "Clean", None)
        .add_sink(dlq_sink.clone(), "DLQ", None)
        .build()
        .expect("pipeline builds successfully");

    pipeline.start().await.expect("pipeline starts");

    // 1. Valid event
    let mut p1 = HashMap::new();
    p1.insert("userId".into(), FactValue::String("alice".into()));
    p1.insert("amount".into(), FactValue::Real(99.5));
    tx.send(RuleEvent::new(
        "1",
        "s",
        "ORDER_PLACED",
        SystemTime::now(),
        p1,
    ))
    .await
    .unwrap();

    // 2. Invalid eventType
    let mut p2 = HashMap::new();
    p2.insert("userId".into(), FactValue::String("bob".into()));
    p2.insert("amount".into(), FactValue::Real(10.0));
    tx.send(RuleEvent::new(
        "2",
        "s",
        "UNKNOWN_TYPE",
        SystemTime::now(),
        p2,
    ))
    .await
    .unwrap();

    // 3. Missing required field (userId)
    let mut p3 = HashMap::new();
    p3.insert("amount".into(), FactValue::Real(50.0));
    tx.send(RuleEvent::new(
        "3",
        "s",
        "ORDER_PLACED",
        SystemTime::now(),
        p3,
    ))
    .await
    .unwrap();

    // 4. Custom predicate violation (negative amount)
    let mut p4 = HashMap::new();
    p4.insert("userId".into(), FactValue::String("charlie".into()));
    p4.insert("amount".into(), FactValue::Real(-5.0));
    tx.send(RuleEvent::new(
        "4",
        "s",
        "ORDER_PLACED",
        SystemTime::now(),
        p4,
    ))
    .await
    .unwrap();

    drop(tx);
    tokio::time::sleep(Duration::from_millis(150)).await;
    pipeline.stop().await.expect("pipeline stops");

    let clean_events = clean_sink.get_events();
    let dlq_events = dlq_sink.get_events();

    assert_eq!(clean_events.len(), 1);
    assert_eq!(clean_events[0].string("userId"), Some("alice"));

    assert_eq!(dlq_events.len(), 3);
    for dlq_evt in &dlq_events {
        assert_eq!(dlq_evt.event_type(), "DEAD_LETTER_EVENT");
        assert!(dlq_evt.payload().get("_dlq_errors").is_some());
    }

    let metrics = pipeline.metrics();
    assert_eq!(metrics.events_ingested, 1);
    assert_eq!(metrics.dead_letter_events_count, 3);
}

#[tokio::test]
async fn test_polling_event_source() {
    let counter = Arc::new(AtomicUsize::new(0));
    let counter_clone = counter.clone();

    let polling_source = PollingSource::new("poll_source", Duration::from_millis(40), move || {
        let c = counter_clone.clone();
        async move {
            let idx = c.fetch_add(1, Ordering::SeqCst);
            let poll_i64 = i64::try_from(idx).unwrap_or_default();
            let mut p = HashMap::new();
            p.insert("poll_index".into(), FactValue::Integer(poll_i64));
            Ok(vec![RuleEvent::new(
                format!("poll-{idx}"),
                "PollStream",
                "POLL_EVENT",
                SystemTime::now(),
                p,
            )])
        }
    });

    let stage = EventStream::default();
    let sink = Arc::new(InMemoryEventSink::new("poll_sink"));

    let mut pipeline = StreamPipelineBuilder::new()
        .add_stage("PollStage", stage)
        .add_source(polling_source, "PollStage", None, DeadLetterPolicy::Drop)
        .add_sink(sink.clone(), "PollStage", None)
        .build()
        .expect("pipeline builds successfully");

    pipeline.start().await.expect("pipeline starts");
    tokio::time::sleep(Duration::from_millis(150)).await;
    pipeline.stop().await.expect("pipeline stops");

    let events = sink.get_events();
    assert!(events.len() >= 2);
}
