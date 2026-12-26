// Copyright (c) 2026 the Sarita project authors

//! Prometheus metrics exporter endpoint.

use axum::extract::State;
use axum::http::StatusCode;
use axum::http::header::{HeaderName, HeaderValue};
use axum::response::{IntoResponse, Response};

use crate::server::app::AppState;

/// `GET /metrics`
///
/// Renders engine execution telemetry in standard Prometheus text format.
pub async fn metrics_handler(State(state): State<AppState>) -> Response {
    let body = state
        .metrics
        .render_prometheus_text(state.repository.count(), state.session_manager.count());

    (
        StatusCode::OK,
        [(
            HeaderName::from_static("content-type"),
            HeaderValue::from_static("text/plain; version=0.0.4; charset=utf-8"),
        )],
        body,
    )
        .into_response()
}
