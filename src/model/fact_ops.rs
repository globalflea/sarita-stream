// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Relational comparisons and arithmetic operations for dynamic fact values.

use crate::error::{Result, StreamError};
use crate::model::fact_value::FactValue;
use std::cmp::Ordering;

const MAX_I64_AS_F64: f64 = 9_223_372_036_854_775_808.0;
const MIN_I64_AS_F64: f64 = -9_223_372_036_854_775_808.0;

/// Compares two [`FactValue`] instances for relational ordering (`<`, `<=`, `>`, `>=`).
///
/// Ensures exact integer-to-float comparisons without
/// precision loss for integers exceeding $2^{53}$.
#[must_use]
pub fn safe_compare(lhs: &FactValue, rhs: &FactValue) -> Option<Ordering> {
    match (lhs, rhs) {
        (FactValue::Integer(l), FactValue::Integer(r))
        | (FactValue::Date(l), FactValue::Date(r)) => Some(l.cmp(r)),
        (FactValue::Real(l), FactValue::Real(r)) => l.partial_cmp(r),
        (FactValue::Integer(l), FactValue::Real(r)) => compare_i64_and_f64(*l, *r),
        (FactValue::Real(l), FactValue::Integer(r)) => {
            compare_i64_and_f64(*r, *l).map(Ordering::reverse)
        }
        (FactValue::String(l), FactValue::String(r)) => Some(l.cmp(r)),
        (FactValue::Boolean(l), FactValue::Boolean(r)) => Some(l.cmp(r)),
        _ => None,
    }
}

/// Lossless comparison between an `i64` and an `f64`.
fn compare_i64_and_f64(i: i64, f: f64) -> Option<Ordering> {
    if f.is_nan() {
        return None;
    }
    if f >= MAX_I64_AS_F64 {
        return Some(Ordering::Less);
    }
    if f < MIN_I64_AS_F64 {
        return Some(Ordering::Greater);
    }

    if f.fract() == 0.0 {
        #[allow(clippy::cast_possible_truncation)]
        let f_int = f as i64;
        Some(i.cmp(&f_int))
    } else {
        #[allow(clippy::cast_possible_truncation)]
        let f_floor = f.floor() as i64;
        if i <= f_floor {
            Some(Ordering::Less)
        } else {
            Some(Ordering::Greater)
        }
    }
}

/// Performs arithmetic addition between two fact values.
///
/// # Errors
///
/// Returns [`StreamError::EvaluationError`] if operands cannot be added or overflow occurs.
pub fn fact_add(lhs: &FactValue, rhs: &FactValue) -> Result<FactValue> {
    match (lhs, rhs) {
        (FactValue::Integer(l), FactValue::Integer(r)) => l
            .checked_add(*r)
            .map(FactValue::Integer)
            .ok_or_else(|| StreamError::EvaluationError("Integer addition overflow".into())),
        (FactValue::Real(l), FactValue::Real(r)) => Ok(FactValue::Real(l + r)),
        (FactValue::Integer(l), FactValue::Real(r)) =>
        {
            #[allow(clippy::cast_precision_loss)]
            Ok(FactValue::Real(*l as f64 + r))
        }
        (FactValue::Real(l), FactValue::Integer(r)) =>
        {
            #[allow(clippy::cast_precision_loss)]
            Ok(FactValue::Real(l + *r as f64))
        }
        (FactValue::String(l), FactValue::String(r)) => {
            let mut s = l.clone();
            s.push_str(r);
            Ok(FactValue::String(s))
        }
        (FactValue::String(l), other) => {
            let mut s = l.clone();
            s.push_str(&other.to_string());
            Ok(FactValue::String(s))
        }
        _ => Err(StreamError::EvaluationError(format!(
            "Cannot add {} and {}",
            lhs.type_name(),
            rhs.type_name()
        ))),
    }
}

/// Performs arithmetic subtraction between two fact values.
///
/// # Errors
///
/// Returns [`StreamError::EvaluationError`] if operands cannot be subtracted.
pub fn fact_sub(lhs: &FactValue, rhs: &FactValue) -> Result<FactValue> {
    match (lhs, rhs) {
        (FactValue::Integer(l), FactValue::Integer(r)) => l
            .checked_sub(*r)
            .map(FactValue::Integer)
            .ok_or_else(|| StreamError::EvaluationError("Integer subtraction overflow".into())),
        (FactValue::Real(l), FactValue::Real(r)) => Ok(FactValue::Real(l - r)),
        (FactValue::Integer(l), FactValue::Real(r)) =>
        {
            #[allow(clippy::cast_precision_loss)]
            Ok(FactValue::Real(*l as f64 - r))
        }
        (FactValue::Real(l), FactValue::Integer(r)) =>
        {
            #[allow(clippy::cast_precision_loss)]
            Ok(FactValue::Real(l - *r as f64))
        }
        _ => Err(StreamError::EvaluationError(format!(
            "Cannot subtract {} from {}",
            rhs.type_name(),
            lhs.type_name()
        ))),
    }
}

