// Copyright (c) 2026 the Sarita project authors

//! Extended statistical, regression, wavelet, and linear algebra GRL built-in functions
//! backed by [`sarita_math`].

use sarita_math::distributions::special::ln_gamma;
use sarita_math::{
    ContinuousDistribution, ExponentialDistribution, Matrix, NormalDistribution, cond, modwt,
    ols_fit, rank,
};

use crate::error::{Result, StreamError};
use crate::functions::args::BuiltinEntry;
use crate::model::fact_value::FactValue;

/// Statistical, regression, wavelet and linear-algebra built-ins by GRL name.
pub(crate) const FUNCTIONS: &[BuiltinEntry] = &[
    ("NormalPDF", normal_pdf),
    ("NormalCDF", normal_cdf),
    ("NormalQuantile", normal_quantile),
    ("PoissonPMF", poisson_pmf),
    ("ExponentialPDF", exponential_pdf),
    ("LinearRegressionR2", linear_regression_r2),
    ("LinearRegressionSlope", linear_regression_slope),
    ("WaveletEnergy", wavelet_energy),
    ("MatrixRank", matrix_rank),
    ("MatrixConditionNumber", matrix_condition_number),
];

fn arg_f64(args: &[FactValue], idx: usize, fn_name: &str) -> Result<f64> {
    args.get(idx).and_then(FactValue::as_f64).ok_or_else(|| {
        StreamError::EvaluationError(format!("{fn_name}: arg #{idx} must be a number"))
    })
}

fn opt_f64(args: &[FactValue], idx: usize, default: f64) -> f64 {
    args.get(idx).and_then(FactValue::as_f64).unwrap_or(default)
}

fn arg_f64_vec(args: &[FactValue], idx: usize, fn_name: &str) -> Result<Vec<f64>> {
    let Some(FactValue::Array(arr)) = args.get(idx) else {
        return Err(StreamError::EvaluationError(format!(
            "{fn_name}: arg #{idx} must be an array"
        )));
    };
    arr.iter()
        .enumerate()
        .map(|(i, v)| {
            v.as_f64().ok_or_else(|| {
                StreamError::EvaluationError(format!(
                    "{fn_name}: array element #{i} in arg #{idx} must be a number"
                ))
            })
        })
        .collect()
}

fn arg_matrix(args: &[FactValue], idx: usize, fn_name: &str) -> Result<Matrix> {
    let Some(FactValue::Array(rows_val)) = args.get(idx) else {
        return Err(StreamError::EvaluationError(format!(
            "{fn_name}: arg #{idx} must be a 2D array"
        )));
    };
    if rows_val.is_empty() {
        return Err(StreamError::EvaluationError(format!(
            "{fn_name}: matrix cannot be empty"
        )));
    }
    let mut rows = 0_usize;
    let mut cols = 0_usize;
    let mut flat = Vec::new();
    for (r_idx, row_val) in rows_val.iter().enumerate() {
        let FactValue::Array(row_arr) = row_val else {
            return Err(StreamError::EvaluationError(format!(
                "{fn_name}: matrix row #{r_idx} must be an array"
            )));
        };
        if r_idx == 0 {
            cols = row_arr.len();
            if cols == 0 {
                return Err(StreamError::EvaluationError(format!(
                    "{fn_name}: matrix columns cannot be empty"
                )));
            }
        } else if row_arr.len() != cols {
            return Err(StreamError::EvaluationError(format!(
                "{fn_name}: ragged matrix row #{r_idx}"
            )));
        }
        for (c_idx, cell) in row_arr.iter().enumerate() {
            let num = cell.as_f64().ok_or_else(|| {
                StreamError::EvaluationError(format!(
                    "{fn_name}: matrix cell ({r_idx}, {c_idx}) must be a number"
                ))
            })?;
            flat.push(num);
        }
        rows += 1;
    }
    Ok(Matrix::new(rows, cols, flat))
}

/// Evaluates the Normal distribution probability density function `NormalPDF(x, [mean, std_dev])`.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if arguments are invalid or `std_dev <= 0`.
pub fn normal_pdf(args: &[FactValue]) -> Result<FactValue> {
    let x = arg_f64(args, 0, "NormalPDF")?;
    let mean = opt_f64(args, 1, 0.0);
    let std_dev = opt_f64(args, 2, 1.0);
    let dist = NormalDistribution::new(mean, std_dev).ok_or_else(|| {
        StreamError::EvaluationError("NormalPDF: std_dev must be positive and finite".into())
    })?;
    Ok(FactValue::Real(dist.pdf(x)))
}

/// Evaluates the Normal distribution cumulative distribution function `NormalCDF(x, [mean, std_dev])`.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if arguments are invalid or `std_dev <= 0`.
pub fn normal_cdf(args: &[FactValue]) -> Result<FactValue> {
    let x = arg_f64(args, 0, "NormalCDF")?;
    let mean = opt_f64(args, 1, 0.0);
    let std_dev = opt_f64(args, 2, 1.0);
    let dist = NormalDistribution::new(mean, std_dev).ok_or_else(|| {
        StreamError::EvaluationError("NormalCDF: std_dev must be positive and finite".into())
    })?;
    Ok(FactValue::Real(dist.cdf(x)))
}

