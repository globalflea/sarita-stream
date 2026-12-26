// Copyright (c) 2026 the Sarita project authors

//! Accuracy of `Jn` against values and identities that do not come from this crate.

use super::*;

fn value(n: i64, x: f64) -> f64 {
    jn(n, x).expect("the order is in range")
}

/// Values of mpmath (`besselj`, 60 digits; the orders from 1000 by backward recurrence in 30 digits). The tolerance
/// is relative and follows the number of steps; the smallest value is near the smallest normal `f64`.
#[test]
#[allow(clippy::excessive_precision)]
fn backward_recurrence_gives_reference_values() {
    for (n, x, want, tolerance) in [
        (2, 1.0, 0.114_903_484_931_900_48, 1e-14),
        (2, 2.0, 0.352_834_028_615_637_72, 1e-14),
        (3, 2.5, 0.216_600_391_039_113_52, 1e-14),
        (10, 1.0, 2.630_615_123_687_453_2e-10, 1e-14),
        (10, 5.0, 0.001_467_802_647_310_474_1, 1e-14),
        (10, 10.0, 0.207_486_106_633_358_86, 1e-14),
        (20, 20.0, 0.164_747_773_775_326_53, 1e-14),
        (50, 50.0, 0.121_409_021_897_615_06, 2e-14),
        (100, 1.0, 8.431_828_789_626_708_5e-189, 2e-14),
        (100, 2.0, 1.060_953_112_439_172_5e-158, 2e-14),
        (100, 5.0, 6.267_789_395_541_876_1e-119, 2e-14),
        (100, 10.0, 6.597_316_064_155_381e-89, 2e-14),
        (100, 50.0, 1.115_927_369_083_809_3e-21, 2e-14),
        (100, 100.0, 0.096_366_673_295_861_56, 2e-14),
        (150, 1.0, 1.224_301_002_086_106_9e-308, 1e-13),
        (1000, 900.0, 5.084_110_085_041_299_8e-16, 1e-13),
        (1000, 1000.0, 0.044_730_672_947_964_041, 1e-13),
        (100_000, 99_990.0, 0.007_759_011_549_171_732_2, 1e-11),
        (100_000, 100_000.0, 0.009_636_944_011_337_862_3, 1e-11),
        (MAX_ORDER, 999_000.0, 2.092_770_939_454_905_6e-16, 1e-10),
        (MAX_ORDER, 1_000_000.0, 0.004_473_073_183_377_774_3, 1e-10),
    ] {
        let error = ((value(n, x) - want) / want).abs();
        assert!(
            error <= tolerance,
            "J{n}({x}) = {:e}, relative error {error:e}",
            value(n, x)
        );
    }
}

#[test]
fn values_below_the_range_of_f64_are_zero() {
    for (n, x) in [(1000, 1.0), (MAX_ORDER, 1.0), (MAX_ORDER, 1000.0)] {
        assert_eq!(value(n, x).to_bits(), 0.0_f64.to_bits(), "J{n}({x})");
    }
}

/// `J_n(x) = 1/π ∫₀^π cos(x sin θ − nθ) dθ` (DLMF 10.9.2) by the trapezoidal rule. The error is absolute.
#[test]
fn agrees_with_the_integral() {
    for (n, x) in [
        (2_u32, 1.5),
        (7, 6.9),
        (25, 13.0),
        (64, 60.0),
        (300, 299.0),
        (2000, 1990.0),
    ] {
        let points = 4 * n + 200;
        let step = PI / f64::from(points);
        let inner: f64 = (1..points)
            .map(|k| {
                let theta = step * f64::from(k);
                (x * theta.sin() - f64::from(n) * theta).cos()
            })
            .sum();
        let ends = f64::midpoint(1.0, if n % 2 == 0 { 1.0 } else { -1.0 });
        let integral = (inner + ends) / f64::from(points);
        let got = value(i64::from(n), x);
        assert!(
            (got - integral).abs() < 1e-12,
            "J{n}({x}) = {got}, integral {integral}"
        );
    }
}

/// `J_{n−1}(x) + J_{n+1}(x) = (2n/x) J_n(x)` (DLMF 10.6.1) at `x = n − 1`, `n` and `n + 1`, where the three orders
/// use different methods, and `x` just above and below 1, where backward recurrence meets the power series.
#[test]
fn the_methods_meet() {
    for n in [2_i64, 3, 10, 51, 400] {
        #[allow(clippy::cast_precision_loss)]
        let order = n as f64;
        for x in [order - 1.0, order, order + 1.0, order + 1e-9] {
            let left = value(n - 1, x) + value(n + 1, x);
            let right = 2.0 * order / x * value(n, x);
            assert!(
                (left - right).abs() < 1e-13,
                "n = {n}, x = {x}: {left} and {right}"
            );
        }
        let (series, recurrence) = (value(n, 1.0 - f64::EPSILON), value(n, 1.0));
        let error = ((series - recurrence) / recurrence).abs();
        assert!(
            error < 1e-12 || recurrence == 0.0,
            "n = {n} at 1: {error:e}"
        );
    }
}

/// `J₀ + 2 Σ J_{2k} = 1` (DLMF 10.12.4) and `J₀² + 2 Σ J_k² = 1` (10.23.3).
#[test]
fn sums_over_the_orders_are_one() {
    for x in [
        1.0,
        2.404_825_557_695_773,
        3.831_705_970_207_512,
        20.0,
        75.0,
    ] {
        let (mut even, mut squares) = (value(0, x), value(0, x).powi(2));
        for n in 1..=200 {
            squares += 2.0 * value(n, x).powi(2);
            if n % 2 == 0 {
                even += 2.0 * value(n, x);
            }
        }
        assert!((even - 1.0).abs() < 1e-13, "x = {x}: {even}");
        assert!((squares - 1.0).abs() < 1e-13, "x = {x}: {squares}");
    }
}

/// `J_n(−x) = J_{−n}(x) = (−1)^n J_n(x)` (DLMF 10.4.1, 10.11.1), and the arguments that no method is called for.
#[test]
fn signs_and_edges() {
    for (n, sign) in [(4, 1.0), (5, -1.0)] {
        let plain = value(n, 3.0);
        assert!((value(n, -3.0) - sign * plain).abs() < 1e-300);
        assert!((value(-n, 3.0) - sign * plain).abs() < 1e-300);
        assert!((value(-n, -3.0) - plain).abs() < 1e-300);
        assert!(value(n, 0.0).abs() < 1e-300 && value(n, f64::INFINITY).abs() < 1e-300);
        assert!(value(n, f64::NAN).is_nan());
    }
    assert_eq!(jn(MAX_ORDER + 1, 1.0), None);
}
