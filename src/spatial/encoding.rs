// Copyright (c) 2026 the Sarita project authors

//! Spatial indexing encodings: Base32 `Geohash` and Bing Maps `QuadKey`.
//!
//! Delegates all encoding, bounds, and neighbor operations to
//! [`sarita_spatial::geometry::Geohash`] and [`sarita_spatial::geometry::BingQuadKey`].

use sarita_spatial::geometry::{BingQuadKey as SpatialQuadKey, Geohash as SpatialGeohash};

use super::geometry::Rect;
use crate::error::{Result, StreamError};

/// Encodes a latitude and longitude into a Base32 Geohash string.
#[must_use]
pub fn geohash_encode(latitude: f64, longitude: f64, precision: usize) -> String {
    SpatialGeohash::encode(latitude, longitude, precision)
}

/// Decodes the bounding box represented by the given Geohash string.
#[must_use]
pub fn geohash_bounds(hash: &str) -> Rect {
    SpatialGeohash::bounds(&hash.to_ascii_lowercase()).map_or_else(
        |_| Rect::new(-180.0, -90.0, 180.0, 90.0),
        |r| Rect::new(r.min_x(), r.min_y(), r.max_x(), r.max_y()),
    )
}

/// Computes the 8 surrounding neighbor Geohashes: `[N, NE, E, SE, S, SW, W, NW]`.
///
/// Includes polar reflection across $\pm 90^\circ$ latitude.
#[must_use]
pub fn geohash_neighbors(hash: &str) -> Vec<String> {
    SpatialGeohash::neighbors(&hash.to_ascii_lowercase())
        .map_or_else(|_| Vec::new(), |arr| arr.to_vec())
}

/// Encodes coordinate into Bing Maps `QuadKey` at the given level of detail (`1..=38`).
///
/// Includes precision clamp (`1..=38`) to prevent 64-bit shift overflow.
#[must_use]
pub fn quadkey_encode(latitude: f64, longitude: f64, level_of_detail: usize) -> String {
    SpatialQuadKey::encode(latitude, longitude, level_of_detail)
}

/// Decodes `QuadKey` string into tile XY coordinates and level of detail.
///
/// # Errors
///
/// Returns [`StreamError::EvaluationError`] if the `QuadKey` contains characters outside `0..=3`.
#[allow(clippy::cast_possible_wrap)]
pub fn quadkey_decode(quadkey: &str) -> Result<(i64, i64, usize)> {
    let (tx, ty, lod) = SpatialQuadKey::quadkey_to_tile_xy(quadkey)
        .map_err(|e| StreamError::EvaluationError(e.to_string()))?;
    Ok((tx as i64, ty as i64, lod))
}

/// Namespace struct for Geohash encoding and decoding utilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Geohash;

impl Geohash {
    /// Encodes coordinate to Geohash string.
    #[must_use]
    pub fn encode(latitude: f64, longitude: f64, precision: usize) -> String {
        geohash_encode(latitude, longitude, precision)
    }

    /// Decodes Geohash string to bounding box.
    #[must_use]
    pub fn bounds(hash: &str) -> Rect {
        geohash_bounds(hash)
    }

    /// Returns the 8 adjacent Geohash neighbors (`[N, NE, E, SE, S, SW, W, NW]`).
    ///
    /// # Errors
    /// Returns [`StreamError`] if the Geohash string is empty or contains invalid characters.
    pub fn neighbors(hash: &str) -> Result<Vec<String>> {
        SpatialGeohash::neighbors(&hash.to_ascii_lowercase())
            .map(|arr| arr.to_vec())
            .map_err(|e| StreamError::EvaluationError(e.to_string()))
    }
}

/// Namespace struct for Bing Maps `QuadKey` encoding and decoding utilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BingQuadKey;

impl BingQuadKey {
    /// Encodes coordinate to Bing Maps `QuadKey`.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn encode(latitude: f64, longitude: f64, level_of_detail: u32) -> String {
        quadkey_encode(latitude, longitude, level_of_detail as usize)
    }

    /// Decodes `QuadKey` string to tile XY coordinates and level of detail.
    ///
    /// # Errors
    /// Returns [`StreamError::EvaluationError`] if `QuadKey` is invalid.
    pub fn decode(quadkey: &str) -> Result<(i64, i64, usize)> {
        quadkey_decode(quadkey)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_geohash_encode_and_bounds() {
        let hash = geohash_encode(37.7749, -122.4194, 7);
        assert_eq!(hash, "9q8yyk8");
        let b = geohash_bounds(&hash);
        assert!(b.contains_point(&super::super::point::Point::new(-122.4194, 37.7749)));
    }

    #[test]
    fn test_geohash_neighbors_polar_reflection_ref_bug_011() {
        let north_pole_cell = geohash_encode(89.99, 10.0, 4);
        let neighbors = Geohash::neighbors(&north_pole_cell).expect("valid geohash");
        assert_eq!(neighbors.len(), 8);
        // North neighbor (index 0) reflects across the North Pole to lon - 180 = -170
        let north_bounds = geohash_bounds(&neighbors[0]);
        assert!(north_bounds.center().x < 0.0);
    }

    #[test]
    fn test_quadkey_roundtrip() {
        let qk = quadkey_encode(37.7749, -122.4194, 12);
        assert_eq!(qk.len(), 12);
        let (tx, ty, lod) = quadkey_decode(&qk).unwrap();
        assert_eq!(lod, 12);
        assert!(tx > 0 && ty > 0);
    }
}
