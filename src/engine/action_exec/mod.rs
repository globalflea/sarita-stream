// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Execution of rule action statements against working memory contexts.

pub mod nested_setter;

use crate::ast::action::ActionNode;
use crate::ast::expr::ExpressionNode;
use crate::ast::path::{PathStep, format_path};
use crate::engine::expr_eval::evaluate_expr;
use crate::error::{Result, StreamError};
use crate::model::data_context::DataContext;
use crate::model::fact_ops;
use crate::model::fact_value::FactValue;

/// Executes an action statement against a [`DataContext`], returning modified variable paths.
///
/// # Errors
///
/// Returns [`StreamError::EvaluationError`] if an expression fails or a type mismatch occurs.
pub fn execute_action(action: &ActionNode, context: &mut DataContext) -> Result<Vec<String>> {
    match action {
        ActionNode::Assign { target, value } => {
            let val = evaluate_expr(value, context)?;
            nested_setter::set_path_value(target, val, context, false)?;
            Ok(vec![format_path(target)])
        }
        ActionNode::LocalAssign { target, value } => {
            let val = evaluate_expr(value, context)?;
            nested_setter::set_path_value(target, val, context, true)?;
            Ok(vec![])
        }
        ActionNode::AddAssign { target, value } => {
            let current = nested_setter::get_path_value(target, context)?;
            let delta = evaluate_expr(value, context)?;
            let new_val = fact_ops::fact_add(&current, &delta)?;
            nested_setter::set_path_value(target, new_val, context, false)?;
            Ok(vec![format_path(target)])
        }
        ActionNode::SubAssign { target, value } => {
            let current = nested_setter::get_path_value(target, context)?;
            let delta = evaluate_expr(value, context)?;
            let new_val = fact_ops::fact_sub(&current, &delta)?;
            nested_setter::set_path_value(target, new_val, context, false)?;
            Ok(vec![format_path(target)])
        }
        ActionNode::Complete => {
            context.complete();
            Ok(vec![])
        }
        ActionNode::Retract(rule_name) => {
            context.retract_rule(rule_name);
            Ok(vec![])
        }
        ActionNode::Delete(steps) => {
            if let Some(modified) = nested_setter::delete_path_value(steps, context)? {
                return Ok(vec![modified]);
            }
            Ok(vec![])
        }
        ActionNode::FunctionCall { name, arguments } => {
            execute_function_call(name, arguments, context)
        }
        ActionNode::MethodCall(steps) => execute_method_call(steps, context),
        ActionNode::ForEach {
            item_var,
            collection,
            body,
        } => execute_for_each(item_var, collection, body, context),
    }
}

fn execute_function_call(
    name: &str,
    arguments: &[ExpressionNode],
    context: &mut DataContext,
) -> Result<Vec<String>> {
    match name {
        "Assert" | "AssertFact" => {
            if arguments.len() >= 2 {
                let key_val = evaluate_expr(&arguments[0], context)?;
                let fact_val = evaluate_expr(&arguments[1], context)?;
                if let FactValue::String(key) = key_val {
                    context.insert(key.clone(), fact_val);
                    return Ok(vec![key]);
                }
            }
        }
        "RetractFact" => {
            if let Some(first) = arguments.first() {
                let key_val = evaluate_expr(first, context)?;
                if let FactValue::String(key) = key_val {
                    context.retract_fact(&key);
                    return Ok(vec![key]);
                }
            }
        }
        "Retract" | "retract" => {
            if let Some(first) = arguments.first() {
                let rule_val = evaluate_expr(first, context)?;
                if let FactValue::String(rule_name) = rule_val {
                    context.retract_rule(&rule_name);
                }
            }
        }
        "Complete" | "complete" => {
            context.complete();
        }
        "Changed" | "Forget" => {
            if let Some(first) = arguments.first() {
                let key_val = evaluate_expr(first, context)?;
                if let FactValue::String(key) = key_val {
                    return Ok(vec![key]);
                }
            }
        }
        _ => {
            let mut eval_args = Vec::with_capacity(arguments.len());
            for arg in arguments {
                eval_args.push(evaluate_expr(arg, context)?);
            }
            if context.has_function(name) {
                let _ = context.call_function(name, &eval_args)?;
            } else {
                let _ = crate::functions::call_builtin(name, &eval_args)?;
            }
        }
    }
    Ok(vec![])
}

