// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Binary operations, comparisons, pattern matching, and modulo evaluation.

use crate::ast::expr::{BinaryOp, ExpressionNode};
use crate::error::{Result, StreamError};
use crate::model::data_context::DataContext;
use crate::model::fact_ops;
use crate::model::fact_value::FactValue;
use std::cmp::Ordering;

/// Evaluates binary operations between expressions.
///
/// # Errors
///
/// Returns [`StreamError::EvaluationError`] if an invalid operation or type mismatch occurs.
pub fn eval_binary<F>(
    op: BinaryOp,
    left: &ExpressionNode,
    right: &ExpressionNode,
    context: &mut DataContext,
    eval_fn: &F,
) -> Result<FactValue>
where
    F: Fn(&ExpressionNode, &mut DataContext) -> Result<FactValue>,
{
    if context.three_valued {
        return eval_three_valued(op, left, right, context, eval_fn);
    }
    // Short-circuiting logical operations
    if op == BinaryOp::And {
        let l = eval_fn(left, context)?;
        if !l.is_truthy() {
            return Ok(FactValue::Boolean(false));
        }
        let r = eval_fn(right, context)?;
        return Ok(FactValue::Boolean(r.is_truthy()));
    }
    if op == BinaryOp::Or {
        let l = eval_fn(left, context)?;
        if l.is_truthy() {
            return Ok(FactValue::Boolean(true));
        }
        let r = eval_fn(right, context)?;
        return Ok(FactValue::Boolean(r.is_truthy()));
    }

    let l = eval_fn(left, context)?;
    let r = eval_fn(right, context)?;
    apply(op, &l, &r)
}

/// The three-valued forms (see [`super::kleene`]): `false && _` and `true || _` still short-circuit.
fn eval_three_valued<F>(
    op: BinaryOp,
    left: &ExpressionNode,
    right: &ExpressionNode,
    context: &mut DataContext,
    eval_fn: &F,
) -> Result<FactValue>
where
    F: Fn(&ExpressionNode, &mut DataContext) -> Result<FactValue>,
{
    use super::kleene;
    if matches!(op, BinaryOp::And | BinaryOp::Or) {
        let l = kleene::truth(&eval_fn(left, context)?);
        let decided = if op == BinaryOp::And {
            Some(false)
        } else {
            Some(true)
        };
        if l == decided {
            return Ok(kleene::fact(l));
        }
        let r = kleene::truth(&eval_fn(right, context)?);
        let both = if op == BinaryOp::And {
            kleene::and(l, r)
        } else {
            kleene::or(l, r)
        };
        return Ok(kleene::fact(both));
    }
    let l = eval_fn(left, context)?;
    let r = eval_fn(right, context)?;
    // `x == nil` and `x != nil` stay plain tests: they're how a rule asks whether a value is known.
    let nil = |e: &ExpressionNode| matches!(e, ExpressionNode::Literal(FactValue::Null));
    let nil_test = matches!(op, BinaryOp::Equal | BinaryOp::NotEqual) && (nil(left) || nil(right));
    if !nil_test && (l.is_null() || r.is_null()) {
        return Ok(FactValue::Null);
    }
    apply(op, &l, &r)
}

