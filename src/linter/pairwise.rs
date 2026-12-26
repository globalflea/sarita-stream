// Copyright (c) 2026 the Sarita project authors

//! Pairwise relational and conflict analysis across rules.

use super::analysis::meta::extract_cond_vars;
use super::issue::{LintCategory, LintIssue, LintSeverity};
use crate::ast::action::ActionNode;
use crate::ast::expr::ExpressionNode;
use crate::ast::path::format_path;
use crate::ast::rule::RuleEntry;
use std::collections::{HashMap, HashSet};

/// Analyzes all pairs of rules in a ruleset for relational anomalies and conflicts.
#[must_use]
pub fn analyze_pairs(rules: &[RuleEntry]) -> Vec<LintIssue> {
    let mut issues = Vec::new();
    let count = rules.len();
    if count < 2 {
        return issues;
    }

    for i in 0..count {
        for j in (i + 1)..count {
            let rule_a = &rules[i];
            let rule_b = &rules[j];

            check_duplicate_rule_names(rule_a, rule_b, &mut issues);
            check_conflicting_actions(rule_a, rule_b, &mut issues);
            check_redundant_rules(rule_a, rule_b, &mut issues);
            check_shadowed_rules(rule_a, rule_b, &mut issues);
            check_mutual_cycle_hazards(rule_a, rule_b, &mut issues);
        }
    }

    issues
}

fn check_duplicate_rule_names(rule_a: &RuleEntry, rule_b: &RuleEntry, issues: &mut Vec<LintIssue>) {
    if rule_a.name == rule_b.name {
        issues.push(
            LintIssue::new(
                LintSeverity::Error,
                LintCategory::DuplicateRule,
                Some(rule_b.name.clone()),
                None,
                None,
                format!(
                    "Duplicate rule name '{}' found; multiple rules share this name",
                    rule_b.name
                ),
            )
            .with_suggestion("Rename duplicate rule to ensure unique identification."),
        );
    }
}

fn check_conflicting_actions(rule_a: &RuleEntry, rule_b: &RuleEntry, issues: &mut Vec<LintIssue>) {
    if rule_a.agenda_group != rule_b.agenda_group {
        return;
    }
    if rule_a.when_scope != rule_b.when_scope {
        return;
    }

    let a_assignments = extract_assignments(&rule_a.then_scope);
    let b_assignments = extract_assignments(&rule_b.then_scope);

    for (path, a_expr) in &a_assignments {
        if let Some(b_expr) = b_assignments.get(path) {
            if a_expr != b_expr {
                issues.push(
                    LintIssue::new(
                        LintSeverity::Error,
                        LintCategory::ConflictingAction,
                        Some(rule_b.name.clone()),
                        None,
                        None,
                        format!(
                            "Rules '{}' and '{}' have identical conditions but assign conflicting values to '{path}'",
                            rule_a.name, rule_b.name
                        ),
                    )
                    .with_suggestion("Reconcile conflicting action assignments or refine conditions."),
                );
                return;
            }
        }
    }
}

fn check_redundant_rules(rule_a: &RuleEntry, rule_b: &RuleEntry, issues: &mut Vec<LintIssue>) {
    if rule_a.agenda_group == rule_b.agenda_group
        && rule_a.salience == rule_b.salience
        && rule_a.when_scope == rule_b.when_scope
        && rule_a.then_scope == rule_b.then_scope
    {
        issues.push(
            LintIssue::new(
                LintSeverity::Warning,
                LintCategory::RedundantRule,
                Some(rule_b.name.clone()),
                None,
                None,
                format!(
                    "Rule '{}' is completely redundant with rule '{}'",
                    rule_b.name, rule_a.name
                ),
            )
            .with_suggestion("Remove redundant duplicate rule."),
        );
    }
}

