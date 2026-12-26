// Copyright (c) 2026 the Sarita project authors

//! Stateless and batch rule inference execution route handlers.

#![allow(clippy::cast_possible_truncation)]

use std::time::Instant;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;

use crate::engine::RuleEngine;
use crate::model::DataContext;
use crate::server::app::AppState;
use crate::server::dto::{
    BatchExecuteRequest, BatchExecuteResponse, ErrorResponse, ExecuteRulesetRequest,
    ExecuteRulesetResponse,
};
use crate::server::state::{apply_json_facts_to_context, extract_facts_from_context};

/// `POST /api/v1/rulesets/:name/execute`
///
/// Evaluates rules statelessly against an ephemeral fact context.
///
/// # Errors
/// Returns an HTTP error status code and error payload if the ruleset is not found or execution fails.
pub async fn execute_ruleset(
    State(state): State<AppState>,
    Path(name): Path<String>,
    Json(req): Json<ExecuteRulesetRequest>,
) -> Result<Json<ExecuteRulesetResponse>, (StatusCode, Json<ErrorResponse>)> {
    let kb = state.repository.get(&name).ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("Ruleset '{name}' was not found"),
                reason: None,
            }),
        )
    })?;

    let mut context = DataContext::new();
    apply_json_facts_to_context(&req.facts, &mut context);

    let engine = RuleEngine::new().with_max_cycles(req.max_cycle.unwrap_or(5000));
    let start = Instant::now();

    match engine.execute(&kb, &mut context) {
        Ok(report) => {
            let duration_seconds = start.elapsed().as_secs_f64();
            state.metrics.record_execution(
                &name,
                "stateless",
                "success",
                report.total_cycles,
                duration_seconds,
            );

            Ok(Json(ExecuteRulesetResponse {
                ruleset: name,
                facts: extract_facts_from_context(&context),
                total_cycles: report.total_cycles as usize,
                duration_seconds,
            }))
        }
        Err(e) => {
            let duration_seconds = start.elapsed().as_secs_f64();
            state
                .metrics
                .record_execution(&name, "stateless", "failed", 0, duration_seconds);
            Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(ErrorResponse {
                    error: "Rule evaluation failed".to_string(),
                    reason: Some(e.to_string()),
                }),
            ))
        }
    }
}

/// `POST /api/v1/rulesets/:name/batch`
///
/// Concurrently scores a collection of independent fact sets.
///
/// # Errors
/// Returns an HTTP error status code and error payload if the ruleset is not found or execution fails.
pub async fn batch_execute(
    State(state): State<AppState>,
    Path(name): Path<String>,
    Json(req): Json<BatchExecuteRequest>,
) -> Result<Json<BatchExecuteResponse>, (StatusCode, Json<ErrorResponse>)> {
    let kb = state.repository.get(&name).ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("Ruleset '{name}' was not found"),
                reason: None,
            }),
        )
    })?;

    let start = Instant::now();
    let max_cycle = req.max_cycle.unwrap_or(5000);
    let mut results = Vec::with_capacity(req.items.len());
    let mut total_cycles = 0;

    for item in req.items {
        let mut context = DataContext::new();
        apply_json_facts_to_context(&item, &mut context);

        let engine = RuleEngine::new().with_max_cycles(max_cycle);
        match engine.execute(&kb, &mut context) {
            Ok(report) => {
                total_cycles += report.total_cycles;
                results.push(extract_facts_from_context(&context));
            }
            Err(e) => {
                let duration_seconds = start.elapsed().as_secs_f64();
                state
                    .metrics
                    .record_execution(&name, "batch", "failed", 0, duration_seconds);
                return Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(ErrorResponse {
                        error: "Batch evaluation failed on an item".to_string(),
                        reason: Some(e.to_string()),
                    }),
                ));
            }
        }
    }

    let duration_seconds = start.elapsed().as_secs_f64();
    state
        .metrics
        .record_execution(&name, "batch", "success", total_cycles, duration_seconds);

    Ok(Json(BatchExecuteResponse {
        ruleset: name,
        total_items: results.len(),
        duration_seconds,
        results,
    }))
}
