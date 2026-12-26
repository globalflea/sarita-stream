// Copyright (c) 2026 the Sarita project authors

//! Metadata and tier analysis: salience, architectural tiers, and function calls.

use crate::ast::action::ActionNode;
use crate::ast::expr::ExpressionNode;
use crate::ast::path::{PathStep, format_path};
use crate::ast::rule::RuleEntry;
use crate::linter::issue::{LintCategory, LintIssue, LintSeverity};
use std::collections::HashSet;

/// Checks for negative salience.
pub(crate) fn check_negative_salience(rule: &RuleEntry, issues: &mut Vec<LintIssue>) {
    if rule.salience < 0 {
        issues.push(LintIssue::new(
            LintSeverity::Info,
            LintCategory::NegativeSalience,
            Some(rule.name.clone()),
            None,
            None,
            format!(
                "Rule '{}' has negative salience ({})",
                rule.name, rule.salience
            ),
        ));
    }
}

/// Checks for cross-tier leakage where an executive rule queries primitive sensor telemetry.
pub(crate) fn check_cross_tier_leakage(rule: &RuleEntry, issues: &mut Vec<LintIssue>) {
    if rule.salience > 400 {
        return;
    }
    let mut cond_vars = HashSet::new();
    extract_cond_vars(&rule.when_scope, &mut cond_vars);

    let mut has_signals = false;
    let mut has_abstractions = false;

    for v in cond_vars {
        let lower = v.to_lowercase();
        if lower.starts_with("signals.") || lower == "signals" {
            has_signals = true;
        }
        if lower.starts_with("features.")
            || lower.starts_with("assessment.")
            || lower.starts_with("assessments.")
        {
            has_abstractions = true;
        }
    }

    if has_signals && !has_abstractions {
        issues.push(LintIssue::new(
            LintSeverity::Warning,
            LintCategory::CrossTierLeakage,
            Some(rule.name.clone()),
            None,
            None,
            format!(
                "Executive rule '{}' directly evaluates primitive 'signals.*' telemetry",
                rule.name
            ),
        ));
    }
}

/// Checks for calls to unknown or unregistered functions (case-insensitively and against `is_builtin`).
pub(crate) fn check_unknown_functions<S: ::std::hash::BuildHasher>(
    rule: &RuleEntry,
    recognized: &HashSet<String, S>,
    issues: &mut Vec<LintIssue>,
) {
    let mut called = HashSet::new();
    extract_called_functions(&rule.when_scope, &mut called);
    for action in &rule.then_scope {
        extract_action_functions(action, &mut called);
    }

    for fn_name in called {
        if is_recognized_function(&fn_name, recognized) {
            continue;
        }
        issues.push(LintIssue::new(
            LintSeverity::Error,
            LintCategory::UnknownFunction,
            Some(rule.name.clone()),
            None,
            None,
            format!(
                "Rule '{}' invokes unrecognized function '{fn_name}'",
                rule.name
            ),
        ));
    }
}

fn is_recognized_function<S: ::std::hash::BuildHasher>(
    fn_name: &str,
    recognized: &HashSet<String, S>,
) -> bool {
    if crate::functions::is_builtin(fn_name) {
        return true;
    }
    if fn_name.starts_with("Set") && fn_name.len() > 3 {
        return true;
    }
    let lower_fn = fn_name.to_ascii_lowercase();
    let suffix = format!(".{lower_fn}");
    recognized.iter().any(|r| {
        let lower_r = r.to_ascii_lowercase();
        lower_r == lower_fn || lower_r.ends_with(&suffix)
    })
}