/// A non-logical binary operation on two values.
fn apply(op: BinaryOp, l: &FactValue, r: &FactValue) -> Result<FactValue> {
    match op {
        BinaryOp::Add => fact_ops::fact_add(l, r),
        BinaryOp::Subtract => fact_ops::fact_sub(l, r),
        BinaryOp::Multiply => fact_ops::fact_mul(l, r),
        BinaryOp::Divide => fact_ops::fact_div(l, r),
        BinaryOp::Modulo => eval_modulo(l, r),
        BinaryOp::Equal => Ok(FactValue::Boolean(eval_equal(l, r))),
        BinaryOp::NotEqual => Ok(FactValue::Boolean(!eval_equal(l, r))),
        BinaryOp::LessThan => Ok(FactValue::Boolean(
            fact_ops::safe_compare(l, r) == Some(Ordering::Less),
        )),
        BinaryOp::LessThanOrEqual => Ok(FactValue::Boolean(matches!(
            fact_ops::safe_compare(l, r),
            Some(Ordering::Less | Ordering::Equal)
        ))),
        BinaryOp::GreaterThan => Ok(FactValue::Boolean(
            fact_ops::safe_compare(l, r) == Some(Ordering::Greater),
        )),
        BinaryOp::GreaterThanOrEqual => Ok(FactValue::Boolean(matches!(
            fact_ops::safe_compare(l, r),
            Some(Ordering::Greater | Ordering::Equal)
        ))),
        BinaryOp::In => Ok(FactValue::Boolean(eval_in(l, r))),
        BinaryOp::NotIn => Ok(FactValue::Boolean(!eval_in(l, r))),
        BinaryOp::RegexMatch => eval_regex(l, r, true),
        BinaryOp::NotRegexMatch => eval_regex(l, r, false),
        BinaryOp::And | BinaryOp::Or => unreachable!(),
    }
}

/// Computes numeric modulo between two values.
///
/// # Errors
///
/// Returns [`StreamError::EvaluationError`] if divisor is zero, overflow occurs, or operands are non-numeric.
pub fn eval_modulo(lhs: &FactValue, rhs: &FactValue) -> Result<FactValue> {
    match (lhs, rhs) {
        (FactValue::Integer(l), FactValue::Integer(r)) => {
            if *r == 0 {
                return Err(StreamError::EvaluationError("Modulo by zero".into()));
            }
            l.checked_rem(*r)
                .map(FactValue::Integer)
                .ok_or_else(|| StreamError::EvaluationError("Integer modulo overflow".into()))
        }
        (FactValue::Real(l), FactValue::Real(r)) => {
            if *r == 0.0 {
                return Err(StreamError::EvaluationError("Modulo by zero".into()));
            }
            Ok(FactValue::Real(l % r))
        }
        (FactValue::Integer(l), FactValue::Real(r)) => {
            if *r == 0.0 {
                return Err(StreamError::EvaluationError("Modulo by zero".into()));
            }
            #[allow(clippy::cast_precision_loss)]
            Ok(FactValue::Real((*l as f64) % r))
        }
        (FactValue::Real(l), FactValue::Integer(r)) => {
            if *r == 0 {
                return Err(StreamError::EvaluationError("Modulo by zero".into()));
            }
            #[allow(clippy::cast_precision_loss)]
            Ok(FactValue::Real(l % (*r as f64)))
        }
        _ => Err(StreamError::EvaluationError(
            "Modulo requires numbers".into(),
        )),
    }
}

/// Evaluates equality with numeric cross-type precision safety.
#[must_use]
pub fn eval_equal(lhs: &FactValue, rhs: &FactValue) -> bool {
    if let Some(ord) = fact_ops::safe_compare(lhs, rhs) {
        return ord == Ordering::Equal;
    }
    lhs == rhs
}

/// Tests membership of an item in a collection or substring in a string.
#[must_use]
pub fn eval_in(item: &FactValue, collection: &FactValue) -> bool {
    match collection {
        FactValue::Array(arr) => arr.iter().any(|elem| eval_equal(item, elem)),
        FactValue::Object(obj) => {
            if let FactValue::String(k) = item {
                obj.contains_key(k)
            } else {
                false
            }
        }
        FactValue::String(s) => {
            if let FactValue::String(sub) = item {
                s.contains(sub.as_str())
            } else {
                false
            }
        }
        _ => false,
    }
}

/// Performs string pattern matching.
fn eval_regex(text_val: &FactValue, pat_val: &FactValue, expect_match: bool) -> Result<FactValue> {
    match (text_val, pat_val) {
        (FactValue::String(text), FactValue::String(pat)) => {
            let re = super::pattern::SimpleRegex::cached(pat.as_str())?;
            let matched = re.is_match(text.as_str());
            Ok(FactValue::Boolean(if expect_match {
                matched
            } else {
                !matched
            }))
        }
        _ => Err(StreamError::EvaluationError(
            "Pattern matching requires string operands".into(),
        )),
    }
}
