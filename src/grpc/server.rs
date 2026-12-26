// Copyright (c) 2026 the Sarita project authors

//! HTTP/2 gRPC server dispatching framed RPC requests via Axum.

#![allow(clippy::wildcard_imports, clippy::needless_pass_by_value)]

use crate::grpc::codec::{
    GrpcStatus, GrpcStatusCode, decode_grpc_frame, decode_message, encode_message,
};
use crate::grpc::service::RuleEngineGrpcService;
use axum::Router;
use axum::body::Bytes;
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use bytes::BytesMut;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::future::Future;
use std::sync::Arc;

/// Builds the Axum router for the `sarita.stream.RuleEngineService` gRPC service.
///
/// Until 2026-12-25 the service had another package name; a call to an old path is answered with HTTP 404.
pub fn build_grpc_router(service: Arc<RuleEngineGrpcService>) -> Router {
    let mut router = Router::new();
    router = add_core_routes(router, &service);
    router = add_session_routes(router, &service);
    router = add_cep_and_tooling_routes(router, &service);
    router
}

fn add_core_routes(router: Router, s: &Arc<RuleEngineGrpcService>) -> Router {
    router
        .route(
            "/sarita.stream.RuleEngineService/CheckHealth",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch_default(b, move |r| async move { s.check_health(r).await })
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/RegisterRuleset",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch(b, move |r| async move { s.register_ruleset(r).await })
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/ListRulesets",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| {
                    dispatch_default(b, move |r| async move { s.list_rulesets(r).await })
                }
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/DeleteRuleset",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch(b, move |r| async move { s.delete_ruleset(r).await })
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/Execute",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch(b, move |r| async move { s.execute(r).await })
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/ExecuteBatch",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch(b, move |r| async move { s.execute_batch(r).await })
            }),
        )
}

fn add_session_routes(router: Router, s: &Arc<RuleEngineGrpcService>) -> Router {
    router
        .route(
            "/sarita.stream.RuleEngineService/CreateSession",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch(b, move |r| async move { s.create_session(r).await })
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/GetSession",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch(b, move |r| async move { s.get_session(r).await })
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/GetFacts",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch(b, move |r| async move { s.get_facts(r).await })
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/GetSessionFacts",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch(b, move |r| async move { s.get_session_facts(r).await })
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/AddFacts",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch(b, move |r| async move { s.add_facts(r).await })
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/SetSessionFacts",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch(b, move |r| async move { s.set_session_facts(r).await })
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/RetractFacts",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch(b, move |r| async move { s.retract_facts(r).await })
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/ExecuteSession",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch(b, move |r| async move { s.execute_session(r).await })
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/CancelSession",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch(b, move |r| async move { s.cancel_session(r).await })
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/DeleteSession",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch(b, move |r| async move { s.delete_session(r).await })
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/DestroySession",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch(b, move |r| async move { s.destroy_session(r).await })
            }),
        )
}

fn add_cep_and_tooling_routes(router: Router, s: &Arc<RuleEngineGrpcService>) -> Router {
    router
        .route(
            "/sarita.stream.RuleEngineService/CreateCEPStream",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch(b, move |r| async move { s.create_cep_stream(r).await })
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/DestroyCEPStream",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch(b, move |r| async move { s.destroy_cep_stream(r).await })
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/ClearStream",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch(b, move |r| async move { s.clear_stream(r).await })
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/EmitEvent",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch(b, move |r| async move { s.emit_event(r).await })
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/IngestCEPEvent",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch(b, move |r| async move { s.ingest_cep_event(r).await })
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/GetCEPWindowState",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch(b, move |r| async move { s.get_cep_window_state(r).await })
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/GetStreamStats",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| {
                    dispatch_default(b, move |r| async move { s.get_stream_stats(r).await })
                }
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/GetCEPStreamStats",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| {
                    dispatch_default(b, move |r| async move { s.get_cep_stream_stats(r).await })
                }
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/EvaluateSpatialPredicate",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| {
                    dispatch(
                        b,
                        move |r| async move { s.evaluate_spatial_predicate(r).await },
                    )
                }
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/LintRuleset",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| dispatch(b, move |r| async move { s.lint_ruleset(r).await })
            }),
        )
        .route(
            "/sarita.stream.RuleEngineService/CompileDecisionTable",
            post({
                let s = Arc::clone(s);
                move |b: Bytes| {
                    dispatch(b, move |r| async move { s.compile_decision_table(r).await })
                }
            }),
        )
}

fn build_grpc_response(payload: Bytes, status_code: i32) -> Response {
    let mut headers = HeaderMap::new();
    headers.insert(
        "content-type",
        HeaderValue::from_static("application/grpc+json"),
    );
    headers.insert(
        "grpc-status",
        HeaderValue::from_str(&status_code.to_string()).unwrap_or(HeaderValue::from_static("0")),
    );
    (StatusCode::OK, headers, payload).into_response()
}

fn extract_payload<T: DeserializeOwned>(body: Bytes) -> Result<T, GrpcStatus> {
    let mut buf = BytesMut::from(body.as_ref());
    let payload = decode_grpc_frame(&mut buf)
        .map_err(GrpcStatus::from)?
        .ok_or_else(|| {
            GrpcStatus::error(GrpcStatusCode::InvalidArgument, "Incomplete gRPC frame")
        })?;
    decode_message(&payload).map_err(GrpcStatus::from)
}

async fn dispatch<Req, Resp, F, Fut>(body: Bytes, handler: F) -> Response
where
    Req: DeserializeOwned,
    Resp: Serialize,
    F: FnOnce(Req) -> Fut,
    Fut: Future<Output = Result<Resp, GrpcStatus>>,
{
    let req = match extract_payload::<Req>(body) {
        Ok(r) => r,
        Err(e) => return build_grpc_response(Bytes::new(), e.code as i32),
    };
    match handler(req).await {
        Ok(resp) => build_grpc_response(encode_message(&resp).unwrap_or_default(), 0),
        Err(e) => build_grpc_response(Bytes::new(), e.code as i32),
    }
}

async fn dispatch_default<Req, Resp, F, Fut>(body: Bytes, handler: F) -> Response
where
    Req: DeserializeOwned + Default,
    Resp: Serialize,
    F: FnOnce(Req) -> Fut,
    Fut: Future<Output = Result<Resp, GrpcStatus>>,
{
    let req = if body.is_empty() {
        Req::default()
    } else {
        extract_payload::<Req>(body).unwrap_or_default()
    };
    match handler(req).await {
        Ok(resp) => build_grpc_response(encode_message(&resp).unwrap_or_default(), 0),
        Err(e) => build_grpc_response(Bytes::new(), e.code as i32),
    }
}