pub(crate) fn extract_cond_vars(expr: &ExpressionNode, set: &mut HashSet<String>) {
    match expr {
        ExpressionNode::Variable(steps) => {
            set.insert(format_path(steps));
            for step in steps {
                match step {
                    PathStep::Index(idx) => extract_cond_vars(idx, set),
                    PathStep::Call { arguments, .. } => {
                        for arg in arguments {
                            extract_cond_vars(arg, set);
                        }
                    }
                    PathStep::Member(_) => {}
                }
            }
        }
        ExpressionNode::Unary { operand, .. } => extract_cond_vars(operand, set),
        ExpressionNode::Binary { left, right, .. } => {
            extract_cond_vars(left, set);
            extract_cond_vars(right, set);
        }
        ExpressionNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => {
            extract_cond_vars(condition, set);
            extract_cond_vars(true_branch, set);
            extract_cond_vars(false_branch, set);
        }
        ExpressionNode::FunctionCall { arguments, .. } => {
            for arg in arguments {
                extract_cond_vars(arg, set);
            }
        }
        ExpressionNode::MethodCall {
            target, arguments, ..
        } => {
            extract_cond_vars(target, set);
            for arg in arguments {
                extract_cond_vars(arg, set);
            }
        }
        ExpressionNode::All {
            collection,
            predicate,
            ..
        }
        | ExpressionNode::Any {
            collection,
            predicate,
            ..
        } => {
            extract_cond_vars(collection, set);
            extract_cond_vars(predicate, set);
        }
        _ => {}
    }
}

pub(crate) fn extract_called_functions(expr: &ExpressionNode, set: &mut HashSet<String>) {
    match expr {
        ExpressionNode::Variable(steps) => {
            for step in steps {
                match step {
                    PathStep::Call { method, arguments } => {
                        set.insert(method.clone());
                        for arg in arguments {
                            extract_called_functions(arg, set);
                        }
                    }
                    PathStep::Index(idx) => extract_called_functions(idx, set),
                    PathStep::Member(_) => {}
                }
            }
        }
        ExpressionNode::FunctionCall {
            name, arguments, ..
        } => {
            set.insert(name.clone());
            for arg in arguments {
                extract_called_functions(arg, set);
            }
        }
        ExpressionNode::MethodCall {
            target,
            method,
            arguments,
        } => {
            extract_called_functions(target, set);
            set.insert(method.clone());
            for arg in arguments {
                extract_called_functions(arg, set);
            }
        }
        ExpressionNode::Binary { left, right, .. } => {
            extract_called_functions(left, set);
            extract_called_functions(right, set);
        }
        ExpressionNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => {
            extract_called_functions(condition, set);
            extract_called_functions(true_branch, set);
            extract_called_functions(false_branch, set);
        }
        ExpressionNode::Unary { operand, .. } => extract_called_functions(operand, set),
        ExpressionNode::All {
            collection,
            predicate,
            ..
        }
        | ExpressionNode::Any {
            collection,
            predicate,
            ..
        } => {
            extract_called_functions(collection, set);
            extract_called_functions(predicate, set);
        }
        ExpressionNode::ArrayLiteral(items) => {
            for item in items {
                extract_called_functions(item, set);
            }
        }
        ExpressionNode::ObjectLiteral(entries) => {
            for (_, val) in entries {
                extract_called_functions(val, set);
            }
        }
        ExpressionNode::Literal(_) => {}
    }
}

pub(crate) fn extract_action_functions(action: &ActionNode, set: &mut HashSet<String>) {
    match action {
        ActionNode::FunctionCall {
            name, arguments, ..
        } => {
            set.insert(name.clone());
            for arg in arguments {
                extract_called_functions(arg, set);
            }
        }
        ActionNode::MethodCall(path) => {
            for step in path {
                match step {
                    PathStep::Call { method, arguments } => {
                        set.insert(method.clone());
                        for arg in arguments {
                            extract_called_functions(arg, set);
                        }
                    }
                    PathStep::Index(idx) => extract_called_functions(idx, set),
                    PathStep::Member(_) => {}
                }
            }
        }
        ActionNode::Assign { value, .. }
        | ActionNode::AddAssign { value, .. }
        | ActionNode::SubAssign { value, .. }
        | ActionNode::LocalAssign { value, .. } => {
            extract_called_functions(value, set);
        }
        ActionNode::ForEach {
            collection, body, ..
        } => {
            extract_called_functions(collection, set);
            for act in body {
                extract_action_functions(act, set);
            }
        }
        _ => {}
    }
}
