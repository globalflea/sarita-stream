// Copyright (c) 2026 the Sarita project authors

//! Integration tests for CEP windows/watermarks/GRL bindings, pipeline, WAL/server, and gRPC parity.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bytes::{BufMut, BytesMut};
use sarita_stream::cep::join::{TemporalInterval, TemporalJoinCoordinator, TemporalJoinType};
use sarita_stream::cep::topology::StreamTopologyBuilder;
use sarita_stream::cep::watermark::BoundedOutOfOrdernessGenerator;
use sarita_stream::cep::window::{EventWindow, TimeSlidingWindow};
use sarita_stream::cep::{EventStream, RuleEvent, StreamTriggerPolicy};
use sarita_stream::engine::{KnowledgeBase, RuleEngine};
use sarita_stream::error::StreamError;
use sarita_stream::grpc::codec::decode_grpc_frame;
use sarita_stream::grpc::{
    AddFactsRequest, CreateCEPStreamRequest, CreateSessionRequest, EmitEventRequest,
    EvaluateSpatialPredicateRequest, ExecuteSessionRequest, FactValueProto, MAX_GRPC_FRAME_BYTES,
    RetractFactsRequest, RuleEngineGrpcClient, RuleEngineGrpcService, SpatialCoordinateProto,
};
use sarita_stream::model::{DataContext, FactValue};
use sarita_stream::parser::GRLParser;
use sarita_stream::pipeline::{
    BufferedStreamSink, DeadLetterPolicy, EventProjectionExt, EventSchema, ExpectedFactType,
    InMemoryEventSink, SinkBatchPolicy, StreamPipeline, StreamSink,
};
use sarita_stream::server::wal::{
    FileSessionWALStorage, SessionWALRecord, WALFormat, WALSyncPolicy, WalExporter,
};
use sarita_stream::server::{AppState, create_app};

fn ts(secs: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(secs)
}

fn compile_kb(grl: &str) -> KnowledgeBase {
    let rules = GRLParser::from_script(grl)
        .expect("lexer")
        .parse_rules()
        .expect("parse");
    let mut kb = KnowledgeBase::new();
    for r in rules {
        kb.add_rule(r);
    }
    kb
}

#[test]
fn test_time_sliding_window_lateness_and_high_water_mark() {
    let mut win =
        TimeSlidingWindow::new("w1", "s1", Duration::from_secs(10), Duration::from_secs(2));
    assert!(
        win.ingest(RuleEvent::new("e1", "s1", "TICK", ts(100), HashMap::new()))
            .is_empty()
    );
    let _ = win.ingest(RuleEvent::new("e2", "s1", "TICK", ts(95), HashMap::new()));
    assert_eq!(win.count(), 2);

    // Strictly late event: t=85 < 100 - (10 + 2) = 88 -> rejected immediately
    let evicted = win.ingest(RuleEvent::new("late", "s1", "TICK", ts(85), HashMap::new()));
    assert!(evicted.is_empty());
    assert_eq!(win.count(), 2);
}

#[test]
fn test_event_stream_watermark_propagation_and_grl_bindings() {
    let mut stream = EventStream::new(StreamTriggerPolicy::OnEveryEvent);
    stream.set_watermark_generator(Box::new(BoundedOutOfOrdernessGenerator::new(
        Duration::from_secs(5),
    )));
    stream.add_window(Box::new(TimeSlidingWindow::new(
        "win10",
        "orders",
        Duration::from_secs(10),
        Duration::ZERO,
    )));

    let grl = r#"
    rule CheckCEPFunctions salience 10 {
        when
            CEPWindowCount("win10") >= 2 && CEPWindowSum("win10", "amount") >= 150.0
        then
            Alert = true;
            AvgAmount = CEPWindowAvg("win10", "amount");
            MinAmount = CEPWindowMin("win10", "amount");
            MaxAmount = CEPWindowMax("win10", "amount");
            FirstAmount = CEPWindowFirst("win10", "amount");
            LastAmount = CEPWindowLast("win10", "amount");
            CEPEmitEvent("alerts", "HIGH_VOLUME", "total", CEPWindowSum("win10", "amount"));
    }
    "#;
    let kb = compile_kb(grl);
    let engine = RuleEngine::new();
    let mut ctx = DataContext::new();

    let mut p1 = HashMap::new();
    p1.insert("amount".to_string(), FactValue::Real(50.0));
    let _ = stream
        .ingest(
            &RuleEvent::new("e1", "orders", "ORDER", ts(10), p1),
            Some(&engine),
            Some(&kb),
            Some(&mut ctx),
        )
        .expect("ingest e1");

    let mut p2 = HashMap::new();
    p2.insert("amount".to_string(), FactValue::Real(120.0));
    let res2 = stream
        .ingest(
            &RuleEvent::new("e2", "orders", "ORDER", ts(15), p2),
            Some(&engine),
            Some(&kb),
            Some(&mut ctx),
        )
        .expect("ingest e2");

    assert_eq!(res2.current_watermark.timestamp, ts(10));
    assert_eq!(ctx.get("Alert"), Some(&FactValue::Boolean(true)));
    assert_eq!(ctx.get("AvgAmount"), Some(&FactValue::Real(85.0)));
    assert_eq!(ctx.get("MinAmount"), Some(&FactValue::Real(50.0)));
    assert_eq!(ctx.get("MaxAmount"), Some(&FactValue::Real(120.0)));
    assert_eq!(ctx.get("FirstAmount"), Some(&FactValue::Real(50.0)));
    assert_eq!(ctx.get("LastAmount"), Some(&FactValue::Real(120.0)));
    assert_eq!(stream.emitted_events().len(), 1);
}