/// Evaluates the Normal distribution inverse CDF (quantile) `NormalQuantile(p, [mean, std_dev])`.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if arguments are invalid or `p` is outside `(0, 1)`.
pub fn normal_quantile(args: &[FactValue]) -> Result<FactValue> {
    let p = arg_f64(args, 0, "NormalQuantile")?;
    let mean = opt_f64(args, 1, 0.0);
    let std_dev = opt_f64(args, 2, 1.0);
    let dist = NormalDistribution::new(mean, std_dev).ok_or_else(|| {
        StreamError::EvaluationError("NormalQuantile: std_dev must be positive and finite".into())
    })?;
    let q = dist
        .quantile(p)
        .map_err(|e| StreamError::EvaluationError(format!("NormalQuantile: {e}")))?;
    Ok(FactValue::Real(q))
}

/// Evaluates the Poisson probability mass function `PoissonPMF(k, lambda)`.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if arguments are invalid or `lambda <= 0`.
pub fn poisson_pmf(args: &[FactValue]) -> Result<FactValue> {
    let k_raw = arg_f64(args, 0, "PoissonPMF")?;
    let lambda = arg_f64(args, 1, "PoissonPMF")?;
    if lambda <= 0.0 || !lambda.is_finite() {
        return Err(StreamError::EvaluationError(
            "PoissonPMF: lambda must be positive and finite".into(),
        ));
    }
    if k_raw < 0.0 || !k_raw.is_finite() {
        return Ok(FactValue::Real(0.0));
    }
    let k = k_raw.floor();
    let ln_p = k * lambda.ln() - lambda - ln_gamma(k + 1.0);
    Ok(FactValue::Real(ln_p.exp()))
}

/// Evaluates the Exponential distribution probability density function `ExponentialPDF(x, rate)`.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if arguments are invalid or `rate <= 0`.
pub fn exponential_pdf(args: &[FactValue]) -> Result<FactValue> {
    let x = arg_f64(args, 0, "ExponentialPDF")?;
    let rate = arg_f64(args, 1, "ExponentialPDF")?;
    let dist = ExponentialDistribution::new(rate).ok_or_else(|| {
        StreamError::EvaluationError("ExponentialPDF: rate must be positive and finite".into())
    })?;
    Ok(FactValue::Real(dist.pdf(x)))
}

fn fit_simple_ols(args: &[FactValue], fn_name: &str) -> Result<sarita_math::OLSResult> {
    let x = arg_f64_vec(args, 0, fn_name)?;
    let y = arg_f64_vec(args, 1, fn_name)?;
    if x.len() != y.len() || x.len() < 2 {
        return Err(StreamError::EvaluationError(format!(
            "{fn_name}: x and y arrays must have equal length >= 2"
        )));
    }
    let mut design_data = Vec::with_capacity(x.len() * 2);
    for &xi in &x {
        design_data.push(1.0);
        design_data.push(xi);
    }
    let design = Matrix::new(x.len(), 2, design_data);
    ols_fit(&design, &y).map_err(|e| StreamError::EvaluationError(format!("{fn_name}: {e}")))
}

/// Computes the coefficient of determination ($R^2$) of a simple linear regression `LinearRegressionR2(x_array, y_array)`.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if input arrays are invalid or singular.
pub fn linear_regression_r2(args: &[FactValue]) -> Result<FactValue> {
    let res = fit_simple_ols(args, "LinearRegressionR2")?;
    Ok(FactValue::Real(res.r_squared))
}

/// Computes the slope (`beta_1`) of a simple linear regression `LinearRegressionSlope(x_array, y_array)`.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if input arrays are invalid or singular.
pub fn linear_regression_slope(args: &[FactValue]) -> Result<FactValue> {
    let res = fit_simple_ols(args, "LinearRegressionSlope")?;
    let slope = res.coefficients.get(1).copied().unwrap_or(0.0);
    Ok(FactValue::Real(slope))
}

/// Computes the Haar MODWT wavelet detail energy `WaveletEnergy(signal_array, level)`.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if `signal_array` is empty or `level < 1`.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn wavelet_energy(args: &[FactValue]) -> Result<FactValue> {
    let signal = arg_f64_vec(args, 0, "WaveletEnergy")?;
    let level = arg_f64(args, 1, "WaveletEnergy")?.max(1.0) as usize;
    let coeffs = modwt(&signal, level)
        .map_err(|e| StreamError::EvaluationError(format!("WaveletEnergy: {e}")))?;
    let detail_energy: f64 = coeffs
        .get(level.saturating_sub(1))
        .map_or(0.0, |w| w.iter().map(|v| v * v).sum());
    Ok(FactValue::Real(detail_energy))
}

/// Computes the numerical rank of a 2D matrix `MatrixRank(matrix_2d_array, [tol])`.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if the matrix is malformed or SVD fails.
#[allow(clippy::cast_possible_wrap)]
pub fn matrix_rank(args: &[FactValue]) -> Result<FactValue> {
    let mat = arg_matrix(args, 0, "MatrixRank")?;
    let tol = opt_f64(args, 1, 1e-10);
    let r =
        rank(&mat, tol).map_err(|e| StreamError::EvaluationError(format!("MatrixRank: {e}")))?;
    Ok(FactValue::Integer(r as i64))
}

/// Computes the 2-norm condition number of a 2D matrix `MatrixConditionNumber(matrix_2d_array)`.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if the matrix is malformed or SVD fails.
pub fn matrix_condition_number(args: &[FactValue]) -> Result<FactValue> {
    let mat = arg_matrix(args, 0, "MatrixConditionNumber")?;
    let c = cond(&mat)
        .map_err(|e| StreamError::EvaluationError(format!("MatrixConditionNumber: {e}")))?;
    Ok(FactValue::Real(c))
}
