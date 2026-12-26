// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Runtime evaluation of AST expression trees against working memory contexts.

pub mod binary;
pub mod kleene;
pub mod path_resolve;
pub mod pattern;

use crate::ast::expr::{ExpressionNode, UnaryOp};
use crate::error::{Result, StreamError};
use crate::model::data_context::DataContext;
use crate::model::fact_value::FactValue;
use std::collections::HashMap;

/// Evaluates an AST condition expression against a [`DataContext`].
///
/// # Errors
///
/// Returns [`StreamError::EvaluationError`] if an invalid operation or type mismatch occurs.
pub fn evaluate_expr(expr: &ExpressionNode, context: &mut DataContext) -> Result<FactValue> {
    match expr {
        ExpressionNode::Literal(val) => Ok(val.clone()),
        ExpressionNode::Variable(steps) => {
            path_resolve::resolve_variable(steps, context, &evaluate_expr)
        }
        ExpressionNode::Unary { op, operand } => {
            let val = evaluate_expr(operand, context)?;
            if context.three_valued && *op == UnaryOp::Not {
                return Ok(kleene::not(&val));
            }
            if context.three_valued && val.is_null() {
                return Ok(FactValue::Null);
            }
            eval_unary(*op, val)
        }
        ExpressionNode::Binary { op, left, right } => {
            binary::eval_binary(*op, left, right, context, &evaluate_expr)
        }
        ExpressionNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => {
            let cond_val = evaluate_expr(condition, context)?;
            if context.three_valued && cond_val.is_null() {
                return Ok(FactValue::Null);
            }
            if cond_val.is_truthy() {
                evaluate_expr(true_branch, context)
            } else {
                evaluate_expr(false_branch, context)
            }
        }
        ExpressionNode::FunctionCall { name, arguments } => {
            let mut eval_args = Vec::with_capacity(arguments.len());
            for arg in arguments {
                eval_args.push(evaluate_expr(arg, context)?);
            }
            if context.has_function(name) {
                context.call_function(name, &eval_args)
            } else {
                path_resolve::call_builtin_function(name, &eval_args)
            }
        }
        ExpressionNode::MethodCall {
            target,
            method,
            arguments,
        } => {
            let target_val = evaluate_expr(target, context)?;
            let mut eval_args = Vec::with_capacity(arguments.len());
            for arg in arguments {
                eval_args.push(evaluate_expr(arg, context)?);
            }
            path_resolve::call_method(&target_val, method, &eval_args, context, "")
        }
        ExpressionNode::ArrayLiteral(elements) => {
            let mut items = Vec::with_capacity(elements.len());
            for elem in elements {
                items.push(evaluate_expr(elem, context)?);
            }
            Ok(FactValue::Array(items))
        }
        ExpressionNode::ObjectLiteral(entries) => {
            let mut map = HashMap::with_capacity(entries.len());
            for (k, v) in entries {
                map.insert(k.clone(), evaluate_expr(v, context)?);
            }
            Ok(FactValue::Object(map))
        }
        ExpressionNode::All {
            item_var,
            collection,
            predicate,
        } => eval_all_quantifier(item_var, collection, predicate, context),
        ExpressionNode::Any {
            item_var,
            collection,
            predicate,
        } => eval_any_quantifier(item_var, collection, predicate, context),
    }
}

fn eval_unary(op: UnaryOp, val: FactValue) -> Result<FactValue> {
    match op {
        UnaryOp::Not => Ok(FactValue::Boolean(!val.is_truthy())),
        UnaryOp::Negate => match val {
            FactValue::Integer(i) => i
                .checked_neg()
                .map(FactValue::Integer)
                .ok_or_else(|| StreamError::EvaluationError("Integer negation overflow".into())),
            FactValue::Real(r) => Ok(FactValue::Real(-r)),
            _ => Err(StreamError::EvaluationError(
                "Negate requires number".into(),
            )),
        },
        UnaryOp::Plus => match val {
            FactValue::Integer(_) | FactValue::Real(_) => Ok(val),
            _ => Err(StreamError::EvaluationError(
                "Unary plus requires number".into(),
            )),
        },
    }
}