#[test]
fn test_topology_join_edges_and_stage_rules() {
    let join_coord = Arc::new(
        TemporalJoinCoordinator::new(
            "order_payment_join",
            "orders",
            "payments",
            TemporalInterval::new(0.0, 10.0),
            TemporalJoinType::Inner,
        )
        .with_left_key_selector(|e| e.string("orderId").map(str::to_string))
        .with_right_key_selector(|e| e.string("orderId").map(str::to_string)),
    );

    let grl = r#"
    rule JoinedOrderRule salience 10 {
        when
            Event.Type == "JOINED_EVENT"
        then
            JoinedProcessed = true;
    }
    "#;
    let kb = compile_kb(grl);

    let mut builder = StreamTopologyBuilder::new();
    builder
        .add_stage("orders", EventStream::default())
        .add_stage("payments", EventStream::default())
        .add_stage_with_rules(
            "joined_sink",
            EventStream::default(),
            RuleEngine::new(),
            kb,
            DataContext::new(),
        )
        .join("orders", "payments", "joined_sink", join_coord, None);

    let topology = builder.build().expect("valid topology");
    topology.start().expect("start topology");

    let mut op = HashMap::new();
    op.insert(
        "orderId".to_string(),
        FactValue::String("ORD-1".to_string()),
    );
    topology
        .ingest(
            &RuleEvent::new("o1", "orders", "ORDER", ts(100), op),
            "orders",
        )
        .expect("ingest left");

    let mut pp = HashMap::new();
    pp.insert(
        "orderId".to_string(),
        FactValue::String("ORD-1".to_string()),
    );
    topology
        .ingest(
            &RuleEvent::new("p1", "payments", "PAYMENT", ts(105), pp),
            "payments",
        )
        .expect("ingest right");

    let sink_ctx = topology.stage_context("joined_sink").expect("sink context");
    assert_eq!(
        sink_ctx.get("JoinedProcessed"),
        Some(&FactValue::Boolean(true))
    );
}

#[tokio::test]
async fn test_pipeline_ring_buffer_projection_and_fail_pipeline_policy() {
    let inner = Arc::new(InMemoryEventSink::new("mem-sink"));
    let policy = SinkBatchPolicy {
        max_batch_size: 2,
        max_interval: Duration::from_secs(60),
        max_buffer_size: 16,
        ..SinkBatchPolicy::default()
    };
    let buffered = BufferedStreamSink::new(None, Arc::clone(&inner) as Arc<dyn StreamSink>, policy);
    buffered
        .write(RuleEvent::new("1", "s", "T", ts(1), HashMap::new()))
        .await
        .expect("write 1");
    buffered
        .write(RuleEvent::new("2", "s", "T", ts(2), HashMap::new()))
        .await
        .expect("write 2");
    assert_eq!(inner.get_batches().iter().map(Vec::len).sum::<usize>(), 2);

    let mut payload = HashMap::new();
    payload.insert("a".to_string(), FactValue::Integer(1));
    payload.insert("b".to_string(), FactValue::Integer(2));
    let ev = RuleEvent::new("swap", "s", "T", ts(1), payload);
    let swapped = ev.renaming_keys(&[("a", "b"), ("b", "a")]);
    assert_eq!(swapped.int("a"), Some(2));
    assert_eq!(swapped.int("b"), Some(1));

    let mut ctx = DataContext::new();
    ctx.insert("region", FactValue::String("APAC".to_string()));
    ctx.insert("tier", FactValue::Integer(3));
    let enriched = ev.enriching_from_context(&ctx, None, false);
    assert_eq!(enriched.string("region"), Some("APAC"));
    assert_eq!(enriched.int("tier"), Some(3));

    let mut builder = StreamTopologyBuilder::new();
    builder.add_stage("stage1", EventStream::default());
    let mut pipeline =
        StreamPipeline::new(builder.build().expect("topology"), Vec::new(), Vec::new());
    pipeline.start().await.expect("start pipeline");

    let schema = EventSchema::new().with_required_field("required_id", ExpectedFactType::String);
    let bad_evt = RuleEvent::new("bad", "s", "T", ts(10), HashMap::new());
    let err = pipeline.process_checked(
        &bad_evt,
        "stage1",
        Some(&schema),
        &DeadLetterPolicy::FailPipeline,
    );
    assert!(err.is_err());
    assert!(pipeline.is_failed());
    assert_eq!(pipeline.metrics().dead_letter_events_count, 1);
}

