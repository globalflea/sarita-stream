// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.
//
// Derived from the Go standard library, src/math/erfinv.go (https://github.com/golang/go),
// Copyright 2017 The Go Authors, BSD-3-Clause (LICENSES/go.txt).
// Changed: translated to Rust (by way of Swift); the polynomials are evaluated in a loop.

//! Special functions (`Erf`, `Erfc`, `Erfinv`, `Erfcinv`, `Gamma`, Bessel `J0`, `J1`, `Jn`) for GRL expressions.

use sarita_math::distributions::special::{erf, erfc, tgamma};

use crate::error::Result;
use crate::functions::args::{BuiltinEntry, invalid, num, require, trunc_i64, unary};
use crate::functions::bessel;
use crate::model::fact_value::FactValue;

/// Special-function built-ins by GRL name.
pub(crate) const FUNCTIONS: &[BuiltinEntry] = &[
    ("Erf", |a| unary(a, "Erf", erf)),
    ("Erfc", |a| unary(a, "Erfc", erfc)),
    ("Erfinv", |a| unary(a, "Erfinv", erfinv)),
    ("Erfcinv", |a| unary(a, "Erfcinv", |x| erfinv(1.0 - x))),
    ("Gamma", |a| unary(a, "Gamma", gamma)),
    ("J0", |a| unary(a, "J0", bessel::j0)),
    ("J1", |a| unary(a, "J1", bessel::j1)),
    ("Jn", jn_fn),
];

/// `Γ(x)`, with C's `tgamma` values at zero (`±Inf`) that the Math crate leaves as NaN.
fn gamma(x: f64) -> f64 {
    if x == 0.0 {
        f64::INFINITY.copysign(x)
    } else {
        tgamma(x)
    }
}

/// `Jn(n, x)`: Bessel function of the first kind of integer order `n` (truncated toward zero).
///
/// Swift converts `n` with `Int32(n)`, which traps on NaN, infinities and |n| ≥ 2^31; here those are
/// errors, as is an order beyond [`bessel::MAX_ORDER`] (the recurrence costs O(n)).
fn jn_fn(a: &[FactValue]) -> Result<FactValue> {
    require(a, 2, "Jn", "2 numeric arguments: (n, x)")?;
    let n = trunc_i64(num(a, 0, "Jn")?, "Jn")?;
    let x = num(a, 1, "Jn")?;
    bessel::jn(n, x).map(FactValue::Real).ok_or_else(|| {
        invalid(
            "Jn",
            format!("order {n} is out of range (|n| ≤ {})", bessel::MAX_ORDER),
        )
    })
}

// Rational-approximation coefficients of Go's `math.Erfinv` (Wichura, AS241), copied digit for digit
// from the Swift reference.
#[allow(clippy::excessive_precision, clippy::unreadable_literal)]
const A: [f64; 8] = [
    1.1975323115670912564578e0,
    4.7072688112383978012285e1,
    6.9706266534389598238465e2,
    4.8548868893843886794648e3,
    1.6235862515167575384252e4,
    2.3782041382114385731252e4,
    1.1819493347062294404278e4,
    8.8709406962545514830200e2,
];
#[allow(clippy::excessive_precision, clippy::unreadable_literal)]
const B: [f64; 8] = [
    1.0000000000000000000e0,
    4.2313330701600911252e1,
    6.8718700749205790830e2,
    5.3941960214247511077e3,
    2.1213794301586595867e4,
    3.9307895800092710610e4,
    2.8729085735721942674e4,
    5.2264952788528545610e3,
];
#[allow(clippy::excessive_precision, clippy::unreadable_literal)]
const C: [f64; 8] = [
    1.42343711074968357734e0,
    4.63033784615654529590e0,
    5.76949722146069140550e0,
    3.64784832476320460504e0,
    1.27045825245236838258e0,
    2.41780725177450611770e-1,
    2.27238449892691845833e-2,
    7.74545014278341407640e-4,
];
// D[0] and F[0] are √2 to 25 digits, as written in Go's source.
#[allow(
    clippy::excessive_precision,
    clippy::unreadable_literal,
    clippy::approx_constant
)]
const D: [f64; 8] = [
    1.4142135623730950488016887e0,
    2.9036514445419946173133295e0,
    2.3707661626024532365971225e0,
    9.7547832001787427186894837e-1,
    2.0945065210512749128288442e-1,
    2.1494160384252876777097297e-2,
    7.7441459065157709165577218e-4,
    1.4859850019840355905497876e-9,
];
#[allow(clippy::excessive_precision, clippy::unreadable_literal)]
const E: [f64; 8] = [
    6.65790464350110377720e0,
    5.46378491116411436990e0,
    1.78482653991729133580e0,
    2.96560571828504891230e-1,
    2.65321895265761230930e-2,
    1.24266094738807843860e-3,
    2.71155556874348757815e-5,
    2.01033439929228813265e-7,
];
#[allow(
    clippy::excessive_precision,
    clippy::unreadable_literal,
    clippy::approx_constant
)]
const F: [f64; 8] = [
    1.414213562373095048801689e0,
    8.482908416595164588112026e-1,
    1.936480946950659106176712e-1,
    2.103693768272068968719679e-2,
    1.112800997078859844711555e-3,
    2.611088405080593625138020e-5,
    2.010321207683943062279931e-7,
    2.891024605872965461538222e-15,
];

/// Evaluates `c[0] + c[1]·r + … + c[7]·r⁷` by Horner's rule.
fn poly(c: &[f64; 8], r: f64) -> f64 {
    c.iter().rev().fold(0.0, |acc, &k| acc * r + k)
}

/// Inverse error function (Go's `math.Erfinv`): NaN outside [-1, 1], `±Inf` at `±1`.
pub(crate) fn erfinv(x: f64) -> f64 {
    if x.is_nan() || !(-1.0..=1.0).contains(&x) {
        return f64::NAN;
    }
    let ax = x.abs();
    // Within [-1, 1] after the check above, so `ax >= 1.0` means exactly ±1.
    if ax >= 1.0 {
        return f64::INFINITY.copysign(x);
    }
    let ans = if ax <= 0.85 {
        let r = 0.180_625 - 0.25 * ax * ax;
        ax * poly(&A, r) / poly(&B, r)
    } else {
        let r = (std::f64::consts::LN_2 - (1.0 - ax).ln()).sqrt();
        if r <= 5.0 {
            poly(&C, r - 1.6) / poly(&D, r - 1.6)
        } else {
            poly(&E, r - 5.0) / poly(&F, r - 5.0)
        }
    };
    ans.copysign(x)
}
