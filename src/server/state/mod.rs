// Copyright (c) 2026 the Sarita project authors

//! State management layer for rulesets, active sessions, CEP streams, facts, and metrics.

pub mod cep_dto;
pub mod cep_manager;
pub mod fact_bridge;
pub mod metrics;
pub mod recovery;
pub mod repository;
pub mod session;
pub mod session_manager;
pub mod stream_hub;

pub use cep_dto::{
    CEPEventDto, CEPStreamIngestSummary, CEPStreamStats, CEPWindowConfig, CEPWindowSnapshot,
};
pub use cep_manager::CEPStreamManager;
pub use fact_bridge::{
    apply_json_facts_to_context, extract_facts_from_context, fact_value_to_json, facts_to_json_map,
    json_map_to_facts, json_to_fact_value,
};
pub use metrics::EngineMetricsCollector;
pub use recovery::reconstruct_session;
pub use repository::{RuleDetail, RulesetRepository, RulesetSummary};
pub use session::{RuleSession, SessionStatus};
pub use session_manager::SessionManager;
pub use stream_hub::StreamEventHub;
