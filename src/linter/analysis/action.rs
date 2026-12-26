// Copyright (c) 2026 the Sarita project authors

//! Action clause analysis: conflicts, duplicates, mismatched retractions, local variables, and cycles.

use super::condition::has_retract_or_complete;
use super::meta::extract_cond_vars;
use crate::ast::action::ActionNode;
use crate::ast::expr::ExpressionNode;
use crate::ast::path::{PathStep, format_path};
use crate::ast::rule::RuleEntry;
use crate::engine::working_memory::WorkingMemory;
use crate::linter::issue::{LintCategory, LintIssue, LintSeverity};
use std::collections::{HashMap, HashSet};

/// Checks if rule action block is empty.
pub(crate) fn check_empty_action(rule: &RuleEntry, issues: &mut Vec<LintIssue>) {
    if rule.then_scope.is_empty() {
        issues.push(
            LintIssue::new(
                LintSeverity::Warning,
                LintCategory::EmptyAction,
                Some(rule.name.clone()),
                None,
                None,
                format!("Rule '{}' has an empty action block", rule.name),
            )
            .with_suggestion("Add action statements to the 'then' block or remove the rule."),
        );
    }
}

/// Checks for conflicting assignments to the same property path within the same rule.
pub(crate) fn check_internal_action_conflict(rule: &RuleEntry, issues: &mut Vec<LintIssue>) {
    let mut assignments: HashMap<String, &ExpressionNode> = HashMap::new();
    for action in &rule.then_scope {
        if let ActionNode::Assign { target, value } = action {
            let path_str = format_path(target);
            if let Some(prev) = assignments.get(&path_str) {
                if *prev != value {
                    issues.push(LintIssue::new(
                        LintSeverity::Error,
                        LintCategory::InternalActionConflict,
                        Some(rule.name.clone()),
                        None,
                        None,
                        format!(
                            "Rule '{}' assigns conflicting values to '{path_str}'",
                            rule.name
                        ),
                    ));
                    return;
                }
            }
            assignments.insert(path_str, value);
        }
    }
}

/// Checks for redundant duplicate action statements within the same rule.
pub(crate) fn check_duplicate_actions(rule: &RuleEntry, issues: &mut Vec<LintIssue>) {
    let mut seen = HashSet::new();
    for action in &rule.then_scope {
        if matches!(action, ActionNode::Complete) {
            continue;
        }
        let desc = format!("{action:?}");
        if seen.contains(&desc) {
            issues.push(LintIssue::new(
                LintSeverity::Warning,
                LintCategory::DuplicateAction,
                Some(rule.name.clone()),
                None,
                None,
                format!("Rule '{}' contains duplicate action", rule.name),
            ));
            return;
        }
        seen.insert(desc);
    }
}

/// Checks if `Retract()` targets a rule name other than the current rule's name.
pub(crate) fn check_mismatched_retract(rule: &RuleEntry, issues: &mut Vec<LintIssue>) {
    for action in &rule.then_scope {
        if let ActionNode::Retract(rule_name) = action {
            if rule_name != &rule.name {
                issues.push(LintIssue::new(
                    LintSeverity::Warning,
                    LintCategory::MismatchedRetract,
                    Some(rule.name.clone()),
                    None,
                    None,
                    format!(
                        "Rule '{}' retracts mismatched rule '{rule_name}'",
                        rule.name
                    ),
                ));
            }
        }
    }
}

/// Checks for cyclic self-modification infinite loop hazard without state guards or `Retract()`.
pub(crate) fn check_cyclic_self_modification(rule: &RuleEntry, issues: &mut Vec<LintIssue>) {
    if has_retract_or_complete(rule) {
        return;
    }
    let mut cond_vars = HashSet::new();
    extract_cond_vars(&rule.when_scope, &mut cond_vars);

    for var in &cond_vars {
        let lower = var.to_lowercase();
        if lower.contains("status")
            || lower.contains("state")
            || lower.contains("done")
            || lower.contains("processed")
            || lower.contains("flag")
            || lower.contains("guard")
        {
            return; // Guard present
        }
    }

    for action in &rule.then_scope {
        if let ActionNode::Assign { target, .. }
        | ActionNode::AddAssign { target, .. }
        | ActionNode::SubAssign { target, .. } = action
        {
            let assigned_var = format_path(target);
            if cond_vars.contains(&assigned_var) {
                issues.push(LintIssue::new(
                    LintSeverity::Warning,
                    LintCategory::CyclicSelfModification,
                    Some(rule.name.clone()),
                    None,
                    None,
                    format!(
                        "Rule '{}' mutates '{assigned_var}' which is evaluated in condition without a guard or Retract",
                        rule.name
                    ),
                ));
                return;
            }
        }
    }
}