fn execute_method_call(steps: &[PathStep], context: &mut DataContext) -> Result<Vec<String>> {
    if steps.is_empty() {
        return Ok(vec![]);
    }
    let (target, call_step) = steps.split_at(steps.len() - 1);
    let PathStep::Call { arguments, method } = &call_step[0] else {
        return Ok(vec![]);
    };

    if target.is_empty() {
        return execute_function_call(method, arguments, context);
    }

    let mut eval_args = Vec::with_capacity(arguments.len());
    for arg in arguments {
        eval_args.push(evaluate_expr(arg, context)?);
    }

    let mut target_val = nested_setter::get_path_value(target, context)?;
    let mutated = apply_mutating_method(&mut target_val, method, &eval_args)?;
    if mutated {
        nested_setter::set_path_value(target, target_val, context, false)?;
        return Ok(vec![format_path(target)]);
    }

    let target_name = format_path(target);
    let qualified = format!("{target_name}.{method}");
    if context.has_function(&qualified) {
        let _ = context.call_function(&qualified, &eval_args)?;
    } else if context.has_function(method) {
        let _ = context.call_function(method, &eval_args)?;
    } else {
        // Errors "Undefined function" when nothing matches, instead of a silent no-op.
        let _ = crate::functions::call_builtin(method, &eval_args)?;
    }
    Ok(vec![])
}

fn apply_mutating_method(
    target_val: &mut FactValue,
    method: &str,
    eval_args: &[FactValue],
) -> Result<bool> {
    match (target_val, method) {
        (FactValue::Array(arr), "Append" | "append" | "Push" | "push") => {
            for arg in eval_args {
                arr.push(arg.clone());
            }
            Ok(!eval_args.is_empty())
        }
        (FactValue::Array(arr), "Pop" | "pop") => {
            let _ = arr.pop();
            Ok(true)
        }
        (FactValue::Array(arr), "Clear" | "clear") => {
            arr.clear();
            Ok(true)
        }
        (FactValue::Object(map), "Clear" | "clear") => {
            map.clear();
            Ok(true)
        }
        (FactValue::Array(arr), "Remove" | "remove") => {
            if let Some(first) = eval_args.first() {
                if let FactValue::Integer(idx) = first {
                    if *idx < 0 {
                        return Err(StreamError::EvaluationError(format!(
                            "Array remove index out of bounds: {idx}"
                        )));
                    }
                    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
                    let uidx = *idx as usize;
                    if uidx >= arr.len() {
                        return Err(StreamError::EvaluationError(format!(
                            "Array remove index {uidx} out of bounds for length {}",
                            arr.len()
                        )));
                    }
                    arr.remove(uidx);
                } else {
                    arr.retain(|elem| !crate::engine::expr_eval::binary::eval_equal(elem, first));
                }
                return Ok(true);
            }
            Ok(false)
        }
        (FactValue::Object(map), "Remove" | "remove") => {
            if let Some(FactValue::String(key)) = eval_args.first() {
                map.remove(key);
                return Ok(true);
            }
            Ok(false)
        }
        (FactValue::Array(arr), "Insert" | "insert") => {
            if eval_args.len() >= 2 {
                if let FactValue::Integer(idx) = eval_args[0] {
                    if idx < 0 {
                        return Err(StreamError::EvaluationError(format!(
                            "Array insert index out of bounds: {idx}"
                        )));
                    }
                    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
                    let uidx = idx as usize;
                    if uidx > arr.len() {
                        return Err(StreamError::EvaluationError(format!(
                            "Array insert index {uidx} out of bounds for length {}",
                            arr.len()
                        )));
                    }
                    arr.insert(uidx, eval_args[1].clone());
                    return Ok(true);
                }
            }
            Ok(false)
        }
        (FactValue::Object(map), "Insert" | "insert") => {
            if eval_args.len() >= 2 {
                if let FactValue::String(key) = &eval_args[0] {
                    map.insert(key.clone(), eval_args[1].clone());
                    return Ok(true);
                }
            }
            Ok(false)
        }
        (FactValue::Object(map), m)
            if m.starts_with("Set") && m.len() > 3 && eval_args.len() == 1 =>
        {
            let prop_name = &m[3..];
            map.insert(prop_name.to_string(), eval_args[0].clone());
            Ok(true)
        }
        _ => Ok(false),
    }
}

fn execute_for_each(
    item_var: &str,
    collection: &ExpressionNode,
    body: &[ActionNode],
    context: &mut DataContext,
) -> Result<Vec<String>> {
    let coll_val = evaluate_expr(collection, context)?;
    let mut modified_paths = Vec::new();

    if let FactValue::Array(items) = coll_val {
        let mut mutated_items = items.clone();
        for (i, item) in items.into_iter().enumerate() {
            context.with_local_scope(|ctx| {
                ctx.set_local(item_var, item);
                for act in body {
                    let paths = execute_action(act, ctx)?;
                    modified_paths.extend(paths);
                }
                if let Some(updated) = ctx.get(item_var).cloned() {
                    mutated_items[i] = updated;
                }
                Ok::<(), StreamError>(())
            })?;
        }

        if let ExpressionNode::Variable(path) = collection {
            nested_setter::set_path_value(path, FactValue::Array(mutated_items), context, false)?;
            modified_paths.push(format_path(path));
        }
    }
    Ok(modified_paths)
}
