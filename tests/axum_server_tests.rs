// Copyright (c) 2026 the Sarita project authors

//! Integration tests for Axum REST API endpoints, routing, and inference execution.

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use sarita_stream::server::{AppState, create_app};
use tower::ServiceExt;

#[tokio::test]
async fn test_health_endpoint() {
    let app = create_app(AppState::new());

    let req = Request::builder()
        .uri("/health")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["active_rulesets"], 0);
}

#[tokio::test]
async fn test_functions_catalog_endpoint() {
    let app = create_app(AppState::new());

    let req = Request::builder()
        .uri("/api/v1/functions")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(json["total_functions"].as_u64().unwrap() > 0);
}

#[tokio::test]
async fn test_ruleset_crud_and_stateless_execution() {
    let app = create_app(AppState::new());

    // 1. Register ruleset via GRL
    let grl = r#"
        rule DiscountRule "Apply discount for high spenders" salience 10 {
            when TotalSpend >= 100
            then Discount = 15;
        }
    "#;

    let payload = serde_json::json!({
        "name": "Discounts",
        "grl": grl,
        "version": "1.0.0"
    });

    let req = Request::builder()
        .uri("/api/v1/rulesets")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_vec(&payload).unwrap()))
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 2. Query ruleset details
    let req = Request::builder()
        .uri("/api/v1/rulesets/Discounts")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let detail: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(detail["rule_count"], 1);

    // 3. Execute statelessly
    let exec_payload = serde_json::json!({
        "facts": {
            "TotalSpend": 150
        }
    });

    let req = Request::builder()
        .uri("/api/v1/rulesets/Discounts/execute")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_vec(&exec_payload).unwrap()))
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let exec_res: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(exec_res["facts"]["Discount"], 15);
    assert_eq!(exec_res["total_cycles"], 1);

    // 4. Batch execute
    let batch_payload = serde_json::json!({
        "items": [
            {"TotalSpend": 50},
            {"TotalSpend": 200}
        ]
    });

    let req = Request::builder()
        .uri("/api/v1/rulesets/Discounts/batch")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_vec(&batch_payload).unwrap()))
        .unwrap();

    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let batch_res: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(batch_res["total_items"], 2);
    assert_eq!(batch_res["results"][1]["Discount"], 15);
}

#[tokio::test]
async fn test_decision_table_upload() {
    let app = create_app(AppState::new());

    let csv = "RuleName, Grade ==, Bonus =\nRuleA, \"A\", 1000\nRuleB, \"B\", 500\n";
    let payload = serde_json::json!({
        "csv": csv,
        "default_salience": 5
    });

    let req = Request::builder()
        .uri("/api/v1/rulesets/BonusTable/decision-table")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_vec(&payload).unwrap()))
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(json["name"], "BonusTable");
    assert_eq!(json["rule_count"], 2);
}

#[tokio::test]
async fn test_stateful_session_lifecycle_and_inference() {
    let app = create_app(AppState::new());

    // Register ruleset first
    let grl = r#"
        rule StatusUpgrade "Upgrade active accounts" {
            when Points >= 100
            then Tier = "Gold";
        }
    "#;
    let payload = serde_json::json!({"name": "Loyalty", "grl": grl});
    let req = Request::builder()
        .uri("/api/v1/rulesets")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_vec(&payload).unwrap()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 1. Create stateful session
    let sess_payload = serde_json::json!({
        "ruleset": "Loyalty",
        "initial_facts": {
            "Points": 50
        }
    });
    let req = Request::builder()
        .uri("/api/v1/sessions")
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_vec(&sess_payload).unwrap()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let sess_info: serde_json::Value = serde_json::from_slice(&body).unwrap();
    let session_id = sess_info["session_id"].as_str().unwrap();

    // 2. Assert additional points into session
    let add_payload = serde_json::json!({
        "facts": {
            "Points": 120
        }
    });
    let req = Request::builder()
        .uri(format!("/api/v1/sessions/{session_id}/facts"))
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(serde_json::to_vec(&add_payload).unwrap()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    // 3. Execute session
    let req = Request::builder()
        .uri(format!("/api/v1/sessions/{session_id}/execute"))
        .method("POST")
        .header("content-type", "application/json")
        .body(Body::from(b"{}".to_vec()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let exec_res: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(exec_res["facts"]["Tier"], "Gold");

    // 4. Retract fact key
    let req = Request::builder()
        .uri(format!("/api/v1/sessions/{session_id}/facts/Tier"))
        .method("DELETE")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let facts_res: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(
        facts_res["retracted_keys"]
            .as_array()
            .unwrap()
            .contains(&serde_json::json!("Tier"))
    );

    // 5. Delete session
    let req = Request::builder()
        .uri(format!("/api/v1/sessions/{session_id}"))
        .method("DELETE")
        .body(Body::empty())
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_metrics_prometheus_endpoint() {
    let app = create_app(AppState::new());

    let req = Request::builder()
        .uri("/metrics")
        .method("GET")
        .body(Body::empty())
        .unwrap();

    let res = app.oneshot(req).await.unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let body = to_bytes(res.into_body(), usize::MAX).await.unwrap();
    let text = String::from_utf8(body.to_vec()).unwrap();
    assert!(text.contains("sarita_rulesets_loaded"));
    assert!(text.contains("sarita_executions_total"));
}
