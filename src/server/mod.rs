// Copyright (c) 2026 the Sarita project authors

//! High-performance Axum REST microservices, WAL persistence, and telemetry server.

pub mod app;
pub mod dto;
pub mod routes;
pub mod state;
pub mod visualizer;
pub mod wal;

pub use app::{AppState, create_app};
pub use dto::*;
pub use state::{
    CEPEventDto, CEPStreamIngestSummary, CEPStreamManager, CEPStreamStats, CEPWindowConfig,
    CEPWindowSnapshot, EngineMetricsCollector, RuleDetail, RulesetRepository, RulesetSummary,
    SessionManager,
};
pub use visualizer::render_html;
pub use wal::{FileSessionWALStorage, SessionSnapshot, SessionWALRecord, WALFormat, WALSyncPolicy};
