// Copyright (c) 2026 the Sarita project authors

//! Condition clause analysis: tautologies, contradictions, and constant comparisons.

use crate::ast::action::ActionNode;
use crate::ast::expr::{BinaryOp, ExpressionNode};
use crate::ast::path::format_path;
use crate::ast::rule::RuleEntry;
use crate::linter::issue::{LintCategory, LintIssue, LintSeverity};
use crate::model::fact_value::FactValue;
use std::collections::HashMap;

/// Checks for tautological condition expressions.
pub(crate) fn check_tautological_condition(rule: &RuleEntry, issues: &mut Vec<LintIssue>) {
    let is_tautology = match &rule.when_scope {
        ExpressionNode::Literal(FactValue::Boolean(true)) => true,
        ExpressionNode::Binary {
            op: BinaryOp::Equal,
            left,
            right,
        } => left == right,
        _ => false,
    };

    if is_tautology && !has_retract_or_complete(rule) {
        issues.push(
            LintIssue::new(
                LintSeverity::Warning,
                LintCategory::TautologicalCondition,
                Some(rule.name.clone()),
                None,
                None,
                format!(
                    "Rule '{}' has a tautological condition that is always true",
                    rule.name
                ),
            )
            .with_suggestion("Add specific condition criteria or include Retract() / Complete()."),
        );
    }
}

/// Checks for mathematically impossible condition clauses.
pub(crate) fn check_dead_condition(rule: &RuleEntry, issues: &mut Vec<LintIssue>) {
    let clauses = flatten_and(&rule.when_scope);

    for c in &clauses {
        if matches!(c, ExpressionNode::Literal(FactValue::Boolean(false))) {
            issues.push(LintIssue::new(
                LintSeverity::Warning,
                LintCategory::DeadCondition,
                Some(rule.name.clone()),
                None,
                None,
                format!(
                    "Rule '{}' has a condition containing literal 'false'",
                    rule.name
                ),
            ));
            return;
        }
    }

    let mut lower_bounds: HashMap<String, BoundRecord> = HashMap::new();
    let mut upper_bounds: HashMap<String, BoundRecord> = HashMap::new();

    for c in &clauses {
        if let ExpressionNode::Binary { op, left, right } = c {
            if let (Some(var), Some(num)) = (extract_var(left), extract_num(right)) {
                record_bound(*op, &var, num, false, &mut lower_bounds, &mut upper_bounds);
            } else if let (Some(num), Some(var)) = (extract_num(left), extract_var(right)) {
                record_bound(*op, &var, num, true, &mut lower_bounds, &mut upper_bounds);
            }
        }
    }

    for (var, lower) in lower_bounds {
        if let Some(upper) = upper_bounds.get(&var) {
            let impossible = lower.val > upper.val
                || ((lower.val - upper.val).abs() < f64::EPSILON
                    && (!lower.inclusive || !upper.inclusive));
            if impossible {
                issues.push(LintIssue::new(
                    LintSeverity::Warning,
                    LintCategory::DeadCondition,
                    Some(rule.name.clone()),
                    None,
                    None,
                    format!(
                        "Rule '{}' contains contradictory bounds for variable '{var}'",
                        rule.name
                    ),
                ));
                return;
            }
        }
    }
}

/// Checks for constant literal comparisons in condition.
pub(crate) fn check_constant_comparison(rule: &RuleEntry, issues: &mut Vec<LintIssue>) {
    let clauses = flatten_and(&rule.when_scope);
    for c in clauses {
        if let ExpressionNode::Binary { op, left, right } = c {
            if matches!(**left, ExpressionNode::Literal(_))
                && matches!(**right, ExpressionNode::Literal(_))
            {
                issues.push(LintIssue::new(
                    LintSeverity::Warning,
                    LintCategory::ConstantComparison,
                    Some(rule.name.clone()),
                    None,
                    None,
                    format!(
                        "Rule '{}' contains constant comparison in condition: {op:?}",
                        rule.name
                    ),
                ));
            }
        }
    }
}

fn record_bound(
    op: BinaryOp,
    var: &str,
    num: f64,
    inverted: bool,
    lowers: &mut HashMap<String, BoundRecord>,
    uppers: &mut HashMap<String, BoundRecord>,
) {
    let effective_op = if inverted {
        match op {
            BinaryOp::GreaterThan => BinaryOp::LessThan,
            BinaryOp::GreaterThanOrEqual => BinaryOp::LessThanOrEqual,
            BinaryOp::LessThan => BinaryOp::GreaterThan,
            BinaryOp::LessThanOrEqual => BinaryOp::GreaterThanOrEqual,
            other => other,
        }
    } else {
        op
    };

    match effective_op {
        BinaryOp::GreaterThan => {
            let b = BoundRecord {
                val: num,
                inclusive: false,
            };
            lowers
                .entry(var.to_string())
                .and_modify(|e| {
                    if num > e.val || ((num - e.val).abs() < f64::EPSILON && !b.inclusive) {
                        *e = b;
                    }
                })
                .or_insert(b);
        }
        BinaryOp::GreaterThanOrEqual => {
            let b = BoundRecord {
                val: num,
                inclusive: true,
            };
            lowers
                .entry(var.to_string())
                .and_modify(|e| {
                    if num > e.val {
                        *e = b;
                    }
                })
                .or_insert(b);
        }
        BinaryOp::LessThan => {
            let b = BoundRecord {
                val: num,
                inclusive: false,
            };
            uppers
                .entry(var.to_string())
                .and_modify(|e| {
                    if num < e.val || ((num - e.val).abs() < f64::EPSILON && !b.inclusive) {
                        *e = b;
                    }
                })
                .or_insert(b);
        }
        BinaryOp::LessThanOrEqual => {
            let b = BoundRecord {
                val: num,
                inclusive: true,
            };
            uppers
                .entry(var.to_string())
                .and_modify(|e| {
                    if num < e.val {
                        *e = b;
                    }
                })
                .or_insert(b);
        }
        _ => {}
    }
}

#[derive(Clone, Copy)]
struct BoundRecord {
    val: f64,
    inclusive: bool,
}

pub(crate) fn has_retract_or_complete(rule: &RuleEntry) -> bool {
    rule.then_scope.iter().any(|a| match a {
        ActionNode::Retract(_) | ActionNode::Complete => true,
        ActionNode::FunctionCall { name, .. } => name == "Retract" || name == "Complete",
        _ => false,
    })
}

pub(crate) fn flatten_and(expr: &ExpressionNode) -> Vec<&ExpressionNode> {
    let mut clauses = Vec::new();
    let mut stack = vec![expr];
    while let Some(curr) = stack.pop() {
        if let ExpressionNode::Binary {
            op: BinaryOp::And,
            left,
            right,
        } = curr
        {
            stack.push(right);
            stack.push(left);
        } else {
            clauses.push(curr);
        }
    }
    clauses
}

fn extract_var(expr: &ExpressionNode) -> Option<String> {
    match expr {
        ExpressionNode::Variable(steps) => Some(format_path(steps)),
        _ => None,
    }
}

fn extract_num(expr: &ExpressionNode) -> Option<f64> {
    match expr {
        #[allow(clippy::cast_precision_loss)]
        ExpressionNode::Literal(FactValue::Integer(i)) => Some(*i as f64),
        ExpressionNode::Literal(FactValue::Real(r)) => Some(*r),
        _ => None,
    }
}