/// Performs arithmetic multiplication between two fact values.
///
/// # Errors
///
/// Returns [`StreamError::EvaluationError`] if operands cannot be multiplied.
pub fn fact_mul(lhs: &FactValue, rhs: &FactValue) -> Result<FactValue> {
    match (lhs, rhs) {
        (FactValue::Integer(l), FactValue::Integer(r)) => l
            .checked_mul(*r)
            .map(FactValue::Integer)
            .ok_or_else(|| StreamError::EvaluationError("Integer multiplication overflow".into())),
        (FactValue::Real(l), FactValue::Real(r)) => Ok(FactValue::Real(l * r)),
        (FactValue::Integer(l), FactValue::Real(r)) =>
        {
            #[allow(clippy::cast_precision_loss)]
            Ok(FactValue::Real(*l as f64 * r))
        }
        (FactValue::Real(l), FactValue::Integer(r)) =>
        {
            #[allow(clippy::cast_precision_loss)]
            Ok(FactValue::Real(l * *r as f64))
        }
        _ => Err(StreamError::EvaluationError(format!(
            "Cannot multiply {} and {}",
            lhs.type_name(),
            rhs.type_name()
        ))),
    }
}

/// Performs arithmetic division between two fact values.
///
/// # Errors
///
/// Returns [`StreamError::EvaluationError`] on division by zero or invalid operands.
pub fn fact_div(lhs: &FactValue, rhs: &FactValue) -> Result<FactValue> {
    match (lhs, rhs) {
        (FactValue::Integer(l), FactValue::Integer(r)) => {
            if *r == 0 {
                return Err(StreamError::EvaluationError("Division by zero".into()));
            }
            l.checked_div(*r)
                .map(FactValue::Integer)
                .ok_or_else(|| StreamError::EvaluationError("Integer division overflow".into()))
        }
        (FactValue::Real(l), FactValue::Real(r)) => {
            if *r == 0.0 {
                return Err(StreamError::EvaluationError("Division by zero".into()));
            }
            Ok(FactValue::Real(l / r))
        }
        (FactValue::Integer(l), FactValue::Real(r)) => {
            if *r == 0.0 {
                return Err(StreamError::EvaluationError("Division by zero".into()));
            }
            #[allow(clippy::cast_precision_loss)]
            Ok(FactValue::Real(*l as f64 / r))
        }
        (FactValue::Real(l), FactValue::Integer(r)) => {
            if *r == 0 {
                return Err(StreamError::EvaluationError("Division by zero".into()));
            }
            #[allow(clippy::cast_precision_loss)]
            Ok(FactValue::Real(l / *r as f64))
        }
        _ => Err(StreamError::EvaluationError(format!(
            "Cannot divide {} by {}",
            lhs.type_name(),
            rhs.type_name()
        ))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_comparison_eliminates_ref_bug_003() {
        let big_int = FactValue::Integer(9_007_199_254_740_993);
        let float_val = FactValue::Real(9_007_199_254_740_992.0);

        // Converting big_int to a double truncates it to 9007199254740992.0, which would falsely claim equality;
        // safe_compare must correctly return Ordering::Greater!
        assert_eq!(safe_compare(&big_int, &float_val), Some(Ordering::Greater));
        assert_eq!(safe_compare(&float_val, &big_int), Some(Ordering::Less));
    }

    #[test]
    fn arithmetic_operations() {
        let i1 = FactValue::Integer(10);
        let i2 = FactValue::Integer(20);
        assert_eq!(fact_add(&i1, &i2).unwrap(), FactValue::Integer(30));
        assert_eq!(fact_sub(&i2, &i1).unwrap(), FactValue::Integer(10));
        assert_eq!(fact_mul(&i1, &i2).unwrap(), FactValue::Integer(200));
        assert_eq!(fact_div(&i2, &i1).unwrap(), FactValue::Integer(2));

        let zero = FactValue::Integer(0);
        assert!(fact_div(&i1, &zero).is_err());
    }
}
