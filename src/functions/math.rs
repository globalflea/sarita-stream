// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Core arithmetic, rounding, power and logarithm functions for GRL expressions.

use crate::error::{Result, StreamError};
use crate::functions::args::{self, BuiltinEntry, invalid, num, require, unary};
use crate::model::fact_value::FactValue;

/// Core maths built-ins by GRL name.
pub(crate) const FUNCTIONS: &[BuiltinEntry] = &[
    ("Abs", abs),
    ("Sign", sign),
    ("Mod", mod_fn),
    ("Sqrt", sqrt),
    ("Cbrt", |a| unary(a, "Cbrt", f64::cbrt)),
    ("Pow", |a| args::binary(a, "Pow", f64::powf)),
    ("Pow10", |a| unary(a, "Pow10", |n| 10f64.powf(n))),
    ("Hypot", |a| args::binary(a, "Hypot", f64::hypot)),
    ("MathLog", |a| unary(a, "MathLog", f64::ln)),
    ("Log10", |a| unary(a, "Log10", f64::log10)),
    ("Log2", |a| unary(a, "Log2", f64::log2)),
    ("Log1p", |a| unary(a, "Log1p", f64::ln_1p)),
    ("Exp", |a| unary(a, "Exp", f64::exp)),
    ("Exp2", |a| unary(a, "Exp2", f64::exp2)),
    ("Expm1", |a| unary(a, "Expm1", f64::exp_m1)),
    ("Ceil", |a| round_with(a, "Ceil", f64::ceil)),
    ("Floor", |a| round_with(a, "Floor", f64::floor)),
    ("Round", |a| round_with(a, "Round", f64::round)),
    ("Trunc", |a| unary(a, "Trunc", f64::trunc)),
    ("RoundToEven", |a| {
        unary(a, "RoundToEven", f64::round_ties_even)
    }),
    ("Min", |a| extremum(a, "Min", true)),
    ("Max", |a| extremum(a, "Max", false)),
    ("Clamp", clamp),
];

/// `Abs(x)`: an integer stays an integer; `Abs(i64::MIN)` is an error.
pub(crate) fn abs(args: &[FactValue]) -> Result<FactValue> {
    match args.first() {
        Some(FactValue::Integer(i)) => i.checked_abs().map(FactValue::Integer).ok_or_else(|| {
            StreamError::EvaluationError("Integer overflow in Abs(i64::MIN)".into())
        }),
        Some(FactValue::Real(r)) => Ok(FactValue::Real(r.abs())),
        _ => Err(invalid("Abs", "argument must be a number")),
    }
}

/// `Sign(x)`: `-1`, `0` or `1`, keeping the argument's type.
pub(crate) fn sign(args: &[FactValue]) -> Result<FactValue> {
    match args.first() {
        Some(FactValue::Integer(i)) => Ok(FactValue::Integer(i.signum())),
        Some(FactValue::Real(r)) if r.is_nan() || *r == 0.0 => Ok(FactValue::Real(*r)),
        Some(FactValue::Real(r)) => Ok(FactValue::Real(r.signum())),
        _ => Err(invalid("Sign", "argument must be a number")),
    }
}

/// `Mod(a, b)`: integer remainder for integers, `fmod` otherwise; division by zero and
/// `Mod(i64::MIN, -1)` are errors.
pub(crate) fn mod_fn(args: &[FactValue]) -> Result<FactValue> {
    require(args, 2, "Mod", "2 numeric arguments: (a, b)")?;
    if let (FactValue::Integer(a), FactValue::Integer(b)) = (&args[0], &args[1]) {
        if *b == 0 {
            return Err(StreamError::EvaluationError(
                "Division by zero in Mod".into(),
            ));
        }
        return a.checked_rem(*b).map(FactValue::Integer).ok_or_else(|| {
            StreamError::EvaluationError("Integer overflow in Mod(i64::MIN, -1)".into())
        });
    }
    let (a, b) = (num(args, 0, "Mod")?, num(args, 1, "Mod")?);
    if b == 0.0 {
        return Err(StreamError::EvaluationError(
            "Division by zero in Mod".into(),
        ));
    }
    Ok(FactValue::Real(a % b))
}

/// `Sqrt(x)`: a negative (or NaN) argument is an error, as in Swift.
pub(crate) fn sqrt(args: &[FactValue]) -> Result<FactValue> {
    let x = num(args, 0, "Sqrt")?;
    if x >= 0.0 {
        Ok(FactValue::Real(x.sqrt()))
    } else {
        Err(invalid(
            "Sqrt",
            format!("cannot take the square root of {x}"),
        ))
    }
}

/// `Ceil`, `Floor`, `Round`: an integer stays an integer, a real gives a real.
fn round_with(args: &[FactValue], function: &str, f: fn(f64) -> f64) -> Result<FactValue> {
    match args.first() {
        Some(v @ FactValue::Integer(_)) => Ok(v.clone()),
        Some(FactValue::Real(r)) => Ok(FactValue::Real(f(*r))),
        _ => Err(invalid(function, "argument must be a number")),
    }
}

/// `Min(a, b, …)` / `Max(a, b, …)`: at least two numbers; an integer when all are integers.
fn extremum(args: &[FactValue], function: &str, smallest: bool) -> Result<FactValue> {
    require(args, 2, function, "at least 2 numeric arguments")?;
    if args.iter().all(|v| matches!(v, FactValue::Integer(_))) {
        let ints = args.iter().filter_map(FactValue::as_i64);
        let best = if smallest { ints.min() } else { ints.max() };
        return best
            .map(FactValue::Integer)
            .ok_or_else(|| invalid(function, "no arguments"));
    }
    let mut best: Option<f64> = None;
    for idx in 0..args.len() {
        let x = num(args, idx, function)?;
        best = Some(best.map_or(x, |b| if smallest { b.min(x) } else { b.max(x) }));
    }
    best.map(FactValue::Real)
        .ok_or_else(|| invalid(function, "no arguments"))
}

/// `Clamp(x, low, high)`: `min(max(x, low), high)`, integers if all three are integers.
///
/// Written as `min(max(..))` like Swift: `Ord::clamp` and `f64::clamp` panic when `low > high` or on NaN.
pub(crate) fn clamp(args: &[FactValue]) -> Result<FactValue> {
    require(args, 3, "Clamp", "3 arguments: (value, min, max)")?;
    if let (FactValue::Integer(v), FactValue::Integer(low), FactValue::Integer(high)) =
        (&args[0], &args[1], &args[2])
    {
        return Ok(FactValue::Integer((*v).max(*low).min(*high)));
    }
    let (v, low, high) = (
        num(args, 0, "Clamp")?,
        num(args, 1, "Clamp")?,
        num(args, 2, "Clamp")?,
    );
    Ok(FactValue::Real(v.max(low).min(high)))
}
