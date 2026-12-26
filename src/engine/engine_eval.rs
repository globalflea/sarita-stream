// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Forward-chaining inference execution loop coordinating working memory and telemetry.

#![allow(
    clippy::too_many_lines,
    clippy::cast_possible_truncation,
    clippy::missing_errors_doc
)]

use crate::ast::rule::RuleEntry;
use crate::collections::PathTrie;
use crate::engine::action_exec::execute_action;
use crate::engine::conflict::ConflictResolver;
use crate::engine::working_memory::WorkingMemory;
use crate::error::{Result, StreamError};
use crate::model::data_context::{DataContext, FactListenerHandle};
use crate::telemetry::{ExecutionReport, FactChangeEvent, RuleExecutionTrace, TelemetryDispatcher};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// Executes the forward-chaining inference loop with full telemetry lifecycle dispatching.
pub fn run_inference_loop<R: ConflictResolver>(
    rules: &[RuleEntry],
    working_memory: &mut WorkingMemory,
    context: &mut DataContext,
    conflict_resolver: &R,
    max_cycles: usize,
    dispatcher: &Arc<TelemetryDispatcher>,
) -> Result<ExecutionReport> {
    let start_time = Instant::now();
    dispatcher.dispatch_before_engine(rules, context);

    let disp_clone = Arc::clone(dispatcher);
    context.set_change_listener(Some(FactListenerHandle(Arc::new(
        move |event| match event {
            FactChangeEvent::Added { key, value } => disp_clone.dispatch_fact_added(key, value),
            FactChangeEvent::Modified {
                key,
                old_value,
                new_value,
            } => disp_clone.dispatch_fact_modified(key, old_value, new_value),
            FactChangeEvent::Removed { key, value } => {
                disp_clone.dispatch_fact_removed(key, value);
            }
        },
    ))));

    let rule_deps: HashMap<String, Vec<Vec<String>>> = rules
        .iter()
        .map(|r| {
            let paths = WorkingMemory::extract_variable_paths(&r.when_scope);
            let tokenized = paths
                .into_iter()
                .map(|p| PathTrie::tokenize_path(&p))
                .collect();
            (r.name.clone(), tokenized)
        })
        .collect();

    let mut executed_rules: HashSet<String> = HashSet::new();
    let mut ever_fired: HashSet<String> = HashSet::new();
    let mut fired_rules: Vec<String> = Vec::new();
    let mut cycle: u64 = 0;

    while !context.is_complete() {
        let eligible_rules: Vec<&RuleEntry> = rules
            .iter()
            .filter(|r| {
                if context.is_rule_retracted(&r.name) || executed_rules.contains(&r.name) {
                    return false;
                }
                if rule_deps.get(&r.name).is_some_and(Vec::is_empty) && ever_fired.contains(&r.name)
                {
                    return false;
                }
                true
            })
            .collect();

        let mut candidates: Vec<&RuleEntry> = Vec::new();
        for rule in eligible_rules {
            dispatcher.dispatch_before_evaluate(rule, context);
            match working_memory.evaluate(rule, context) {
                Ok(matched) => {
                    dispatcher.dispatch_after_evaluate(rule, matched, context);
                    if matched {
                        candidates.push(rule);
                    }
                }
                Err(err) => {
                    context.set_change_listener(None);
                    dispatcher.dispatch_engine_error(&err, context);
                    return Err(err);
                }
            }
        }

        let Some(winning_rule) = conflict_resolver.resolve_conflict(&candidates) else {
            break;
        };

        cycle += 1;
        if cycle > max_cycles as u64 {
            context.set_change_listener(None);
            let err = StreamError::MaxCycleExceeded(max_cycles);
            dispatcher.dispatch_engine_error(&err, context);
            return Err(err);
        }

        dispatcher.dispatch_before_fired(winning_rule, cycle, context);

        if dispatcher.is_tracing() {
            record_cycle_trace(dispatcher, winning_rule, &candidates, cycle);
        }

        executed_rules.insert(winning_rule.name.clone());
        ever_fired.insert(winning_rule.name.clone());
        fired_rules.push(winning_rule.name.clone());
        context.reset_change_count();

        let pre_snapshot = context.all_facts();
        let mut modified_all = Vec::new();

        let action_result = context.with_local_scope(|scoped_ctx| -> Result<()> {
            for action in &winning_rule.then_scope {
                let modified_paths = execute_action(action, scoped_ctx)?;
                for path in modified_paths {
                    let _ = working_memory.invalidate(&path);
                    modified_all.push(path);
                }
                if scoped_ctx.is_complete() {
                    break;
                }
            }
            Ok(())
        });

        if let Err(err) = action_result {
            context.set_change_listener(None);
            dispatcher.dispatch_engine_error(&err, context);
            return Err(err);
        }

        unrefract_dependent_rules(
            &mut executed_rules,
            &rule_deps,
            &modified_all,
            &pre_snapshot,
            context,
        );

        dispatcher.dispatch_after_fired(winning_rule, cycle, context);
    }

    context.set_change_listener(None);
    let duration_seconds = start_time.elapsed().as_secs_f64();
    dispatcher.dispatch_after_engine(rules, context, cycle);

    let traces = dispatcher.take_traces();
    Ok(ExecutionReport::new(
        cycle,
        duration_seconds,
        traces,
        fired_rules,
    ))
}

