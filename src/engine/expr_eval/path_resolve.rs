// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Property path traversal and method/function resolution for expressions.

use crate::ast::path::PathStep;
use crate::error::{Result, StreamError};
use crate::model::data_context::DataContext;
use crate::model::fact_value::FactValue;

/// Resolves a variable property path traversal through the context.
///
/// # Errors
///
/// Returns [`StreamError::EvaluationError`] if an invalid operation occurs.
pub fn resolve_variable<F>(
    steps: &[PathStep],
    context: &mut DataContext,
    eval_fn: &F,
) -> Result<FactValue>
where
    F: Fn(&crate::ast::expr::ExpressionNode, &mut DataContext) -> Result<FactValue>,
{
    if steps.is_empty() {
        return Ok(FactValue::Null);
    }

    let root_key = match &steps[0] {
        PathStep::Member(name) => name.as_str(),
        _ => "",
    };
    let mut current = match &steps[0] {
        PathStep::Member(name) => context.get(name).cloned().unwrap_or(FactValue::Null),
        PathStep::Index(_) => FactValue::Null,
        PathStep::Call { method, arguments } => {
            let mut eval_args = Vec::with_capacity(arguments.len());
            for arg in arguments {
                eval_args.push(eval_fn(arg, context)?);
            }
            if context.has_function(method) {
                context.call_function(method, &eval_args)?
            } else {
                call_builtin_function(method, &eval_args)?
            }
        }
    };

    for step in &steps[1..] {
        if current.is_null() {
            return Ok(FactValue::Null);
        }
        match step {
            PathStep::Member(name) => {
                current = current.get_property(name.as_str()).clone();
            }
            PathStep::Index(idx_expr) => {
                let idx_val = eval_fn(idx_expr, context)?;
                current = match (&current, &idx_val) {
                    (FactValue::Array(_), FactValue::Integer(i)) => {
                        if *i >= 0 {
                            #[allow(clippy::cast_sign_loss, clippy::cast_possible_truncation)]
                            current.get_index(*i as usize).clone()
                        } else {
                            FactValue::Null
                        }
                    }
                    (FactValue::Object(_), FactValue::String(k)) => current.get_property(k).clone(),
                    _ => FactValue::Null,
                };
            }
            PathStep::Call { method, arguments } => {
                let mut eval_args = Vec::with_capacity(arguments.len());
                for arg in arguments {
                    eval_args.push(eval_fn(arg, context)?);
                }
                current = call_method(&current, method, &eval_args, context, root_key)?;
            }
        }
    }
    Ok(current)
}

/// Invokes standard built-in functions.
///
/// # Errors
///
/// Returns [`StreamError::EvaluationError`] if required arguments are missing or invalid.
pub fn call_builtin_function(name: &str, args: &[FactValue]) -> Result<FactValue> {
    if crate::functions::is_builtin(name) {
        return crate::functions::call_builtin(name, args);
    }

    match name {
        "len" | "count" => {
            if let Some(arg) = args.first() {
                #[allow(clippy::cast_possible_wrap)]
                match arg {
                    FactValue::Array(arr) => Ok(FactValue::Integer(arr.len() as i64)),
                    FactValue::String(s) => Ok(FactValue::Integer(s.len() as i64)),
                    FactValue::Object(obj) => Ok(FactValue::Integer(obj.len() as i64)),
                    _ => Ok(FactValue::Integer(0)),
                }
            } else {
                Err(StreamError::EvaluationError(
                    "len() requires 1 argument".into(),
                ))
            }
        }
        "contains" => {
            if args.len() == 2 {
                Ok(FactValue::Boolean(super::binary::eval_in(
                    &args[1], &args[0],
                )))
            } else {
                Err(StreamError::EvaluationError(
                    "contains() requires 2 arguments".into(),
                ))
            }
        }
        _ => Err(StreamError::EvaluationError(format!(
            "Undefined function '{name}'. Ensure the function name is spelled correctly and registered \
             in DataContext."
        ))),
    }
}

/// Calls a method on a value, in Swift's `evaluateMethod` order: the built-in methods of
/// [`crate::functions::methods`]; for an object, a context function `root.method`, then a context function
/// `method` given the object as first argument, then `GetX()`/`IsX()`/`x()` reading property `X`/`x`; then a
/// context function `root.method` or `method` with the arguments alone. A method on null is null.
///
/// # Errors
///
/// Returns [`StreamError::EvaluationError`] naming the method when none of these applies (Swift returns
/// null), or when the method itself fails.
pub fn call_method(
    target: &FactValue,
    method: &str,
    args: &[FactValue],
    context: &DataContext,
    root_key: &str,
) -> Result<FactValue> {
    if let Some(value) = crate::functions::methods::call_method(target, method, args)? {
        return Ok(value);
    }
    let qualified = (!root_key.is_empty()).then(|| format!("{root_key}.{method}"));
    if let FactValue::Object(map) = target {
        if let Some(q) = qualified.as_deref().filter(|q| context.has_function(q)) {
            return context.call_function(q, args);
        }
        if context.has_function(method) {
            let mut with_target = Vec::with_capacity(args.len() + 1);
            with_target.push(target.clone());
            with_target.extend_from_slice(args);
            return context.call_function(method, &with_target);
        }
        let accessor = if args.is_empty() {
            method
                .strip_prefix("Get")
                .and_then(|p| map.get(p))
                .or_else(|| method.strip_prefix("Is").and_then(|p| map.get(p)))
        } else {
            None
        };
        if let Some(value) = accessor.or_else(|| map.get(method)) {
            return Ok(value.clone());
        }
    }
    if let Some(q) = qualified.as_deref().filter(|q| context.has_function(q)) {
        return context.call_function(q, args);
    }
    if context.has_function(method) {
        return context.call_function(method, args);
    }
    if target.is_null() {
        return Ok(FactValue::Null);
    }
    Err(StreamError::EvaluationError(format!(
        "Undefined method '{method}' on {}",
        target.type_name()
    )))
}
