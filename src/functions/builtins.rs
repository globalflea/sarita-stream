// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Standard built-in conversion and predicate functions available in GRL expressions and actions.

use crate::error::{Result, StreamError};
use crate::functions::args::{BuiltinEntry, num, require, trunc_i64};
use crate::model::fact_value::FactValue;

/// Default tolerance of `NearlyEquals` and `ApproxEquals` (Swift's `BuiltInFunctions.defaultEpsilon`).
pub const DEFAULT_EPSILON: f64 = 1e-9;

/// Value, conversion and engine-compatibility built-ins by GRL name.
pub(crate) const FUNCTIONS: &[BuiltinEntry] = &[
    // Swift: `IsNil()` with no argument is false.
    ("IsNil", |a| {
        Ok(FactValue::Boolean(
            a.first().is_some_and(FactValue::is_null),
        ))
    }),
    ("IsZero", |a| Ok(is_zero(a))),
    ("Coalesce", |a| {
        Ok(a.iter()
            .find(|v| !v.is_null())
            .cloned()
            .unwrap_or(FactValue::Null))
    }),
    ("NearlyEquals", |a| nearly_equals(a, "NearlyEquals")),
    ("ApproxEquals", |a| nearly_equals(a, "ApproxEquals")),
    ("ToInt", to_int),
    ("ToFloat", to_float),
    ("ToString", to_string_fn),
    ("ToBool", to_bool),
    // Grule compatibility: as expressions these only report `true`; the action executor handles the
    // statement forms (`Complete()`, `Retract(..)`, `Assert(key, value)`, ...).
    ("Complete", |_| Ok(FactValue::Boolean(true))),
    ("Changed", |_| Ok(FactValue::Boolean(true))),
    ("Forget", |_| Ok(FactValue::Boolean(true))),
    ("Assert", |_| Ok(FactValue::Boolean(true))),
    ("AssertFact", |_| Ok(FactValue::Boolean(true))),
    ("RetractFact", |_| Ok(FactValue::Boolean(true))),
];

/// `NearlyEquals(a, b, [eps])`: `|a − b| ≤ eps`; a missing or non-numeric `eps` is [`DEFAULT_EPSILON`].
fn nearly_equals(args: &[FactValue], function: &str) -> Result<FactValue> {
    require(
        args,
        2,
        function,
        "at least 2 numeric arguments: (a, b, [epsilon])",
    )?;
    let (a, b) = (num(args, 0, function)?, num(args, 1, function)?);
    let eps = args
        .get(2)
        .and_then(FactValue::as_f64)
        .unwrap_or(DEFAULT_EPSILON);
    Ok(FactValue::Boolean((a - b).abs() <= eps))
}

/// Checks if an array fact contains the given value.
#[must_use]
pub fn array_contains(array: &FactValue, item: &FactValue) -> bool {
    if let FactValue::Array(elements) = array {
        elements.contains(item)
    } else {
        false
    }
}

/// Returns `true` if a value is zero, empty, false, or null (`IsZero`).
#[must_use]
pub(crate) fn is_zero(args: &[FactValue]) -> FactValue {
    let Some(val) = args.first() else {
        return FactValue::Boolean(true);
    };
    let res = match val {
        FactValue::Null => true,
        FactValue::Boolean(b) => !*b,
        FactValue::Integer(i) => *i == 0,
        FactValue::Real(r) => *r == 0.0,
        FactValue::String(s) => s.is_empty(),
        FactValue::Array(a) => a.is_empty(),
        FactValue::Object(m) => m.is_empty(),
        FactValue::Date(ms) => *ms == 0,
    };
    FactValue::Boolean(res)
}

