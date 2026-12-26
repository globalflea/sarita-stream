// Copyright (c) 2026 the Sarita project authors

//! Route definitions and Axum router assembly.

pub mod dashboard;
pub mod execution;
pub mod health;
pub mod metrics;
pub mod playground;
pub mod rulesets;
pub mod sessions;
pub mod sse;
pub mod streams;
pub mod ws;

use axum::Router;
use axum::routing::{delete, get, post};

use crate::server::app::AppState;

/// Assembles the complete Axum application router with all REST API endpoints.
pub fn build_api_router() -> Router<AppState> {
    Router::new()
        .route("/", get(dashboard::dashboard_handler))
        .route("/dashboard", get(dashboard::dashboard_handler))
        .route("/health", get(health::health_handler))
        .route("/metrics", get(metrics::metrics_handler))
        .route(
            "/api/v1/rulesets",
            get(rulesets::list_rulesets).post(rulesets::register_ruleset),
        )
        .route(
            "/api/v1/rulesets/{name}",
            get(rulesets::get_ruleset).delete(rulesets::delete_ruleset),
        )
        .route(
            "/api/v1/rulesets/{name}/decision-table",
            post(rulesets::register_decision_table),
        )
        .route(
            "/api/v1/rulesets/{name}/execute",
            post(execution::execute_ruleset),
        )
        .route(
            "/api/v1/rulesets/{name}/batch",
            post(execution::batch_execute),
        )
        .route("/api/v1/functions", get(rulesets::list_functions))
        .route("/api/v1/sessions", post(sessions::create_session))
        .route(
            "/api/v1/sessions/{id}",
            get(sessions::get_session).delete(sessions::delete_session),
        )
        .route(
            "/api/v1/sessions/{id}/facts",
            get(sessions::get_session_facts).post(sessions::add_session_facts),
        )
        .route(
            "/api/v1/sessions/{id}/facts/{key}",
            delete(sessions::retract_session_fact),
        )
        .route(
            "/api/v1/sessions/{id}/retract",
            post(sessions::retract_session_facts_batch),
        )
        .route(
            "/api/v1/sessions/{id}/execute",
            post(sessions::execute_session),
        )
        .route(
            "/api/v1/streams",
            get(streams::list_streams).post(streams::create_stream),
        )
        .route(
            "/api/v1/streams/{id}",
            get(streams::get_stream_stats).delete(streams::destroy_stream),
        )
        .route(
            "/api/v1/streams/{id}/ingest",
            post(streams::ingest_stream_event),
        )
        .route("/api/v1/streams/{id}/stats", get(streams::get_stream_stats))
        .route(
            "/api/v1/streams/{id}/windows/{win}",
            get(streams::get_stream_window),
        )
        .route("/api/v1/events/sse", get(sse::sse_events_handler))
        .route("/api/v1/cep/ws", get(ws::ws_handler))
        .route("/ws/cep", get(ws::ws_handler))
        .route(
            "/api/v1/playground/execute",
            post(playground::playground_execute),
        )
}
