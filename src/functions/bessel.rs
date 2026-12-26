// Copyright (c) 2026 the Sarita project authors
//
// `ratio_above` and `backward` compute `Jn(x)` for 1 ≤ |x| ≤ n from the formulas of the NIST Digital Library of
// Mathematical Functions (https://dlmf.nist.gov): 10.6.1 for the recurrence, 10.74(iv) and 3.6 for its stable
// direction and its start.

//! Bessel functions of the first kind, `J0`, `J1` and `Jn`, in safe Rust.
//!
//! `J0` and `J1` use the periodic integral `Jn(x) = 1/(2π) ∫ cos(nθ − x sin θ) dθ` with the trapezoidal rule
//! (exponentially convergent for a periodic integrand) up to |x| = 50, and Hankel's asymptotic expansion
//! beyond. Higher orders use forward recurrence when |x| > n, backward recurrence scaled to `J0` and `J1` when
//! 1 ≤ |x| ≤ n, and the power series when |x| < 1.

use std::f64::consts::{FRAC_PI_4, PI};

/// Largest order `Jn` accepts; the recurrences take O(n) steps.
pub(crate) const MAX_ORDER: i64 = 1_000_000;

const QUADRATURE_LIMIT: f64 = 50.0;
const QUADRATURE_POINTS: u32 = 192;

/// `J0(x)`.
pub(crate) fn j0(x: f64) -> f64 {
    order_0_or_1(false, x)
}

/// `J1(x)`.
pub(crate) fn j1(x: f64) -> f64 {
    order_0_or_1(true, x)
}

fn order_0_or_1(one: bool, x: f64) -> f64 {
    if x.is_nan() {
        return x;
    }
    let ax = x.abs();
    let value = if ax.is_infinite() {
        0.0
    } else if ax <= QUADRATURE_LIMIT {
        quadrature(if one { 1.0 } else { 0.0 }, ax)
    } else {
        hankel(if one { 1.0 } else { 0.0 }, ax)
    };
    // J0 is even, J1 is odd.
    if one && x < 0.0 { -value } else { value }
}

fn quadrature(n: f64, x: f64) -> f64 {
    let step = 2.0 * PI / f64::from(QUADRATURE_POINTS);
    let sum: f64 = (0..QUADRATURE_POINTS)
        .map(|k| {
            let theta = step * f64::from(k);
            (n * theta - x * theta.sin()).cos()
        })
        .sum();
    sum / f64::from(QUADRATURE_POINTS)
}

/// Hankel's expansion `sqrt(2/(πx)) (P cos χ − Q sin χ)`, `χ = x − (n/2 + 1/4)π`, for large `x`.
fn hankel(n: f64, x: f64) -> f64 {
    let mu = 4.0 * n * n;
    let (mut p, mut q) = (0.0, 0.0);
    let mut term = 1.0;
    for k in 0..40_u32 {
        let kf = f64::from(k);
        if k > 0 {
            let odd = 2.0 * kf - 1.0;
            term *= (mu - odd * odd) / (kf * 8.0 * x);
        }
        match k % 4 {
            0 => p += term,
            1 => q += term,
            2 => p -= term,
            _ => q -= term,
        }
        if term.abs() < 1e-17 {
            break;
        }
    }
    // cos(x − φ) and sin(x − φ) from cos x and sin x, so a huge x keeps its own argument reduction.
    let phase = (n / 2.0) * PI + FRAC_PI_4;
    let (sx, cx) = x.sin_cos();
    let (sp, cp) = phase.sin_cos();
    let cos_chi = cx * cp + sx * sp;
    let sin_chi = sx * cp - cx * sp;
    (2.0 / (PI * x)).sqrt() * (p * cos_chi - q * sin_chi)
}

/// `Jn(n, x)` for integer `n`; `None` when |n| exceeds [`MAX_ORDER`].
pub(crate) fn jn(n: i64, x: f64) -> Option<f64> {
    if n.unsigned_abs() > MAX_ORDER.unsigned_abs() {
        return None;
    }
    // J(−n, x) = (−1)^n J(n, x) and J(n, −x) = (−1)^n J(n, x).
    let odd = n % 2 != 0;
    let flip = odd && ((n < 0) != (x < 0.0));
    let order = u32::try_from(n.unsigned_abs()).ok()?;
    let ax = x.abs();
    let value = match order {
        0 => j0(ax),
        1 => j1(ax),
        _ if x.is_nan() => x,
        _ if ax == 0.0 || ax.is_infinite() => 0.0,
        _ if ax > f64::from(order) => forward(order, ax),
        _ if ax >= 1.0 => backward(order, ax),
        _ => series(order, ax),
    };
    Some(if flip { -value } else { value })
}

