// Copyright (c) 2026 the Sarita project authors

//! gRPC wire message types for stateful session lifecycle and persistent facts.

use crate::grpc::types::execution::RuleTraceProto;
use crate::grpc::types::fact::FactValueProto;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Request to create a new persistent working memory session.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CreateSessionRequest {
    /// Ruleset name to bind to the session.
    pub ruleset: String,
    /// Initial fact values to seed into the session.
    #[serde(default)]
    pub initial_facts: HashMap<String, FactValueProto>,
}

/// Request to look up an existing session by identifier.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetSessionRequest {
    /// Target session identifier.
    pub session_id: String,
}

/// Metadata summary of an active or completed session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionInfoProto {
    /// Session identifier.
    pub session_id: String,
    /// Name of the bound ruleset.
    pub ruleset: String,
    /// Current status (e.g. "idle", "executing", "completed", "cancelled").
    pub status: String,
    /// Total count of active facts in the session.
    pub fact_count: i32,
}

/// Request to fetch the facts within a session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetFactsRequest {
    /// Target session identifier.
    pub session_id: String,
}

/// Alias for [`GetFactsRequest`].
pub type GetSessionFactsRequest = GetFactsRequest;

/// Request to insert or update facts within an active session.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct AddFactsRequest {
    /// Target session identifier.
    pub session_id: String,
    /// Map of facts to upsert.
    #[serde(default)]
    pub facts: HashMap<String, FactValueProto>,
}

/// Alias for [`AddFactsRequest`].
pub type SetSessionFactsRequest = AddFactsRequest;

/// Request to retract specific fact keys from an active session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetractFactsRequest {
    /// Target session identifier.
    pub session_id: String,
    /// Fact keys to retract.
    #[serde(default)]
    pub keys: Vec<String>,
}

/// Current state of facts and retractions in a session.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SessionFactsProto {
    /// Session identifier.
    pub session_id: String,
    /// Active, non-retracted facts map.
    pub facts: HashMap<String, FactValueProto>,
    /// Keys currently retracted.
    pub retracted_keys: Vec<String>,
}

/// Request to execute inference cycles against an active session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecuteSessionRequest {
    /// Target session identifier.
    pub session_id: String,
    /// Optional sequence of agenda group stages.
    #[serde(default)]
    pub agenda_sequence: Vec<String>,
    /// Maximum cycle limit.
    #[serde(default)]
    pub max_cycle: u64,
    /// When true, collects execution trace records.
    #[serde(default)]
    pub tracing: bool,
}

/// Response containing session execution results and metrics.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ExecuteSessionResponse {
    /// Target session identifier.
    pub session_id: String,
    /// Resulting status of the session.
    pub status: String,
    /// Resulting state of facts in the session.
    pub facts: HashMap<String, FactValueProto>,
    /// Total inference cycles completed.
    pub total_cycles: u64,
    /// Elapsed duration in seconds.
    pub duration_seconds: f64,
    /// Traces collected if tracing was requested.
    pub traces: Vec<RuleTraceProto>,
}

/// Request to cancel a running session execution.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CancelSessionRequest {
    /// Target session identifier.
    pub session_id: String,
}

/// Request to delete an existing session and wipe its working memory.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteSessionRequest {
    /// Target session identifier.
    pub session_id: String,
}

/// Alias for [`DeleteSessionRequest`].
pub type DestroySessionRequest = DeleteSessionRequest;
