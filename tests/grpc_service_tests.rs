// Copyright (c) 2026 the Sarita project authors

//! Comprehensive integration tests for M21 gRPC microservice subsystem.

use sarita_stream::grpc::*;
use sarita_stream::model::FactValue;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::mpsc;

fn test_service() -> (Arc<RuleEngineGrpcService>, RuleEngineGrpcClient) {
    let service = Arc::new(RuleEngineGrpcService::default());
    let client = RuleEngineGrpcClient::new(Arc::clone(&service));
    (service, client)
}

#[tokio::test]
async fn test_grpc_health_and_ruleset_lifecycle() {
    let (_service, client) = test_service();

    // 1. Check health
    let health = client.check_health().await.unwrap();
    assert_eq!(health.status, "ok");
    assert_eq!(health.version, "1.0.0");
    assert_eq!(health.active_rulesets, 0);

    // 2. Register ruleset
    let grl = r#"
        rule CheckAge "Verify eligibility" salience 10 {
            when
                User.Age >= 18
            then
                User.Status = "Adult";
        }
    "#;
    let summary = client
        .register_ruleset("eligibility", grl, "1.0.0")
        .await
        .unwrap();
    assert_eq!(summary.name, "eligibility");
    assert_eq!(summary.rule_count, 1);
    assert_eq!(summary.rule_names, vec!["CheckAge"]);

    // 3. List rulesets
    let list = client.list_rulesets().await.unwrap();
    assert_eq!(list.rulesets.len(), 1);
    assert_eq!(list.rulesets[0].name, "eligibility");

    // 4. Delete ruleset
    let del = client.delete_ruleset("eligibility").await.unwrap();
    assert!(del.success);
    let list_after = client.list_rulesets().await.unwrap();
    assert_eq!(list_after.rulesets.len(), 0);
}

#[tokio::test]
async fn test_grpc_stateless_and_batch_execute() {
    let (_service, client) = test_service();

    let grl = r#"
        rule DiscountRule "Apply volume discount" salience 1 {
            when
                Order.Amount > 100
            then
                Order.Discount = 10;
        }
    "#;
    client
        .register_ruleset("pricing", grl, "1.0.0")
        .await
        .unwrap();

    // 1. Single execute with tracing
    let mut facts = HashMap::new();
    let mut order = HashMap::new();
    order.insert("Amount".to_string(), FactValueProto::IntVal(250));
    facts.insert("Order".to_string(), FactValueProto::MapVal(order));

    let resp = client
        .execute(ExecuteRequest {
            ruleset: "pricing".to_string(),
            facts: facts.clone(),
            agenda_sequence: vec![],
            max_cycle: 100,
            tracing: true,
        })
        .await
        .unwrap();

    assert_eq!(resp.ruleset, "pricing");
    assert!(resp.total_cycles >= 1);
    assert!(!resp.traces.is_empty());
    assert_eq!(resp.traces[0].rule_name, "DiscountRule");

    let order_fact = resp.facts.get("Order").unwrap();
    if let FactValueProto::MapVal(map) = order_fact {
        assert_eq!(map.get("Discount"), Some(&FactValueProto::IntVal(10)));
    } else {
        panic!("Expected MapVal for Order");
    }

    // 2. Batch execute
    let mut item1 = HashMap::new();
    let mut order1 = HashMap::new();
    order1.insert("Amount".to_string(), FactValueProto::IntVal(50));
    item1.insert("Order".to_string(), FactValueProto::MapVal(order1));

    let mut item2 = HashMap::new();
    let mut order2 = HashMap::new();
    order2.insert("Amount".to_string(), FactValueProto::IntVal(300));
    item2.insert("Order".to_string(), FactValueProto::MapVal(order2));

    let batch_resp = client
        .execute_batch(BatchExecuteRequest {
            ruleset: "pricing".to_string(),
            items: vec![item1, item2],
            agenda_sequence: vec![],
            max_cycle: 100,
        })
        .await
        .unwrap();

    assert_eq!(batch_resp.total_items, 2);
    assert_eq!(batch_resp.results.len(), 2);
}

