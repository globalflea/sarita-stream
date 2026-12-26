// Copyright (c) 2026 the Sarita project authors

//! Built-in spatial encoding functions: `Geohash` and Bing Maps `QuadKey`.

use super::encoding::{BingQuadKey, Geohash};
use crate::error::{Result, StreamError};
use crate::model::fact_value::FactValue;

fn arg_f64(args: &[FactValue], idx: usize, fn_name: &str) -> Result<f64> {
    args.get(idx).and_then(FactValue::as_f64).ok_or_else(|| {
        StreamError::EvaluationError(format!("{fn_name}: arg #{idx} must be a number"))
    })
}

fn arg_str<'a>(args: &'a [FactValue], idx: usize, fn_name: &str) -> Result<&'a str> {
    args.get(idx).and_then(FactValue::as_str).ok_or_else(|| {
        StreamError::EvaluationError(format!("{fn_name}: arg #{idx} must be a string"))
    })
}

/// Encodes coordinate to Geohash string.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if coordinate or precision arguments are invalid.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn geohash_encode(args: &[FactValue]) -> Result<FactValue> {
    let (lat, lon) = (
        arg_f64(args, 0, "GeohashEncode")?,
        arg_f64(args, 1, "GeohashEncode")?,
    );
    let prec = arg_f64(args, 2, "GeohashEncode")?.clamp(1.0, 12.0) as usize;
    Ok(FactValue::String(Geohash::encode(lat, lon, prec)))
}

/// Computes 8 surrounding Geohash neighbors.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if the input Geohash is malformed.
pub fn geohash_neighbors(args: &[FactValue]) -> Result<FactValue> {
    let hash = arg_str(args, 0, "GeohashNeighbors")?;
    let neighbors = Geohash::neighbors(hash)?;
    Ok(FactValue::Array(
        neighbors.into_iter().map(FactValue::String).collect(),
    ))
}

/// Encodes coordinate to Bing Maps `QuadKey` string.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if coordinate or level of detail arguments are invalid.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
pub fn quadkey_encode(args: &[FactValue]) -> Result<FactValue> {
    let (lat, lon) = (
        arg_f64(args, 0, "QuadKeyEncode")?,
        arg_f64(args, 1, "QuadKeyEncode")?,
    );
    let lod = arg_f64(args, 2, "QuadKeyEncode")?.clamp(1.0, 38.0) as u32;
    Ok(FactValue::String(BingQuadKey::encode(lat, lon, lod)))
}
