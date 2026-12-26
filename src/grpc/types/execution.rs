// Copyright (c) 2026 the Sarita project authors

//! gRPC wire message types for stateless and batch rule evaluation.

use crate::grpc::types::fact::FactValueProto;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Rule execution trace record in gRPC wire format.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleTraceProto {
    /// 1-indexed execution cycle index.
    pub cycle: u64,
    /// Name of the fired rule.
    pub rule_name: String,
    /// Human-readable rule description.
    pub rule_description: String,
}

/// Request message for stateless rule execution.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ExecuteRequest {
    /// Name of the target registered ruleset.
    pub ruleset: String,
    /// Initial fact payload dictionary.
    pub facts: HashMap<String, FactValueProto>,
    /// Optional sequence of agenda group stages.
    pub agenda_sequence: Vec<String>,
    /// Maximum cycle limit (defaults to 5000 if 0).
    pub max_cycle: u64,
    /// When true, collects execution trace records.
    pub tracing: bool,
}

/// Response message containing evaluated facts and execution metrics.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ExecuteResponse {
    /// Name of the executed ruleset.
    pub ruleset: String,
    /// Resulting state of facts in working memory.
    pub facts: HashMap<String, FactValueProto>,
    /// Total inference cycles completed.
    pub total_cycles: u64,
    /// Elapsed wall-clock execution duration in seconds.
    pub duration_seconds: f64,
    /// Traces collected if tracing was requested.
    pub traces: Vec<RuleTraceProto>,
}

/// Request message for evaluating a ruleset concurrently over multiple fact maps.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BatchExecuteRequest {
    /// Name of the target registered ruleset.
    pub ruleset: String,
    /// Array of independent fact dictionaries.
    pub items: Vec<HashMap<String, FactValueProto>>,
    /// Optional sequence of agenda group stages.
    pub agenda_sequence: Vec<String>,
    /// Maximum cycle limit per item.
    pub max_cycle: u64,
}

/// Response containing batch evaluation results.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct BatchExecuteResponse {
    /// Name of the executed ruleset.
    pub ruleset: String,
    /// Number of items processed.
    pub total_items: i32,
    /// Elapsed duration across all items in seconds.
    pub duration_seconds: f64,
    /// Array of evaluated resulting fact dictionaries.
    pub results: Vec<HashMap<String, FactValueProto>>,
}