#[derive(Default)]
struct LocalLifetimeState {
    explicit_locals: Vec<String>,
    explicit_local_set: HashSet<String>,
    assigned_vars: HashSet<String>,
    read_locals: HashSet<String>,
}

/// Checks for `UninitializedVariable` and `DeadLocalVariable` in rule actions.
pub(crate) fn check_local_variable_lifetimes(rule: &RuleEntry, issues: &mut Vec<LintIssue>) {
    let mut state = LocalLifetimeState::default();

    for cond_path in WorkingMemory::extract_variable_paths(&rule.when_scope) {
        let root = root_identifier(&cond_path);
        if root.starts_with('$') {
            state.assigned_vars.insert(root.to_string());
        }
    }

    scan_actions_for_locals(&rule.name, &rule.then_scope, &mut state, issues);

    for local in state.explicit_locals {
        if !state.read_locals.contains(&local) {
            issues.push(
                LintIssue::new(
                    LintSeverity::Warning,
                    LintCategory::DeadLocalVariable,
                    Some(rule.name.clone()),
                    None,
                    None,
                    format!(
                        "Rule '{}' declares local variable '{local}' that is never read",
                        rule.name
                    ),
                )
                .with_suggestion("Use the local variable in a subsequent expression or remove it."),
            );
        }
    }
}

fn scan_actions_for_locals(
    rule_name: &str,
    actions: &[ActionNode],
    state: &mut LocalLifetimeState,
    issues: &mut Vec<LintIssue>,
) {
    for action in actions {
        let mut referenced = HashSet::new();
        collect_action_reads(action, &mut referenced);

        for var_path in referenced {
            let root = root_identifier(&var_path);
            if root.starts_with('$') || state.explicit_local_set.contains(root) {
                if state.assigned_vars.contains(root) {
                    state.read_locals.insert(root.to_string());
                } else {
                    issues.push(
                        LintIssue::new(
                            LintSeverity::Error,
                            LintCategory::UninitializedVariable,
                            Some(rule_name.to_string()),
                            None,
                            None,
                            format!("Rule '{rule_name}' reads local variable '{root}' before it is initialized"),
                        )
                        .with_suggestion("Assign a value to the local variable before reading it."),
                    );
                }
            }
        }

        match action {
            ActionNode::LocalAssign { target, .. } => {
                if let Some(PathStep::Member(root)) = target.first() {
                    if state.explicit_local_set.insert(root.clone()) {
                        state.explicit_locals.push(root.clone());
                    }
                    state.assigned_vars.insert(root.clone());
                }
            }
            ActionNode::Assign { target, .. } if target.len() == 1 => {
                if let Some(PathStep::Member(root)) = target.first() {
                    state.assigned_vars.insert(root.clone());
                }
            }
            ActionNode::ForEach { item_var, body, .. } => {
                let saved = state.assigned_vars.clone();
                state.assigned_vars.insert(item_var.clone());
                scan_actions_for_locals(rule_name, body, state, issues);
                state.assigned_vars = saved;
            }
            _ => {}
        }
    }
}

fn collect_action_reads(action: &ActionNode, set: &mut HashSet<String>) {
    match action {
        ActionNode::Assign { target, value } | ActionNode::LocalAssign { target, value } => {
            set.extend(WorkingMemory::extract_variable_paths(value));
            collect_step_reads(target, target.len() > 1, set);
        }
        ActionNode::AddAssign { target, value } | ActionNode::SubAssign { target, value } => {
            set.extend(WorkingMemory::extract_variable_paths(value));
            collect_step_reads(target, true, set);
        }
        ActionNode::Delete(steps) => {
            collect_step_reads(steps, true, set);
        }
        ActionNode::FunctionCall { arguments, .. } => {
            for arg in arguments {
                set.extend(WorkingMemory::extract_variable_paths(arg));
            }
        }
        ActionNode::MethodCall(steps) => {
            collect_step_reads(steps, steps.len() > 1, set);
        }
        ActionNode::ForEach { collection, .. } => {
            set.extend(WorkingMemory::extract_variable_paths(collection));
        }
        ActionNode::Complete | ActionNode::Retract(_) => {}
    }
}

fn collect_step_reads(steps: &[PathStep], include_root: bool, set: &mut HashSet<String>) {
    if include_root {
        if let Some(PathStep::Member(root)) = steps.first() {
            set.insert(root.clone());
        }
    }
    for step in steps {
        match step {
            PathStep::Index(idx) => {
                set.extend(WorkingMemory::extract_variable_paths(idx));
            }
            PathStep::Call { arguments, .. } => {
                for arg in arguments {
                    set.extend(WorkingMemory::extract_variable_paths(arg));
                }
            }
            PathStep::Member(_) => {}
        }
    }
}

fn root_identifier(path: &str) -> &str {
    path.split(['.', '[']).next().unwrap_or(path)
}
