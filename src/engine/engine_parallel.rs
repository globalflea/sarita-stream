// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Intra-cycle parallel candidate evaluation across concurrent worker tasks.

use std::sync::Arc;

use crate::ast::rule::RuleEntry;
use crate::engine::expr_eval::evaluate_expr;
use crate::engine::working_memory::WorkingMemory;
use crate::error::Result;
use crate::model::data_context::DataContext;
use crate::telemetry::TelemetryDispatcher;

/// Evaluates candidate rule conditions concurrently across tasks while preserving
/// deterministic rule input ordering.
///
/// Preserves
/// working memory condition caching and thread-safe telemetry dispatching.
///
/// # Errors
/// Returns [`crate::error::StreamError::EvaluationError`] if expression evaluation fails.
pub async fn evaluate_candidates_parallel(
    rules: &[RuleEntry],
    working_memory: &mut WorkingMemory,
    context: &DataContext,
    dispatcher: &Arc<TelemetryDispatcher>,
) -> Result<Vec<RuleEntry>> {
    let mut indexed_candidates: Vec<(usize, RuleEntry)> = Vec::new();
    let mut uncomputed_rules: Vec<(usize, RuleEntry)> = Vec::new();

    // 1. Consult working memory condition cache first
    for (idx, rule) in rules.iter().enumerate() {
        if let Some(&cached) = working_memory.cached_condition(&rule.name) {
            dispatcher.dispatch_before_evaluate(rule, context);
            dispatcher.dispatch_after_evaluate(rule, cached, context);
            if cached {
                indexed_candidates.push((idx, rule.clone()));
            }
        } else {
            uncomputed_rules.push((idx, rule.clone()));
        }
    }

    if uncomputed_rules.is_empty() {
        return Ok(indexed_candidates.into_iter().map(|(_, r)| r).collect());
    }

    // 2. Evaluate remaining rules concurrently across Tokio worker tasks
    let mut join_set = tokio::task::JoinSet::new();

    for (idx, rule) in uncomputed_rules {
        let mut local_context = context.clone();
        let disp = Arc::clone(dispatcher);

        join_set.spawn(async move {
            disp.dispatch_before_evaluate(&rule, &local_context);
            let eval_result = evaluate_expr(&rule.when_scope, &mut local_context);
            match eval_result {
                Ok(val) => {
                    let matched = val.is_truthy();
                    disp.dispatch_after_evaluate(&rule, matched, &local_context);
                    Ok((idx, rule, matched))
                }
                Err(e) => Err(e),
            }
        });
    }

    // 3. Collect parallel results, sort deterministically by original index, and populate cache
    let mut computed_results: Vec<(usize, RuleEntry, bool)> = Vec::new();
    while let Some(res) = join_set.join_next().await {
        match res {
            Ok(Ok(tuple)) => computed_results.push(tuple),
            Ok(Err(eval_err)) => return Err(eval_err),
            Err(join_err) => {
                return Err(crate::error::StreamError::EvaluationError(format!(
                    "Parallel evaluation task panicked or cancelled: {join_err}"
                )));
            }
        }
    }

    computed_results.sort_by_key(|(idx, _, _)| *idx);
    for (idx, rule, matched) in computed_results {
        working_memory.set_cached_condition(rule.name.clone(), matched);
        if matched {
            indexed_candidates.push((idx, rule));
        }
    }

    indexed_candidates.sort_by_key(|(idx, _)| *idx);
    Ok(indexed_candidates.into_iter().map(|(_, r)| r).collect())
}