/// Converts a fact value to `FactValue::Integer` (`ToInt`); reals truncate toward zero, and NaN,
/// infinities and out-of-range values are errors.
pub(crate) fn to_int(args: &[FactValue]) -> Result<FactValue> {
    let val = args
        .first()
        .ok_or_else(|| StreamError::EvaluationError("ToInt requires 1 argument".into()))?;
    match val {
        FactValue::Integer(i) => Ok(FactValue::Integer(*i)),
        FactValue::Real(r) => trunc_i64(*r, "ToInt").map(FactValue::Integer),
        FactValue::Boolean(b) => Ok(FactValue::Integer(i64::from(*b))),
        FactValue::Date(ms) => Ok(FactValue::Integer(*ms)),
        FactValue::String(s) => {
            let trimmed = s.trim();
            if let Ok(i) = trimmed.parse::<i64>() {
                Ok(FactValue::Integer(i))
            } else if let Ok(f) = trimmed.parse::<f64>() {
                trunc_i64(f, "ToInt").map(FactValue::Integer)
            } else {
                Err(StreamError::EvaluationError(format!(
                    "Cannot convert '{s}' to integer"
                )))
            }
        }
        other => Err(StreamError::EvaluationError(format!(
            "Cannot convert {} to integer",
            other.type_name()
        ))),
    }
}

/// Converts a fact value to `FactValue::Real` (`ToFloat`).
#[allow(clippy::cast_precision_loss)]
pub(crate) fn to_float(args: &[FactValue]) -> Result<FactValue> {
    let val = args
        .first()
        .ok_or_else(|| StreamError::EvaluationError("ToFloat requires 1 argument".into()))?;
    match val {
        FactValue::Real(r) => Ok(FactValue::Real(*r)),
        FactValue::Integer(i) => Ok(FactValue::Real(*i as f64)),
        FactValue::Boolean(b) => Ok(FactValue::Real(if *b { 1.0 } else { 0.0 })),
        FactValue::Date(ms) => Ok(FactValue::Real(*ms as f64)),
        FactValue::String(s) => s
            .trim()
            .parse::<f64>()
            .map(FactValue::Real)
            .map_err(|_| StreamError::EvaluationError(format!("Cannot convert '{s}' to float"))),
        other => Err(StreamError::EvaluationError(format!(
            "Cannot convert {} to float",
            other.type_name()
        ))),
    }
}

/// Converts a fact value to `FactValue::String` (`ToString`).
pub(crate) fn to_string_fn(args: &[FactValue]) -> Result<FactValue> {
    let val = args
        .first()
        .ok_or_else(|| StreamError::EvaluationError("ToString requires 1 argument".into()))?;
    match val {
        FactValue::String(s) => Ok(FactValue::String(s.clone())),
        other => Ok(FactValue::String(other.to_string())),
    }
}

/// Converts a fact value to `FactValue::Boolean` (`ToBool`).
pub(crate) fn to_bool(args: &[FactValue]) -> Result<FactValue> {
    let val = args
        .first()
        .ok_or_else(|| StreamError::EvaluationError("ToBool requires 1 argument".into()))?;
    match val {
        FactValue::Boolean(b) => Ok(FactValue::Boolean(*b)),
        FactValue::Integer(i) => Ok(FactValue::Boolean(*i != 0)),
        FactValue::Real(r) => Ok(FactValue::Boolean(*r != 0.0 && !r.is_nan())),
        FactValue::Null => Ok(FactValue::Boolean(false)),
        FactValue::String(s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" => Ok(FactValue::Boolean(true)),
            "false" | "0" | "no" | "" => Ok(FactValue::Boolean(false)),
            _ => Err(StreamError::EvaluationError(format!(
                "Cannot convert '{s}' to boolean"
            ))),
        },
        other => Ok(FactValue::Boolean(other.is_truthy())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_array_contains() {
        let arr = FactValue::Array(vec![FactValue::Integer(1), FactValue::Integer(2)]);
        assert!(array_contains(&arr, &FactValue::Integer(2)));
        assert!(!array_contains(&arr, &FactValue::Integer(3)));
    }

    #[test]
    fn type_conversions_and_is_zero() {
        assert_eq!(is_zero(&[FactValue::Integer(0)]), FactValue::Boolean(true));
        assert_eq!(
            to_int(&[FactValue::from("42")]).unwrap(),
            FactValue::Integer(42)
        );
        assert_eq!(
            to_float(&[FactValue::from("3.5")]).unwrap(),
            FactValue::Real(3.5)
        );
        assert_eq!(
            to_string_fn(&[FactValue::Integer(99)]).unwrap(),
            FactValue::from("99")
        );
        assert_eq!(
            to_bool(&[FactValue::from("true")]).unwrap(),
            FactValue::Boolean(true)
        );
    }
}
