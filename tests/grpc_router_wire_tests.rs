// Copyright (c) 2026 the Sarita project authors

//! Integration tests for Axum HTTP/2 wire routing and gRPC framing.

use axum::body::{Body, to_bytes};
use axum::http::{Request, StatusCode};
use bytes::BytesMut;
use sarita_stream::grpc::codec::{decode_grpc_frame, decode_message, encode_message};
use sarita_stream::grpc::server::build_grpc_router;
use sarita_stream::grpc::service::RuleEngineGrpcService;
use sarita_stream::grpc::types::*;
use std::collections::HashMap;
use std::sync::Arc;
use tower::ServiceExt;

#[tokio::test]
async fn test_grpc_router_wire_check_health() {
    let service = Arc::new(RuleEngineGrpcService::default());
    let app = build_grpc_router(service);

    let req_frame = encode_message(&HealthRequest {}).unwrap();
    let req = Request::builder()
        .method("POST")
        .uri("/sarita.stream.RuleEngineService/CheckHealth")
        .header("content-type", "application/grpc+json")
        .body(Body::from(req_frame))
        .unwrap();

    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers().get("grpc-status").unwrap().to_str().unwrap(),
        "0"
    );

    let body_bytes = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
    let mut buf = BytesMut::from(body_bytes.as_ref());
    let payload = decode_grpc_frame(&mut buf).unwrap().expect("frame payload");
    let health: HealthResponse = decode_message(&payload).unwrap();

    assert_eq!(health.status, "ok");
    assert_eq!(health.version, "1.0.0");
}

#[tokio::test]
async fn test_grpc_router_wire_register_and_execute() {
    let service = Arc::new(RuleEngineGrpcService::default());
    let app = build_grpc_router(service);

    // 1. Register
    let reg_msg = RegisterRulesetRequest {
        name: "math".to_string(),
        source: "rule Add { when X == 1 then Y = 2; }".to_string(),
        version: "1.0.0".to_string(),
    };
    let req = Request::builder()
        .method("POST")
        .uri("/sarita.stream.RuleEngineService/RegisterRuleset")
        .header("content-type", "application/grpc+json")
        .body(Body::from(encode_message(&reg_msg).unwrap()))
        .unwrap();

    let resp = app.clone().oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::OK);
    assert_eq!(
        resp.headers().get("grpc-status").unwrap().to_str().unwrap(),
        "0"
    );

    // 2. Execute
    let mut facts = HashMap::new();
    facts.insert("X".to_string(), FactValueProto::IntVal(1));
    let exec_msg = ExecuteRequest {
        ruleset: "math".to_string(),
        facts,
        agenda_sequence: vec![],
        max_cycle: 10,
        tracing: false,
    };
    let req2 = Request::builder()
        .method("POST")
        .uri("/sarita.stream.RuleEngineService/Execute")
        .header("content-type", "application/grpc+json")
        .body(Body::from(encode_message(&exec_msg).unwrap()))
        .unwrap();

    let resp2 = app.oneshot(req2).await.unwrap();
    assert_eq!(resp2.status(), StatusCode::OK);

    let body_bytes2 = to_bytes(resp2.into_body(), usize::MAX).await.unwrap();
    let mut buf2 = BytesMut::from(body_bytes2.as_ref());
    let payload2 = decode_grpc_frame(&mut buf2).unwrap().expect("exec payload");
    let exec_resp: ExecuteResponse = decode_message(&payload2).unwrap();

    assert_eq!(exec_resp.ruleset, "math");
    assert_eq!(exec_resp.facts.get("Y"), Some(&FactValueProto::IntVal(2)));
}

/// The service had another package name until 2026-12-25. A client that still uses it gets an error, not an answer.
#[tokio::test]
async fn test_grpc_router_does_not_answer_the_old_service_name() {
    let app = build_grpc_router(Arc::new(RuleEngineGrpcService::default()));
    let req = Request::builder()
        .method("POST")
        .uri("/grule.RuleEngineService/CheckHealth")
        .header("content-type", "application/grpc+json")
        .body(Body::from(encode_message(&HealthRequest {}).unwrap()))
        .unwrap();
    let resp = app.oneshot(req).await.unwrap();
    assert_eq!(resp.status(), StatusCode::NOT_FOUND);
}