fn forward(n: u32, x: f64) -> f64 {
    let (mut prev, mut cur) = (j0(x), j1(x));
    for k in 1..n {
        let next = 2.0 * f64::from(k) / x * cur - prev;
        prev = cur;
        cur = next;
    }
    cur
}

/// `J(n+1, x) / J(n, x)` for `1 ≤ x ≤ n`, as a sum of positive terms, so without cancellation.
///
/// Let `y` solve the recurrence `y_{k+1} = (2k/x) y_k − y_{k−1}` (DLMF 10.6.1) from `y_n = 0`, `y_{n+1} = 1`. Then
/// `J_k y_{k+1} − J_{k+1} y_k` does not depend on `k` and is `J_n`, hence
/// `J_k/y_k − J_{k+1}/y_{k+1} = J_n / (y_k y_{k+1})`. As `J_k/y_k → 0`, summing over all `k > n` gives
/// `J_{n+1}/J_n = Σ_{k>n} 1/(y_k y_{k+1})`. This is the idea of DLMF 3.6(v): it needs no guess of an order to start
/// from. Because `2k/x > 2`, `y` grows; about `8 n^{1/3}` terms reach full precision at `x = n`, fewer below.
fn ratio_above(n: u32, x: f64) -> f64 {
    let mut order = f64::from(n) + 1.0;
    let (mut below, mut here) = (0.0, 1.0);
    let mut sum = 0.0;
    loop {
        let above = 2.0 * order / x * here - below;
        let term = 1.0 / (here * above);
        sum += term;
        if term <= f64::EPSILON / 2.0 * sum {
            return sum;
        }
        (below, here) = (here, above);
        order += 1.0;
    }
}

/// `Jn(x)` for whole `n ≥ 2` and `1 ≤ x ≤ n`: the recurrence 10.6.1 downwards, the stable direction (DLMF 10.74(iv)).
///
/// It starts from the values 1 and [`ratio_above`] in place of `J_n` and `J_{n+1}`, and so ends at `c J_0` and
/// `c J_1` with one unknown factor `c`; `1/c` is the value sought. Both ends give it, weighted by their squares,
/// because `J_0` and `J_1` are never small together. The values are scaled down when they get large; `Jn(x)` itself may be
/// too small for an `f64` and is then 0. The relative error is a few units of the 16th digit for small orders and
/// grows with the number of steps: 1e-13 at `n = 1000`, 1e-11 at `n = 1 000 000`.
fn backward(n: u32, x: f64) -> f64 {
    let large = 2.0_f64.powi(500);
    let (mut above, mut here) = (ratio_above(n, x), 1.0);
    let mut scalings = 0_u32;
    for k in (1..=n).rev() {
        let below = 2.0 * f64::from(k) / x * here - above;
        (above, here) = (here, below);
        if here.abs() > large {
            above /= large;
            here /= large;
            scalings += 1;
        }
    }
    let mut value = (here * j0(x) + above * j1(x)) / (here * here + above * above);
    for _ in 0..scalings {
        value /= large;
        if value == 0.0 {
            break;
        }
    }
    value
}

/// Power series `(x/2)^n / n! · Σ (−x²/4)^k / (k! (n+1)…(n+k))`, for |x| < 1 (terms shrink at least 12-fold).
fn series(n: u32, x: f64) -> f64 {
    let half = x / 2.0;
    let mut lead = 1.0;
    for k in 1..=n {
        lead *= half / f64::from(k);
        if lead == 0.0 {
            return 0.0;
        }
    }
    let q = -half * half;
    let (mut term, mut sum) = (1.0, 1.0);
    for k in 1..30_u32 {
        term *= q / (f64::from(k) * f64::from(n + k));
        sum += term;
        if term.abs() < 1e-17 * sum.abs() {
            break;
        }
    }
    lead * sum
}

#[cfg(test)]
mod tests;