fn eval_all_quantifier(
    item_var: &str,
    coll_expr: &ExpressionNode,
    pred: &ExpressionNode,
    context: &mut DataContext,
) -> Result<FactValue> {
    let coll = evaluate_expr(coll_expr, context)?;
    if let FactValue::Array(items) = coll {
        for item in items {
            let matched = context.with_local_scope(|ctx| {
                ctx.set_local(item_var, item);
                evaluate_expr(pred, ctx).map(|v| v.is_truthy())
            })?;
            if !matched {
                return Ok(FactValue::Boolean(false));
            }
        }
        Ok(FactValue::Boolean(true))
    } else {
        Ok(FactValue::Boolean(false))
    }
}

fn eval_any_quantifier(
    item_var: &str,
    coll_expr: &ExpressionNode,
    pred: &ExpressionNode,
    context: &mut DataContext,
) -> Result<FactValue> {
    let coll = evaluate_expr(coll_expr, context)?;
    if let FactValue::Array(items) = coll {
        for item in items {
            let matched = context.with_local_scope(|ctx| {
                ctx.set_local(item_var, item);
                evaluate_expr(pred, ctx).map(|v| v.is_truthy())
            })?;
            if matched {
                return Ok(FactValue::Boolean(true));
            }
        }
        Ok(FactValue::Boolean(false))
    } else {
        Ok(FactValue::Boolean(false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::expr::BinaryOp;
    use crate::ast::path::PathStep;

    #[test]
    fn arithmetic_and_comparison_eval() {
        let mut ctx = DataContext::new();
        ctx.insert("Speed", 85);
        ctx.insert("Limit", 70);

        let speed_gt_limit = ExpressionNode::Binary {
            op: BinaryOp::GreaterThan,
            left: Box::new(ExpressionNode::Variable(vec![PathStep::Member(
                "Speed".into(),
            )])),
            right: Box::new(ExpressionNode::Variable(vec![PathStep::Member(
                "Limit".into(),
            )])),
        };
        let result = evaluate_expr(&speed_gt_limit, &mut ctx).unwrap();
        assert_eq!(result, FactValue::Boolean(true));
    }

    #[test]
    fn quantifiers_all_and_any() {
        let mut ctx = DataContext::new();
        ctx.insert(
            "Numbers",
            FactValue::Array(vec![
                FactValue::Integer(10),
                FactValue::Integer(20),
                FactValue::Integer(30),
            ]),
        );

        let all_pos = ExpressionNode::All {
            item_var: "$n".into(),
            collection: Box::new(ExpressionNode::Variable(vec![PathStep::Member(
                "Numbers".into(),
            )])),
            predicate: Box::new(ExpressionNode::Binary {
                op: BinaryOp::GreaterThan,
                left: Box::new(ExpressionNode::Variable(vec![PathStep::Member(
                    "$n".into(),
                )])),
                right: Box::new(ExpressionNode::Literal(FactValue::Integer(0))),
            }),
        };
        assert_eq!(
            evaluate_expr(&all_pos, &mut ctx).unwrap(),
            FactValue::Boolean(true)
        );

        let any_over_25 = ExpressionNode::Any {
            item_var: "$n".into(),
            collection: Box::new(ExpressionNode::Variable(vec![PathStep::Member(
                "Numbers".into(),
            )])),
            predicate: Box::new(ExpressionNode::Binary {
                op: BinaryOp::GreaterThan,
                left: Box::new(ExpressionNode::Variable(vec![PathStep::Member(
                    "$n".into(),
                )])),
                right: Box::new(ExpressionNode::Literal(FactValue::Integer(25))),
            }),
        };
        assert_eq!(
            evaluate_expr(&any_over_25, &mut ctx).unwrap(),
            FactValue::Boolean(true)
        );
    }
}
