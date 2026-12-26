// Copyright (c) 2026 the Sarita project authors

//! Argument extraction helpers shared by the built-in function modules.
//!
//! Every helper reports a wrong argument as [`StreamError::EvaluationError`] naming the function, in the form
//! Swift `Sarita Stream` uses for `invalidFunctionArguments`.

use crate::error::{Result, StreamError};
use crate::model::fact_value::FactValue;

/// Signature shared by every built-in function.
pub type BuiltinFn = fn(&[FactValue]) -> Result<FactValue>;

/// One entry of a built-in function table: the GRL name and its implementation.
pub type BuiltinEntry = (&'static str, BuiltinFn);

/// Builds the error for a call with wrong arguments.
pub(crate) fn invalid(function: &str, reason: impl std::fmt::Display) -> StreamError {
    StreamError::EvaluationError(format!(
        "Invalid arguments for function '{function}': {reason}"
    ))
}

/// Fails unless at least `count` arguments were passed; `signature` describes the expected call.
pub(crate) fn require(
    args: &[FactValue],
    count: usize,
    function: &str,
    signature: &str,
) -> Result<()> {
    if args.len() < count {
        return Err(invalid(function, format!("requires {signature}")));
    }
    Ok(())
}

/// Returns argument `idx` as a number (integer or real).
pub(crate) fn num(args: &[FactValue], idx: usize, function: &str) -> Result<f64> {
    args.get(idx).and_then(FactValue::as_f64).ok_or_else(|| {
        invalid(
            function,
            format!(
                "argument {} must be a number, got {}",
                idx + 1,
                describe(args.get(idx))
            ),
        )
    })
}

/// Returns argument `idx` as a string slice.
pub(crate) fn text<'a>(args: &'a [FactValue], idx: usize, function: &str) -> Result<&'a str> {
    args.get(idx).and_then(FactValue::as_str).ok_or_else(|| {
        invalid(
            function,
            format!(
                "argument {} must be a string, got {}",
                idx + 1,
                describe(args.get(idx))
            ),
        )
    })
}

/// Truncates a real toward zero into an `i64`, rejecting NaN, infinities and values out of range.
///
/// Swift converts with `Int(x)`, which traps on these inputs.
#[allow(clippy::cast_possible_truncation)]
pub(crate) fn trunc_i64(value: f64, function: &str) -> Result<i64> {
    // 2^63 is exactly representable; every finite value strictly inside (-2^63, 2^63) truncates into range.
    const LIMIT: f64 = 9_223_372_036_854_775_808.0;
    let t = value.trunc();
    if t.is_finite() && t > -LIMIT && t < LIMIT {
        Ok(t as i64)
    } else {
        Err(invalid(
            function,
            format!("{value} cannot be converted to an integer"),
        ))
    }
}

/// Returns argument `idx` as an integer: an integer as is, a real truncated toward zero.
pub(crate) fn int(args: &[FactValue], idx: usize, function: &str) -> Result<i64> {
    match args.get(idx) {
        Some(FactValue::Integer(i)) => Ok(*i),
        Some(FactValue::Real(r)) => trunc_i64(*r, function),
        other => Err(invalid(
            function,
            format!(
                "argument {} must be a number, got {}",
                idx + 1,
                describe(other)
            ),
        )),
    }
}

/// Applies a real function to the first argument (`f(x)` returning a real).
pub(crate) fn unary(args: &[FactValue], function: &str, f: fn(f64) -> f64) -> Result<FactValue> {
    Ok(FactValue::Real(f(num(args, 0, function)?)))
}

/// Applies a real function to the first two arguments (`f(x, y)` returning a real).
pub(crate) fn binary(
    args: &[FactValue],
    function: &str,
    f: fn(f64, f64) -> f64,
) -> Result<FactValue> {
    require(args, 2, function, "2 numeric arguments")?;
    Ok(FactValue::Real(f(
        num(args, 0, function)?,
        num(args, 1, function)?,
    )))
}

/// Converts an element count to a GRL integer.
pub(crate) fn count(n: usize) -> FactValue {
    FactValue::Integer(i64::try_from(n).unwrap_or(i64::MAX))
}

fn describe(value: Option<&FactValue>) -> &'static str {
    value.map_or("nothing", FactValue::type_name)
}
