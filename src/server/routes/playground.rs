// Copyright (c) 2026 the Sarita project authors

//! Interactive GRL playground execution endpoint for browser-based testing.

use std::collections::HashMap;
use std::time::Instant;

use axum::Json;
use axum::extract::State;

use crate::engine::{KnowledgeBase, RuleEngine};
use crate::model::DataContext;
use crate::parser::parse_rules;
use crate::server::app::AppState;
use crate::server::state::{apply_json_facts_to_context, extract_facts_from_context};

/// Request payload for headless GRL playground execution.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PlaygroundExecuteRequest {
    /// Raw GRL script text.
    pub script: String,
    /// Optional fact attributes to populate in working memory.
    #[serde(default)]
    pub facts: Option<HashMap<String, serde_json::Value>>,
}

/// Response payload from playground execution.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct PlaygroundExecuteResponse {
    /// Whether execution succeeded without syntax or runtime error.
    pub success: bool,
    /// Inference execution duration in milliseconds.
    pub duration_ms: f64,
    /// List of rule names that fired during execution.
    pub fired_rules: Vec<String>,
    /// Resulting snapshot of facts in working memory.
    pub facts: HashMap<String, serde_json::Value>,
    /// Error message if compilation or evaluation failed.
    pub error: Option<String>,
}

/// `POST /api/v1/playground/execute`
///
/// Parses and executes ad-hoc GRL rules against dynamic facts.
pub async fn playground_execute(
    State(state): State<AppState>,
    Json(req): Json<PlaygroundExecuteRequest>,
) -> Json<PlaygroundExecuteResponse> {
    let start = Instant::now();

    let rules = match parse_rules(&req.script) {
        Ok(r) => r,
        Err(e) => {
            return Json(PlaygroundExecuteResponse {
                success: false,
                duration_ms: start.elapsed().as_secs_f64() * 1000.0,
                fired_rules: Vec::new(),
                facts: HashMap::new(),
                error: Some(format!("Syntax Error: {e}")),
            });
        }
    };

    let mut kb = KnowledgeBase::new();
    for rule in rules {
        kb.add_rule(rule);
    }

    let mut context = DataContext::new();
    if let Some(facts) = &req.facts {
        apply_json_facts_to_context(facts, &mut context);
    }

    let engine = RuleEngine::new();
    match engine.execute(&kb, &mut context) {
        Ok(report) => {
            let duration_ms = start.elapsed().as_secs_f64() * 1000.0;
            let facts = extract_facts_from_context(&context);

            // Publish execution event to live SSE stream
            let event_json = serde_json::json!({
                "type": "playground_execution",
                "fired_rules": report.fired_rules,
                "cycles": report.total_cycles,
                "duration_ms": duration_ms
            });
            state.hub.publish(&event_json.to_string());

            Json(PlaygroundExecuteResponse {
                success: true,
                duration_ms,
                fired_rules: report.fired_rules,
                facts,
                error: None,
            })
        }
        Err(e) => {
            let duration_ms = start.elapsed().as_secs_f64() * 1000.0;
            Json(PlaygroundExecuteResponse {
                success: false,
                duration_ms,
                fired_rules: Vec::new(),
                facts: extract_facts_from_context(&context),
                error: Some(format!("Runtime Error: {e}")),
            })
        }
    }
}
