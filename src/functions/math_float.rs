// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.
//
// Derived from musl, src/math/scalbn.c (https://musl.libc.org),
// Copyright (c) 2005-2020 Rich Felker, et al., MIT (LICENSES/musl.txt).
// Changed: translated from C to Rust; the exponent is limited first.
//
// Derived from fdlibm, e_remainder.c (https://www.netlib.org/fdlibm/),
// Copyright (C) 1993 by Sun Microsystems, Inc. All rights reserved, the notice in the named file (LICENSES/fdlibm.txt).
// Changed: translated from C to Rust; works on values instead of words of their bits.

//! Trigonometric functions and IEEE-754 floating-point helpers (Go `math` names) for GRL expressions.

use crate::error::Result;
use crate::functions::args::{self, BuiltinEntry, invalid, num, require, trunc_i64, unary};
use crate::model::fact_value::FactValue;

/// Trigonometric and floating-point built-ins by GRL name.
pub(crate) const FUNCTIONS: &[BuiltinEntry] = &[
    ("Sin", |a| unary(a, "Sin", f64::sin)),
    ("Cos", |a| unary(a, "Cos", f64::cos)),
    ("Tan", |a| unary(a, "Tan", f64::tan)),
    ("Asin", |a| unary(a, "Asin", f64::asin)),
    ("Acos", |a| unary(a, "Acos", f64::acos)),
    ("Atan", |a| unary(a, "Atan", f64::atan)),
    ("Atan2", |a| args::binary(a, "Atan2", f64::atan2)),
    ("Sinh", |a| unary(a, "Sinh", f64::sinh)),
    ("Cosh", |a| unary(a, "Cosh", f64::cosh)),
    ("Tanh", |a| unary(a, "Tanh", f64::tanh)),
    ("Asinh", |a| unary(a, "Asinh", f64::asinh)),
    ("Acosh", |a| unary(a, "Acosh", f64::acosh)),
    ("Atanh", |a| unary(a, "Atanh", f64::atanh)),
    ("Copysign", |a| args::binary(a, "Copysign", f64::copysign)),
    ("Dim", |a| args::binary(a, "Dim", dim)),
    ("Remainder", |a| args::binary(a, "Remainder", remainder)),
    ("Ldexp", ldexp_fn),
    ("Logb", |a| unary(a, "Logb", logb)),
    ("Ilogb", |a| {
        Ok(FactValue::Integer(i64::from(ilogb(num(a, 0, "Ilogb")?))))
    }),
    ("Signbit", |a| {
        Ok(FactValue::Boolean(num(a, 0, "Signbit")?.is_sign_negative()))
    }),
    ("IsNaN", |a| {
        Ok(FactValue::Boolean(num(a, 0, "IsNaN")?.is_nan()))
    }),
    ("IsInf", is_inf),
    ("NaN", |_| Ok(FactValue::Real(f64::NAN))),
    ("Float64bits", float64_bits),
    ("Float64frombits", float64_from_bits),
];

/// Positive difference `max(x − y, 0)`; NaN when the difference is NaN (as Go and Swift).
fn dim(x: f64, y: f64) -> f64 {
    let d = x - y;
    if d.is_nan() { f64::NAN } else { d.max(0.0) }
}

/// IEEE 754 remainder: `x − n·y` with `n` the integer nearest `x / y`, ties to even (fdlibm's algorithm).
pub(crate) fn remainder(x: f64, y: f64) -> f64 {
    if x.is_nan() || y.is_nan() || x.is_infinite() || y == 0.0 {
        return f64::NAN;
    }
    let p = y.abs();
    if p.is_infinite() {
        return x;
    }
    // Reduce to |r| < 2p first (exact), then fold into [-p/2, p/2].
    let mut r = if p < f64::MAX / 2.0 { x % (2.0 * p) } else { x };
    r = r.abs();
    if p < 2.0 * f64::MIN_POSITIVE {
        if r + r > p {
            r -= p;
            if r + r >= p {
                r -= p;
            }
        }
    } else {
        let half = 0.5 * p;
        if r > half {
            r -= p;
            if r >= half {
                r -= p;
            }
        }
    }
    if x.is_sign_negative() { -r } else { r }
}

