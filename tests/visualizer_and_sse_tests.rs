// Copyright (c) 2026 the Sarita project authors

//! Integration tests for the interactive web visualizer console, SSE event stream,
//! and GRL playground execution endpoints.

use std::collections::HashMap;

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode, header};
use sarita_stream::server::app::{AppState, create_app};
use sarita_stream::server::routes::playground::{
    PlaygroundExecuteRequest, PlaygroundExecuteResponse,
};
use tower::ServiceExt;

#[tokio::test]
async fn test_dashboard_root_endpoint_html() {
    let state = AppState::new();
    let app = create_app(state);

    let req = Request::builder()
        .uri("/")
        .method("GET")
        .body(Body::empty())
        .expect("invariant: valid request");

    let resp = app.oneshot(req).await.expect("handler success");
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers()
            .get(header::CONTENT_TYPE)
            .expect("content-type present"),
        "text/html; charset=utf-8"
    );

    let bytes = to_bytes(resp.into_body(), usize::MAX)
        .await
        .expect("body read");
    let html = String::from_utf8(bytes.to_vec()).expect("valid utf-8");

    assert!(html.contains("<title>Sarita Stream"));
    assert!(html.contains("GRL Playground"));
    assert!(html.contains("tab-overview"));
    assert!(html.contains("tab-playground"));
    assert!(html.contains("tab-rulesets"));
    assert!(html.contains("tab-sessions"));
    assert!(html.contains("tab-streams"));
}

#[tokio::test]
async fn test_dashboard_alias_endpoint_html() {
    let state = AppState::new();
    let app = create_app(state);

    let req = Request::builder()
        .uri("/dashboard")
        .method("GET")
        .body(Body::empty())
        .expect("invariant: valid request");

    let resp = app.oneshot(req).await.expect("handler success");
    assert_eq!(resp.status(), StatusCode::OK);

    let bytes = to_bytes(resp.into_body(), usize::MAX)
        .await
        .expect("body read");
    let html = String::from_utf8(bytes.to_vec()).expect("valid utf-8");
    assert!(html.contains("Sarita Stream"));
}

#[tokio::test]
async fn test_playground_execute_success() {
    let state = AppState::new();
    let mut rx = state.hub.subscribe();
    let app = create_app(state);

    let mut facts = HashMap::new();
    facts.insert("IsVip".to_string(), serde_json::json!(true));
    facts.insert("Discount".to_string(), serde_json::json!(0));

    let payload = PlaygroundExecuteRequest {
        script: r#"
rule ApplyVipDiscount "Apply VIP discount rate" salience 10 {
    when IsVip == true
    then Discount = 20;
}
"#
        .to_string(),
        facts: Some(facts),
    };

    let req = Request::builder()
        .uri("/api/v1/playground/execute")
        .method("POST")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(serde_json::to_vec(&payload).expect("serialize")))
        .expect("invariant: valid request");

    let resp = app.oneshot(req).await.expect("handler success");
    assert_eq!(resp.status(), StatusCode::OK);

    let bytes = to_bytes(resp.into_body(), usize::MAX)
        .await
        .expect("body read");
    let result: PlaygroundExecuteResponse = serde_json::from_slice(&bytes).expect("deserialize");

    assert!(result.success);
    assert_eq!(result.fired_rules, vec!["ApplyVipDiscount".to_string()]);
    assert_eq!(result.facts.get("Discount"), Some(&serde_json::json!(20)));
    assert!(result.error.is_none());

    // Verify event was broadcasted to stream hub
    let broadcast_event = rx.recv().await.expect("receive broadcast event");
    assert!(broadcast_event.contains("playground_execution"));
    assert!(broadcast_event.contains("ApplyVipDiscount"));
}

#[tokio::test]
async fn test_playground_execute_syntax_error() {
    let state = AppState::new();
    let app = create_app(state);

    let payload = PlaygroundExecuteRequest {
        script: "rule BrokenRule { when { !!@@@ } then {} }".to_string(),
        facts: None,
    };

    let req = Request::builder()
        .uri("/api/v1/playground/execute")
        .method("POST")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(serde_json::to_vec(&payload).expect("serialize")))
        .expect("invariant: valid request");

    let resp = app.oneshot(req).await.expect("handler success");
    assert_eq!(resp.status(), StatusCode::OK);

    let bytes = to_bytes(resp.into_body(), usize::MAX)
        .await
        .expect("body read");
    let result: PlaygroundExecuteResponse = serde_json::from_slice(&bytes).expect("deserialize");

    assert!(!result.success);
    assert!(result.fired_rules.is_empty());
    assert!(result.error.is_some());
    let err = result.error.expect("error present");
    assert!(err.contains("Syntax Error"));
}

#[tokio::test]
async fn test_sse_endpoint_headers() {
    let state = AppState::new();
    let app = create_app(state);

    let req = Request::builder()
        .uri("/api/v1/events/sse")
        .method("GET")
        .body(Body::empty())
        .expect("invariant: valid request");

    let resp = app.oneshot(req).await.expect("handler success");
    assert_eq!(resp.status(), StatusCode::OK);

    let content_type = resp
        .headers()
        .get(header::CONTENT_TYPE)
        .expect("content-type present")
        .to_str()
        .expect("utf-8");

    assert!(content_type.contains("text/event-stream"));
}