#[test]
fn test_wal_iso8601_export_and_path_traversal_guard() {
    let temp_dir = std::env::temp_dir().join("sarita_wal_sec_test");
    let _ = std::fs::remove_dir_all(&temp_dir);
    let storage =
        FileSessionWALStorage::new(&temp_dir, WALFormat::Json, 100, WALSyncPolicy::default())
            .expect("storage");
    let rec = SessionWALRecord::SessionCreated {
        session_id: "sess-1".to_string(),
        ruleset_name: "fraud".to_string(),
        timestamp_ms: 1_700_000_000_123,
    };
    storage.append(&rec, "sess-1").expect("append wal");
    let wal_file = storage.segment_path("sess-1").expect("segment path");
    let csv_file = temp_dir.join("export.csv");
    WalExporter::new()
        .export_single_file(&wal_file, &csv_file, false)
        .expect("export file");
    let csv = std::fs::read_to_string(&csv_file).expect("read csv");
    assert!(csv.contains("2023-11-14T22:13:20.123Z"));

    assert!(storage.segment_path("../etc/passwd").is_err());
    assert!(storage.segment_path("a/b").is_err());
    assert!(storage.segment_path("..").is_err());
    assert!(storage.segment_path("valid_session-01").is_ok());
    let _ = std::fs::remove_dir_all(&temp_dir);
}

#[tokio::test]
async fn test_grpc_frame_limit_and_full_rpc_surface() {
    let mut oversized = BytesMut::with_capacity(5);
    oversized.put_u8(0);
    oversized.put_u32(u32::MAX);
    assert!(matches!(
        decode_grpc_frame(&mut oversized),
        Err(StreamError::SerializationError(_))
    ));
    assert_eq!(MAX_GRPC_FRAME_BYTES, 16 * 1024 * 1024);

    let client = RuleEngineGrpcClient::new(Arc::new(RuleEngineGrpcService::default()));
    let csv = "RuleName, Amount >=, Discount =\nHighOrder, 100, 10\n";
    let summary = client
        .compile_decision_table("pricing_dt", csv, "1.0.0")
        .await
        .expect("compile dt");
    assert_eq!(summary.rule_count, 1);

    let sess = client
        .create_session(CreateSessionRequest {
            ruleset: "pricing_dt".into(),
            initial_facts: HashMap::new(),
        })
        .await
        .expect("create session");
    let mut facts = HashMap::new();
    facts.insert("Amount".to_string(), FactValueProto::IntVal(150));
    let updated = client
        .add_facts(AddFactsRequest {
            session_id: sess.session_id.clone(),
            facts,
        })
        .await
        .expect("add facts");
    assert!(updated.facts.contains_key("Amount"));

    let exec_resp = client
        .execute_session(ExecuteSessionRequest {
            session_id: sess.session_id.clone(),
            agenda_sequence: Vec::new(),
            max_cycle: 100,
            tracing: true,
        })
        .await
        .expect("execute session");
    assert_eq!(
        exec_resp.facts.get("Discount"),
        Some(&FactValueProto::IntVal(10))
    );

    let after_retract = client
        .retract_facts(RetractFactsRequest {
            session_id: sess.session_id.clone(),
            keys: vec!["Discount".to_string()],
        })
        .await
        .expect("retract facts");
    assert!(
        after_retract
            .retracted_keys
            .contains(&"Discount".to_string())
    );
    let _ = client
        .cancel_session(&sess.session_id)
        .await
        .expect("cancel");
    assert!(
        client
            .delete_session(&sess.session_id)
            .await
            .expect("delete")
            .success
    );

    let stream_info = client
        .create_cep_stream(CreateCEPStreamRequest {
            stream_id: "telemetry".into(),
            ruleset: String::new(),
            windows: Vec::new(),
        })
        .await
        .expect("create cep stream");
    assert_eq!(stream_info.stream_id, "telemetry");
    let emit_resp = client
        .emit_event(EmitEventRequest {
            stream_id: "telemetry".into(),
            event_type: "PING".into(),
            payload: HashMap::new(),
            timestamp_millis: 1000,
        })
        .await
        .expect("emit event");
    assert_eq!(emit_resp.event_count, 1);
    assert_eq!(
        client
            .get_cep_window_state("telemetry", "default")
            .await
            .expect("win")
            .event_count,
        1
    );
    assert_eq!(
        client
            .get_stream_stats("telemetry")
            .await
            .expect("stats")
            .streams[0]
            .total_events,
        1
    );
    let spatial_resp = client
        .evaluate_spatial_predicate(EvaluateSpatialPredicateRequest {
            predicate: "within_radius".to_string(),
            point: SpatialCoordinateProto {
                longitude: -122.4194,
                latitude: 37.7749,
            },
            target_point: Some(SpatialCoordinateProto {
                longitude: -122.4184,
                latitude: 37.7749,
            }),
            radius_meters: 500.0,
            polygon: Vec::new(),
            bbox: Vec::new(),
        })
        .await
        .expect("spatial predicate");
    assert!(spatial_resp.matched && spatial_resp.distance_meters > 0.0);
    assert!(
        client
            .destroy_cep_stream("telemetry")
            .await
            .expect("destroy")
            .success
    );
    let _app = create_app(AppState::new());
}