/// `x · 2^exp` without double rounding in the subnormal range (musl's `scalbn`).
pub(crate) fn ldexp(x: f64, exp: i64) -> f64 {
    let two_pow = |e: i64| f64::from_bits(u64::try_from(0x3ff + e).unwrap_or(0) << 52);
    let (mut y, mut n) = (x, exp.clamp(-3000, 3000));
    if n > 1023 {
        y *= two_pow(1023);
        n -= 1023;
        if n > 1023 {
            y *= two_pow(1023);
            n = (n - 1023).min(1023);
        }
    } else if n < -1022 {
        // Scale by 2^-969 (= 2^-1022 · 2^53) so the final multiplication rounds only once.
        y *= two_pow(-969);
        n += 969;
        if n < -1022 {
            y *= two_pow(-969);
            n = (n + 969).max(-1022);
        }
    }
    y * two_pow(n)
}

fn ldexp_fn(a: &[FactValue]) -> Result<FactValue> {
    require(a, 2, "Ldexp", "2 numeric arguments: (frac, exp)")?;
    let frac = num(a, 0, "Ldexp")?;
    // Swift converts the exponent with `Int32(exp)`, which traps on NaN, infinities and |exp| ≥ 2^31.
    let exp = trunc_i64(num(a, 1, "Ldexp")?, "Ldexp")?;
    Ok(FactValue::Real(ldexp(frac, exp)))
}

/// Unbiased binary exponent of a finite non-zero `x` (subnormals included).
fn exponent(x: f64) -> i32 {
    let bits = x.to_bits();
    let biased = i32::try_from((bits >> 52) & 0x7ff).unwrap_or(0);
    if biased == 0 {
        let mantissa = bits & ((1 << 52) - 1);
        let top = 63 - i32::try_from(mantissa.leading_zeros()).unwrap_or(63);
        top - 1074
    } else {
        biased - 1023
    }
}

/// `logb(x)`: the binary exponent as a real; `-Inf` for zero, `+Inf` for infinities, NaN for NaN.
pub(crate) fn logb(x: f64) -> f64 {
    if x.is_nan() {
        x
    } else if x == 0.0 {
        f64::NEG_INFINITY
    } else if x.is_infinite() {
        f64::INFINITY
    } else {
        f64::from(exponent(x))
    }
}

/// `ilogb(x)` with Darwin's sentinels: `i32::MIN` for zero and NaN, `i32::MAX` for infinities.
pub(crate) fn ilogb(x: f64) -> i32 {
    if x.is_nan() || x == 0.0 {
        i32::MIN
    } else if x.is_infinite() {
        i32::MAX
    } else {
        exponent(x)
    }
}

/// `IsInf(f, sign)`: `sign > 0` tests +Inf, `< 0` tests -Inf, `0` either (sign truncated toward zero).
///
/// Swift truncates `sign` with `Int(sign)`, which traps on NaN and infinities; here an infinite sign
/// keeps its direction and NaN is an error.
fn is_inf(a: &[FactValue]) -> Result<FactValue> {
    require(a, 2, "IsInf", "2 numeric arguments: (f, sign)")?;
    let (f, sign) = (num(a, 0, "IsInf")?, num(a, 1, "IsInf")?);
    if sign.is_nan() {
        return Err(invalid("IsInf", "sign must not be NaN"));
    }
    let s = sign.trunc();
    Ok(FactValue::Boolean(
        f.is_infinite() && (s == 0.0 || (s > 0.0) == (f > 0.0)),
    ))
}

/// `Float64bits(x)`: the IEEE-754 bit pattern as a signed integer.
fn float64_bits(a: &[FactValue]) -> Result<FactValue> {
    let x = num(a, 0, "Float64bits")?;
    Ok(FactValue::Integer(i64::from_ne_bytes(
        x.to_bits().to_ne_bytes(),
    )))
}

/// `Float64frombits(bits)`: an integer's two's-complement bits, or a real holding a whole number in
/// `0 ..= 2^64 − 1`. Swift's `UInt64(r)` traps on negative, fractional-overflow, NaN and infinite reals.
fn float64_from_bits(a: &[FactValue]) -> Result<FactValue> {
    let bits = match a.first() {
        Some(FactValue::Integer(i)) => u64::from_ne_bytes(i.to_ne_bytes()),
        Some(FactValue::Real(r)) => real_to_u64(*r).ok_or_else(|| {
            invalid(
                "Float64frombits",
                format!("{r} is not a 64-bit bit pattern"),
            )
        })?,
        _ => {
            return Err(invalid(
                "Float64frombits",
                "expected an integer bit pattern",
            ));
        }
    };
    Ok(FactValue::Real(f64::from_bits(bits)))
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn real_to_u64(r: f64) -> Option<u64> {
    // 2^64 is exactly representable; every finite value in [0, 2^64) truncates into range.
    const LIMIT: f64 = 18_446_744_073_709_551_616.0;
    let t = r.trunc();
    (0.0..LIMIT).contains(&t).then_some(t as u64)
}
