// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Nested property and subscript mutation and deletion helpers for action statements.

use crate::ast::expr::ExpressionNode;
use crate::ast::path::{PathStep, format_path};
use crate::engine::expr_eval::evaluate_expr;
use crate::error::{Result, StreamError};
use crate::model::data_context::DataContext;
use crate::model::fact_value::FactValue;
use std::collections::HashMap;

/// Sets a value at a target property path in the data context.
///
/// # Errors
///
/// Returns [`StreamError::EvaluationError`] on invalid array index or type mismatch.
pub fn set_path_value(
    path: &[PathStep],
    value: FactValue,
    context: &mut DataContext,
    is_local: bool,
) -> Result<()> {
    if path.is_empty() {
        return Ok(());
    }

    if let PathStep::Member(root_key) = &path[0] {
        if path.len() == 1 {
            if is_local {
                context.set_local(root_key.as_str(), value);
            } else {
                context.set(root_key.as_str(), value);
            }
            return Ok(());
        }

        let mut root = context.get(root_key).cloned().unwrap_or(FactValue::Null);
        if !matches!(root, FactValue::Object(_) | FactValue::Array(_))
            && matches!(path.get(1), Some(PathStep::Member(_)))
        {
            root = FactValue::Object(HashMap::new());
        }

        set_nested_value(&mut root, &path[1..], value, context)?;
        if is_local {
            context.set_local(root_key.as_str(), root);
        } else {
            context.set(root_key.as_str(), root);
        }
    }
    Ok(())
}

fn set_nested_value(
    target: &mut FactValue,
    steps: &[PathStep],
    value: FactValue,
    context: &mut DataContext,
) -> Result<()> {
    if steps.is_empty() {
        *target = value;
        return Ok(());
    }

    match &steps[0] {
        PathStep::Member(key) => {
            if !matches!(target, FactValue::Object(_)) {
                *target = FactValue::Object(HashMap::new());
            }
            if let FactValue::Object(map) = target {
                let child = map.entry(key.clone()).or_insert(FactValue::Null);
                set_nested_value(child, &steps[1..], value, context)?;
            }
        }
        PathStep::Index(idx_expr) => {
            let idx_val = evaluate_expr(idx_expr, context)?;
            match idx_val {
                FactValue::String(key) => {
                    if !matches!(target, FactValue::Object(_)) {
                        *target = FactValue::Object(HashMap::new());
                    }
                    if let FactValue::Object(map) = target {
                        let child = map.entry(key).or_insert(FactValue::Null);
                        set_nested_value(child, &steps[1..], value, context)?;
                    }
                }
                FactValue::Integer(idx) => {
                    if idx < 0 {
                        return Err(StreamError::EvaluationError(format!(
                            "Array index out of bounds: {idx}"
                        )));
                    }
                    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
                    let uidx = idx as usize;
                    let FactValue::Array(arr) = target else {
                        return Err(StreamError::EvaluationError(format!(
                            "Cannot index non-array {} with integer index {idx}",
                            target.type_name()
                        )));
                    };
                    if uidx >= arr.len() {
                        return Err(StreamError::EvaluationError(format!(
                            "Array index {uidx} out of bounds for length {}",
                            arr.len()
                        )));
                    }
                    set_nested_value(&mut arr[uidx], &steps[1..], value, context)?;
                }
                other => {
                    return Err(StreamError::EvaluationError(format!(
                        "Unsupported subscript index type: {}",
                        other.type_name()
                    )));
                }
            }
        }
        PathStep::Call { .. } => {}
    }
    Ok(())
}

/// Deletes a root fact or removes a nested map key / array element at `steps` from `root`.
///
/// # Errors
///
/// Returns [`StreamError::EvaluationError`] if an index expression fails or is out of bounds.
pub fn delete_nested(context: &mut DataContext, root: &str, steps: &[PathStep]) -> Result<()> {
    if steps.is_empty() {
        context.retract_fact(root);
        return Ok(());
    }

    let Some(mut root_val) = context.get(root).cloned() else {
        return Ok(());
    };
    remove_from_value(&mut root_val, steps, context)?;
    context.set(root, root_val);
    Ok(())
}

/// Deletes a target path from `context` and returns the formatted path that was modified.
///
/// # Errors
///
/// Returns [`StreamError::EvaluationError`] if index evaluation fails.
pub fn delete_path_value(path: &[PathStep], context: &mut DataContext) -> Result<Option<String>> {
    let Some(PathStep::Member(root)) = path.first() else {
        return Ok(None);
    };
    delete_nested(context, root, &path[1..])?;
    Ok(Some(format_path(path)))
}

fn remove_from_value(
    target: &mut FactValue,
    steps: &[PathStep],
    context: &mut DataContext,
) -> Result<()> {
    if steps.is_empty() {
        return Ok(());
    }
    if steps.len() == 1 {
        match &steps[0] {
            PathStep::Member(key) => {
                if let FactValue::Object(map) = target {
                    map.remove(key);
                }
            }
            PathStep::Index(idx_expr) => {
                let idx_val = evaluate_expr(idx_expr, context)?;
                match (target, idx_val) {
                    (FactValue::Object(map), FactValue::String(key)) => {
                        map.remove(&key);
                    }
                    (FactValue::Array(arr), FactValue::Integer(idx)) => {
                        if idx < 0 {
                            return Err(StreamError::EvaluationError(format!(
                                "Array delete index out of bounds: {idx}"
                            )));
                        }
                        #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
                        let uidx = idx as usize;
                        if uidx >= arr.len() {
                            return Err(StreamError::EvaluationError(format!(
                                "Array delete index {uidx} out of bounds for length {}",
                                arr.len()
                            )));
                        }
                        arr.remove(uidx);
                    }
                    _ => {}
                }
            }
            PathStep::Call { .. } => {}
        }
        return Ok(());
    }

    match &steps[0] {
        PathStep::Member(key) => {
            if let FactValue::Object(map) = target {
                if let Some(child) = map.get_mut(key) {
                    remove_from_value(child, &steps[1..], context)?;
                }
            }
        }
        PathStep::Index(idx_expr) => {
            let idx_val = evaluate_expr(idx_expr, context)?;
            match (target, idx_val) {
                (FactValue::Object(map), FactValue::String(key)) => {
                    if let Some(child) = map.get_mut(&key) {
                        remove_from_value(child, &steps[1..], context)?;
                    }
                }
                (FactValue::Array(arr), FactValue::Integer(idx)) if idx >= 0 => {
                    #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
                    let uidx = idx as usize;
                    if let Some(child) = arr.get_mut(uidx) {
                        remove_from_value(child, &steps[1..], context)?;
                    }
                }
                _ => {}
            }
        }
        PathStep::Call { .. } => {}
    }
    Ok(())
}

/// Reads the current value at a property path from the context.
///
/// # Errors
///
/// Returns [`StreamError::EvaluationError`] if expression evaluation fails.
pub fn get_path_value(path: &[PathStep], context: &mut DataContext) -> Result<FactValue> {
    evaluate_expr(&ExpressionNode::Variable(path.to_vec()), context)
}
