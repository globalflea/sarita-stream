// Copyright (c) 2026 the Sarita project authors

//! Health check endpoint implementation.

use axum::Json;
use axum::extract::State;

use crate::server::app::AppState;
use crate::server::dto::HealthResponse;

/// `GET /health`
///
/// Returns service health status and summary counts.
pub async fn health_handler(State(state): State<AppState>) -> Json<HealthResponse> {
    Json(HealthResponse {
        status: "ok".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        active_rulesets: state.repository.count(),
        active_sessions: state.session_manager.count(),
    })
}
