// Copyright (c) 2026 the Sarita project authors

//! Single-rule static anomaly and semantic analysis submodules.

pub mod action;
pub mod condition;
pub mod meta;

use crate::ast::rule::RuleEntry;
use crate::linter::issue::LintIssue;
use std::collections::HashSet;

/// Analyzes a single [`RuleEntry`] for static anomalies and semantic defects.
#[must_use]
pub fn analyze_rule<S: ::std::hash::BuildHasher>(
    rule: &RuleEntry,
    recognized_functions: &HashSet<String, S>,
) -> Vec<LintIssue> {
    let mut issues = Vec::new();

    action::check_empty_action(rule, &mut issues);
    condition::check_tautological_condition(rule, &mut issues);
    condition::check_dead_condition(rule, &mut issues);
    condition::check_constant_comparison(rule, &mut issues);
    action::check_internal_action_conflict(rule, &mut issues);
    action::check_duplicate_actions(rule, &mut issues);
    action::check_mismatched_retract(rule, &mut issues);
    meta::check_negative_salience(rule, &mut issues);
    action::check_cyclic_self_modification(rule, &mut issues);
    action::check_local_variable_lifetimes(rule, &mut issues);
    meta::check_cross_tier_leakage(rule, &mut issues);
    meta::check_unknown_functions(rule, recognized_functions, &mut issues);

    issues
}