#[tokio::test]
async fn test_grpc_session_lifecycle() {
    let (_service, client) = test_service();

    let grl = r#"
        rule FlagRule "Flag status" salience 1 {
            when
                Account.Balance < 0
            then
                Account.Overdrawn = true;
        }
    "#;
    client
        .register_ruleset("banking", grl, "1.0.0")
        .await
        .unwrap();

    let mut initial_facts = HashMap::new();
    let mut account = HashMap::new();
    account.insert("Balance".to_string(), FactValueProto::IntVal(-50));
    initial_facts.insert("Account".to_string(), FactValueProto::MapVal(account));

    let session = client
        .create_session(CreateSessionRequest {
            ruleset: "banking".to_string(),
            initial_facts,
        })
        .await
        .unwrap();

    assert!(!session.session_id.is_empty());
    assert_eq!(session.ruleset, "banking");
    assert_eq!(session.status, "idle");
    assert_eq!(session.fact_count, 1);

    let fetched = client.get_session(&session.session_id).await.unwrap();
    assert_eq!(fetched.session_id, session.session_id);
    assert_eq!(fetched.status, "idle");
}

#[tokio::test]
async fn test_grpc_linting_and_decision_table() {
    let (_service, client) = test_service();

    // 1. Lint valid GRL
    let valid_grl = r#"
        rule GoodRule "Valid" salience 5 {
            when
                X > 10
            then
                Y = 20;
        }
    "#;
    let lint_res = client.lint_ruleset(valid_grl).await.unwrap();
    assert!(lint_res.is_valid);

    // 2. Lint invalid syntax GRL
    let invalid_grl = "rule BadRule { when syntax error";
    let bad_lint = client.lint_ruleset(invalid_grl).await.unwrap();
    assert!(!bad_lint.is_valid);
    assert!(!bad_lint.diagnostics.is_empty());

    // 3. Compile CSV Decision Table
    let csv = "\
RuleName, Score >=, Grade =
RuleA, 90, \"A\"
RuleB, 0, \"B\"
";

    let dt_summary = client
        .compile_decision_table("grading_table", csv, "1.0.0")
        .await
        .unwrap();
    assert_eq!(dt_summary.name, "grading_table");
    assert_eq!(dt_summary.rule_count, 2);
}

#[tokio::test]
async fn test_grpc_bi_directional_and_server_streaming() {
    let (_service, client) = test_service();

    // 1. Bi-directional ingestion streaming
    let (tx_req, rx_req) = mpsc::channel(10);
    let (tx_resp, mut rx_resp) = mpsc::channel(10);

    let client_clone = client.clone();
    tokio::spawn(async move {
        client_clone.ingest_event_stream(rx_req, tx_resp).await;
    });

    let mut payload = HashMap::new();
    payload.insert("temp".to_string(), FactValue::Real(25.4));
    let event = RuleEventProto {
        id: "evt-001".to_string(),
        stream_id: "sensors".to_string(),
        event_type: "temperature".to_string(),
        timestamp_millis: 1_700_000_000_000,
        ingested_at_millis: 1_700_000_000_000,
        payload: fact_map_to_proto(&payload),
    };

    tx_req
        .send(IngestEventRequestProto::Event(event))
        .await
        .unwrap();

    let wm = WatermarkProto {
        timestamp_millis: 1_700_000_001_000,
    };
    tx_req
        .send(IngestEventRequestProto::Watermark(wm.clone()))
        .await
        .unwrap();

    // Await watermark ack
    let ack = rx_resp.recv().await.unwrap();
    match ack {
        IngestEventResponseProto::WatermarkAck(ack_wm) => {
            assert_eq!(ack_wm.timestamp_millis, 1_700_000_001_000);
        }
        _ => panic!("Expected WatermarkAck"),
    }

    // 2. Server-streaming subscription egress
    let (tx_egress, mut rx_egress) = mpsc::channel(10);
    client
        .subscribe_stream_events("sensors", 1, tx_egress)
        .await;

    let msg = rx_egress.recv().await.unwrap();
    assert_eq!(msg.message_type, "heartbeat");
    assert_eq!(msg.stream_id, "sensors");
}
