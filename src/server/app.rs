// Copyright (c) 2026 the Sarita project authors

//! Axum application initialization and server configuration.

use std::sync::Arc;

use axum::Router;
use tower_http::cors::CorsLayer;

use super::routes::build_api_router;
use super::state::{
    CEPStreamManager, EngineMetricsCollector, RulesetRepository, SessionManager, StreamEventHub,
};

/// Shared application state accessible to all Axum route handlers.
#[derive(Clone)]
pub struct AppState {
    /// In-memory catalog of compiled rulesets.
    pub repository: Arc<RulesetRepository>,
    /// State manager for active rule sessions.
    pub session_manager: Arc<SessionManager>,
    /// State manager for named CEP event streams.
    pub cep_manager: Arc<CEPStreamManager>,
    /// Real-time metrics and latency aggregator.
    pub metrics: Arc<EngineMetricsCollector>,
    /// Real-time SSE broadcasting hub.
    pub hub: Arc<StreamEventHub>,
}

impl AppState {
    /// Creates a new default application state.
    #[must_use]
    pub fn new() -> Self {
        Self {
            repository: Arc::new(RulesetRepository::new()),
            session_manager: Arc::new(SessionManager::new()),
            cep_manager: Arc::new(CEPStreamManager::new()),
            metrics: Arc::new(EngineMetricsCollector::new()),
            hub: Arc::new(StreamEventHub::new()),
        }
    }

    /// Creates an application state with custom repository, session manager, and metrics collector.
    #[must_use]
    pub fn with_components(
        repository: Arc<RulesetRepository>,
        session_manager: Arc<SessionManager>,
        metrics: Arc<EngineMetricsCollector>,
    ) -> Self {
        Self {
            repository,
            session_manager,
            cep_manager: Arc::new(CEPStreamManager::new()),
            metrics,
            hub: Arc::new(StreamEventHub::new()),
        }
    }
}

impl Default for AppState {
    fn default() -> Self {
        Self::new()
    }
}

/// Constructs a fully-configured Axum [`Router`] ready to bind to a TCP listener.
pub fn create_app(state: AppState) -> Router {
    build_api_router()
        .layer(CorsLayer::permissive())
        .with_state(state)
}