fn unrefract_dependent_rules(
    executed_rules: &mut HashSet<String>,
    rule_deps: &HashMap<String, Vec<Vec<String>>>,
    modified_paths: &[String],
    pre_snapshot: &HashMap<String, crate::model::fact_value::FactValue>,
    context: &DataContext,
) {
    if modified_paths.is_empty() {
        return;
    }

    let modified_tokens_list: Vec<Vec<String>> = modified_paths
        .iter()
        .map(|p| PathTrie::tokenize_path(p))
        .filter(|t| !t.is_empty())
        .collect();

    executed_rules.retain(|rule_name| {
        let Some(cond_paths) = rule_deps.get(rule_name) else {
            return true;
        };
        if cond_paths.is_empty() {
            return true;
        }
        let should_unrefract = modified_tokens_list.iter().any(|mod_tokens| {
            let root = &mod_tokens[0];
            let before_root = pre_snapshot.get(root);
            let after_root = context.get(root);

            // For nested property writes (R.field), if the root fact did not change at all, do not un-refract.
            if mod_tokens.len() > 1 && before_root == after_root {
                return false;
            }

            let root_null_changed = before_root
                .is_none_or(crate::model::fact_value::FactValue::is_null)
                != after_root.is_none_or(crate::model::fact_value::FactValue::is_null);

            cond_paths
                .iter()
                .any(|cond_tokens| path_segments_match(cond_tokens, mod_tokens, root_null_changed))
        });
        !should_unrefract
    });
}

fn path_segments_match(
    condition_tokens: &[String],
    modified_tokens: &[String],
    root_null_changed: bool,
) -> bool {
    if condition_tokens.len() >= modified_tokens.len() {
        return condition_tokens[..modified_tokens.len()] == modified_tokens[..];
    }
    // Condition only tests a shorter prefix (e.g. `Order != nil` while `Order.status` was modified).
    // Only un-refract if the prefix matches AND the root transitioned between nil and non-nil.
    root_null_changed && modified_tokens[..condition_tokens.len()] == condition_tokens[..]
}

fn record_cycle_trace(
    dispatcher: &Arc<TelemetryDispatcher>,
    winning_rule: &RuleEntry,
    candidates: &[&RuleEntry],
    cycle: u64,
) {
    let competing: Vec<String> = candidates
        .iter()
        .filter(|r| r.name != winning_rule.name)
        .map(|r| r.name.clone())
        .collect();
    let actions_str: Vec<String> = winning_rule
        .then_scope
        .iter()
        .map(|a| format!("{a:?}"))
        .collect();
    let timestamp_millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;

    dispatcher.record_trace(RuleExecutionTrace {
        cycle,
        rule_name: winning_rule.name.clone(),
        rule_description: winning_rule.description.clone(),
        agenda_group: winning_rule.agenda_group.clone(),
        salience: winning_rule.salience,
        condition: format!("{:?}", winning_rule.when_scope),
        actions_fired: actions_str,
        competing_candidates: competing,
        timestamp_millis,
    });
}