/// Checks for shadowed rules across salience levels.
fn check_shadowed_rules(rule_a: &RuleEntry, rule_b: &RuleEntry, issues: &mut Vec<LintIssue>) {
    if rule_a.agenda_group != rule_b.agenda_group {
        return;
    }
    if rule_a.when_scope != rule_b.when_scope {
        return;
    }

    // Evaluate symmetrically regardless of which rule appears first
    let (higher, lower) = match rule_a.salience.cmp(&rule_b.salience) {
        std::cmp::Ordering::Greater => (rule_a, rule_b),
        std::cmp::Ordering::Less => (rule_b, rule_a),
        std::cmp::Ordering::Equal => return,
    };

    let higher_has_retract = has_retract_action(higher);
    let higher_has_complete = higher
        .then_scope
        .iter()
        .any(|a| matches!(a, ActionNode::Complete));
    let has_conflict = has_conflicting_assignment(&higher.then_scope, &lower.then_scope);

    if higher_has_retract || higher_has_complete || has_conflict {
        issues.push(
            LintIssue::new(
                LintSeverity::Warning,
                LintCategory::ShadowedRule,
                Some(lower.name.clone()),
                None,
                None,
                format!(
                    "Rule '{}' (salience {}) is shadowed by higher-priority rule '{}' (salience {})",
                    lower.name, lower.salience, higher.name, higher.salience
                ),
            )
            .with_suggestion("Adjust rule salience or merge actions to resolve rule shadowing."),
        );
    }
}

fn check_mutual_cycle_hazards(rule_a: &RuleEntry, rule_b: &RuleEntry, issues: &mut Vec<LintIssue>) {
    if rule_a.agenda_group != rule_b.agenda_group {
        return;
    }
    if has_retract_action(rule_a)
        || has_retract_action(rule_b)
        || has_complete_action(rule_a)
        || has_complete_action(rule_b)
    {
        return;
    }

    let a_assigned = extract_assigned_paths(&rule_a.then_scope);
    let b_assigned = extract_assigned_paths(&rule_b.then_scope);

    let mut a_cond_vars = HashSet::new();
    extract_cond_vars(&rule_a.when_scope, &mut a_cond_vars);

    let mut b_cond_vars = HashSet::new();
    extract_cond_vars(&rule_b.when_scope, &mut b_cond_vars);

    let a_mutates_b = a_assigned.iter().any(|v| b_cond_vars.contains(v));
    let b_mutates_a = b_assigned.iter().any(|v| a_cond_vars.contains(v));

    if a_mutates_b && b_mutates_a {
        issues.push(
            LintIssue::new(
                LintSeverity::Warning,
                LintCategory::MutualCycleHazard,
                Some(rule_b.name.clone()),
                None,
                None,
                format!(
                    "Rules '{}' and '{}' form a mutual cycle ping-pong hazard without Retract or Complete",
                    rule_a.name, rule_b.name
                ),
            )
            .with_suggestion("Add state guard conditions or invoke Retract() to break the cycle."),
        );
    }
}

fn extract_assignments(actions: &[ActionNode]) -> HashMap<String, &ExpressionNode> {
    let mut map = HashMap::new();
    for a in actions {
        if let ActionNode::Assign { target, value } = a {
            map.insert(format_path(target), value);
        }
    }
    map
}

fn extract_assigned_paths(actions: &[ActionNode]) -> HashSet<String> {
    let mut set = HashSet::new();
    for a in actions {
        match a {
            ActionNode::Assign { target, .. }
            | ActionNode::AddAssign { target, .. }
            | ActionNode::SubAssign { target, .. } => {
                set.insert(format_path(target));
            }
            _ => {}
        }
    }
    set
}

fn has_retract_action(rule: &RuleEntry) -> bool {
    rule.then_scope
        .iter()
        .any(|a| matches!(a, ActionNode::Retract(_)))
}

fn has_complete_action(rule: &RuleEntry) -> bool {
    rule.then_scope
        .iter()
        .any(|a| matches!(a, ActionNode::Complete))
}

fn has_conflicting_assignment(a_actions: &[ActionNode], b_actions: &[ActionNode]) -> bool {
    let a_map = extract_assignments(a_actions);
    let b_map = extract_assignments(b_actions);
    a_map
        .iter()
        .any(|(k, v)| b_map.get(k).is_some_and(|bv| bv != v))
}
