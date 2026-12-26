// Copyright (c) 2026 the Sarita project authors

//! Data Transfer Objects (DTOs) for Axum REST API endpoints.

use super::state::RuleDetail;
use std::collections::HashMap;

/// Health and readiness probe response.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct HealthResponse {
    /// Overall health status string (e.g. "ok").
    pub status: String,
    /// `Sarita Stream` version string.
    pub version: String,
    /// Number of compiled rulesets in memory.
    pub active_rulesets: usize,
    /// Number of active rule sessions.
    pub active_sessions: usize,
}

/// Request to register a new ruleset from raw GRL text.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RegisterRulesetRequest {
    /// Name under which to register the ruleset.
    pub name: String,
    /// GRL rule script content.
    pub grl: String,
    /// Optional semantic version string.
    pub version: Option<String>,
}

/// Request to register or update a ruleset from a CSV Decision Table.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct DecisionTableUploadRequest {
    /// Raw CSV table content.
    pub csv: String,
    /// Optional rule salience fallback.
    pub default_salience: Option<i64>,
    /// Optional agenda group fallback.
    pub default_agenda_group: Option<String>,
    /// Optional hit policy (`FirstMatch` or `RuleOrder`).
    pub hit_policy: Option<String>,
}

/// Detailed ruleset inspection response.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RulesetDetailResponse {
    /// Ruleset name.
    pub name: String,
    /// Ruleset version.
    pub version: String,
    /// Number of compiled rules.
    pub rule_count: usize,
    /// List of rule definitions.
    pub rules: Vec<RuleDetail>,
}

/// Request to execute rules against a map of facts statelessly.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
pub struct ExecuteRulesetRequest {
    /// Fact attributes to insert into working memory.
    #[serde(default)]
    pub facts: HashMap<String, serde_json::Value>,
    /// Maximum allowed inference cycles (loop prevention).
    #[serde(default)]
    pub max_cycle: Option<usize>,
}

/// Response from a stateless rule execution.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct ExecuteRulesetResponse {
    /// Evaluated ruleset name.
    pub ruleset: String,
    /// Resulting facts in working memory.
    pub facts: HashMap<String, serde_json::Value>,
    /// Total rule firing cycles executed.
    pub total_cycles: usize,
    /// Duration of execution in seconds.
    pub duration_seconds: f64,
}

/// Request for batch rule scoring across multiple inputs.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BatchExecuteRequest {
    /// List of fact maps to evaluate.
    pub items: Vec<HashMap<String, serde_json::Value>>,
    /// Maximum inference cycles per item.
    pub max_cycle: Option<usize>,
}

/// Response containing batch evaluation results.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct BatchExecuteResponse {
    /// Evaluated ruleset name.
    pub ruleset: String,
    /// Total items scored.
    pub total_items: usize,
    /// Total execution duration in seconds.
    pub duration_seconds: f64,
    /// List of evaluated resulting fact maps.
    pub results: Vec<HashMap<String, serde_json::Value>>,
}

/// Request to create a new stateful session.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CreateSessionRequest {
    /// Ruleset name to bind to this session.
    pub ruleset: String,
    /// Initial fact values to populate.
    pub initial_facts: Option<HashMap<String, serde_json::Value>>,
}

/// Metadata summary of an active session.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SessionInfoResponse {
    /// Unique session identifier.
    pub session_id: String,
    /// Name of the bound ruleset.
    pub ruleset: String,
    /// Current execution status.
    pub status: String,
    /// Number of facts in working memory.
    pub fact_count: usize,
    /// Session creation timestamp in milliseconds.
    pub created_at_ms: i64,
    /// Timestamp of last activity in milliseconds.
    pub last_activity_at_ms: i64,
}

/// Current facts stored in a session.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SessionFactsResponse {
    /// Session identifier.
    pub session_id: String,
    /// Active facts in working memory.
    pub facts: HashMap<String, serde_json::Value>,
    /// Fact keys currently retracted.
    pub retracted_keys: Vec<String>,
}

/// Request to assert or update facts in an active session.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct AddFactsRequest {
    /// Map of facts to insert or update.
    pub facts: HashMap<String, serde_json::Value>,
}

/// Request to retract specific fact keys from a session.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RetractFactsRequest {
    /// Fact key names to retract.
    pub keys: Vec<String>,
}

/// Generic operational success response.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ActionStatusResponse {
    /// Whether the operation succeeded.
    pub success: bool,
    /// Human-readable outcome description.
    pub message: String,
}

/// Standardized JSON error response.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ErrorResponse {
    /// Error message.
    pub error: String,
    /// Optional underlying cause or diagnostic detail.
    pub reason: Option<String>,
}

/// Response cataloging all supported functions and methods.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FunctionsListResponse {
    /// Total count of registered functions and methods.
    pub total_functions: usize,
    /// Built-in math, string, and utility functions.
    pub built_in_functions: Vec<String>,
    /// Methods available on string receivers.
    pub string_methods: Vec<String>,
    /// Methods available on array receivers.
    pub array_methods: Vec<String>,
    /// Methods available on map/object receivers.
    pub map_methods: Vec<String>,
}
