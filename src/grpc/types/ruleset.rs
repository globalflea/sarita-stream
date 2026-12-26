// Copyright (c) 2026 the Sarita project authors

//! gRPC wire message types for service health and ruleset repository management.

use serde::{Deserialize, Serialize};

/// Request message for health diagnostics.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthRequest {}

/// Response message reporting service status and active repository metrics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthResponse {
    /// Operational status string (e.g. "ok").
    pub status: String,
    /// Subsystem version string.
    pub version: String,
    /// Count of currently active registered rulesets.
    pub active_rulesets: i32,
    /// Count of currently active stateful sessions.
    pub active_sessions: i32,
}

/// Request to register a new GRL ruleset.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisterRulesetRequest {
    /// Unique identifier name of the ruleset.
    pub name: String,
    /// Raw GRL source code.
    pub source: String,
    /// Semantic version of the ruleset.
    pub version: String,
}

/// Summary metadata describing a compiled ruleset.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RulesetSummary {
    /// Unique name of the ruleset.
    pub name: String,
    /// Version string.
    pub version: String,
    /// Total number of rules parsed and indexed.
    pub rule_count: i32,
    /// List of rule names in declaration order.
    pub rule_names: Vec<String>,
}

/// Request to list all registered rulesets.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListRulesetsRequest {}

/// Response containing all registered ruleset summaries.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListRulesetsResponse {
    /// Registered ruleset summaries.
    pub rulesets: Vec<RulesetSummary>,
}

/// Request to delete a ruleset by name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeleteRulesetRequest {
    /// Name of the ruleset to remove.
    pub name: String,
}

/// Generic operational status response.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionResponse {
    /// True if the operation succeeded.
    pub success: bool,
    /// Informational or diagnostic message.
    pub message: String,
}
