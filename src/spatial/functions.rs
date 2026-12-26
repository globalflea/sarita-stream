// Copyright (c) 2026 the Sarita project authors

//! Built-in GRL standard library spatial functions.

use std::collections::HashMap;
use std::sync::Arc;

use sarita_spatial::geometry::{SpatialPredicate, SpatialPredicateEvaluator};

use super::cache::SpatialCache;
use super::geodesic::haversine_distance;
use super::geofence::detect_transition;
use super::geometry::{Rect, SpatialGeometry};
use super::point::Point;
use crate::error::{Result, StreamError};
use crate::model::fact_value::FactValue;

pub use super::cartesian_ops::{
    cartesian_angle, cartesian_box_3d_contains, cartesian_box_3d_fence_transition,
    cartesian_box_contains, cartesian_box_fence_transition, cartesian_circle_contains,
    cartesian_circle_fence_transition, cartesian_contains, cartesian_distance,
    cartesian_distance_3d, cartesian_fence_transition, cartesian_fence_transition_3d,
    cartesian_line_distance, cartesian_point_at, cartesian_sphere_contains,
    cartesian_sphere_fence_transition, cartesian_within,
};
pub use super::encoding_ops::{geohash_encode, geohash_neighbors, quadkey_encode};
pub use super::geodesic_ops::{
    geo_bearing, geo_cross_track_distance, geo_destination, geo_distance, geo_distance_3d,
};

fn arg_f64(args: &[FactValue], idx: usize, fn_name: &str) -> Result<f64> {
    args.get(idx).and_then(FactValue::as_f64).ok_or_else(|| {
        StreamError::EvaluationError(format!("{fn_name}: arg #{idx} must be a number"))
    })
}

fn resolve_geom(val: &FactValue) -> Result<Arc<dyn SpatialGeometry>> {
    let s = val.as_str().ok_or_else(|| {
        StreamError::EvaluationError(
            "geometry argument must be a cache ID or GeoJSON string".into(),
        )
    })?;
    SpatialCache::shared()
        .get(s)
        .map_or_else(|| SpatialCache::parse_geojson(s), Ok)
}

fn point_obj(lat: f64, lon: f64) -> FactValue {
    let mut map = HashMap::new();
    map.insert("latitude".into(), FactValue::Real(lat));
    map.insert("longitude".into(), FactValue::Real(lon));
    FactValue::Object(map)
}

/// Evaluates if coordinate `(lat, lon)` is inside a cached or `GeoJSON` geometry.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if coordinate arguments are invalid or geometry cannot be resolved.
pub fn geo_within(args: &[FactValue]) -> Result<FactValue> {
    let (lat, lon) = (
        arg_f64(args, 0, "GeoWithin")?,
        arg_f64(args, 1, "GeoWithin")?,
    );
    let geom = resolve_geom(
        args.get(2)
            .ok_or_else(|| StreamError::EvaluationError("GeoWithin: missing geometry".into()))?,
    )?;
    Ok(FactValue::Boolean(
        geom.contains_point(&Point::new(lon, lat)),
    ))
}

/// Alias for `GeoWithin` with swapped argument order `(geom, lat, lon)`.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if coordinate arguments are invalid or geometry cannot be resolved.
pub fn geo_contains(args: &[FactValue]) -> Result<FactValue> {
    let geom =
        resolve_geom(args.first().ok_or_else(|| {
            StreamError::EvaluationError("GeoContains: missing geometry".into())
        })?)?;
    let (lat, lon) = (
        arg_f64(args, 1, "GeoContains")?,
        arg_f64(args, 2, "GeoContains")?,
    );
    Ok(FactValue::Boolean(
        geom.contains_point(&Point::new(lon, lat)),
    ))
}

/// Evaluates if coordinate is within radius meters of center coordinate.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if coordinates or radius are invalid numbers.
pub fn geo_circle_contains(args: &[FactValue]) -> Result<FactValue> {
    let (c_lat, c_lon) = (
        arg_f64(args, 0, "GeoCircleContains")?,
        arg_f64(args, 1, "GeoCircleContains")?,
    );
    let radius = arg_f64(args, 2, "GeoCircleContains")?;
    let (lat, lon) = (
        arg_f64(args, 3, "GeoCircleContains")?,
        arg_f64(args, 4, "GeoCircleContains")?,
    );
    let d = haversine_distance(&Point::new(c_lon, c_lat), &Point::new(lon, lat));
    Ok(FactValue::Boolean(d <= radius))
}

/// Evaluates if coordinate is within bounding box `[min_lat, min_lon, max_lat, max_lon]`.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if bounding coordinates or test coordinate are invalid numbers.
pub fn geo_bbox_contains(args: &[FactValue]) -> Result<FactValue> {
    let (min_lat, min_lon) = (
        arg_f64(args, 0, "GeoBBoxContains")?,
        arg_f64(args, 1, "GeoBBoxContains")?,
    );
    let (max_lat, max_lon) = (
        arg_f64(args, 2, "GeoBBoxContains")?,
        arg_f64(args, 3, "GeoBBoxContains")?,
    );
    let (lat, lon) = (
        arg_f64(args, 4, "GeoBBoxContains")?,
        arg_f64(args, 5, "GeoBBoxContains")?,
    );
    let rect = Rect::new(min_lon, min_lat, max_lon, max_lat);
    Ok(FactValue::Boolean(
        rect.contains_point(&Point::new(lon, lat)),
    ))
}

/// Evaluates if two geometries intersect or cross.
///
/// Uses true edge, vertex, and 3D volumetric intersection via [`SpatialGeometry::intersects_geometry`]
/// instead of a centroid-only approximation.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if either geometry cannot be resolved.
pub fn geo_intersects(args: &[FactValue]) -> Result<FactValue> {
    let g1 = resolve_geom(
        args.first()
            .ok_or_else(|| StreamError::EvaluationError("GeoIntersects: missing g1".into()))?,
    )?;
    let g2 = resolve_geom(
        args.get(1)
            .ok_or_else(|| StreamError::EvaluationError("GeoIntersects: missing g2".into()))?,
    )?;
    Ok(FactValue::Boolean(g1.intersects_geometry(g2.as_ref())))
}

/// Computes centroid of geometry.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if geometry cannot be resolved.
pub fn geo_centroid(args: &[FactValue]) -> Result<FactValue> {
    let geom = resolve_geom(
        args.first()
            .ok_or_else(|| StreamError::EvaluationError("GeoCentroid: missing geom".into()))?,
    )?;
    let c = geom.centroid();
    Ok(point_obj(c.latitude(), c.longitude()))
}

/// Computes true geodesic surface length or exterior ring perimeter in meters.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if geometry cannot be resolved.
pub fn geo_length(args: &[FactValue]) -> Result<FactValue> {
    let geom = resolve_geom(
        args.first()
            .ok_or_else(|| StreamError::EvaluationError("GeoLength: missing geom".into()))?,
    )?;
    Ok(FactValue::Real(geom.length_meters()))
}

/// Detects geofence transition state: `"enter"`, `"exit"`, `"inside"`, `"outside"`, `"cross"`.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if coordinates are invalid or geofence cannot be resolved.
pub fn geofence_detect_transition(args: &[FactValue]) -> Result<FactValue> {
    let (p_lat, p_lon) = (
        arg_f64(args, 0, "GeofenceDetect")?,
        arg_f64(args, 1, "GeofenceDetect")?,
    );
    let (c_lat, c_lon) = (
        arg_f64(args, 2, "GeofenceDetect")?,
        arg_f64(args, 3, "GeofenceDetect")?,
    );
    let geom =
        resolve_geom(args.get(4).ok_or_else(|| {
            StreamError::EvaluationError("GeofenceDetect: missing fence".into())
        })?)?;
    let tr = detect_transition(
        &Point::new(p_lon, p_lat),
        &Point::new(c_lon, c_lat),
        geom.as_ref(),
    );
    Ok(FactValue::String(tr.as_str().to_string()))
}

/// Evaluates a spatial predicate (`"WITHIN"` or `"INTERSECTS"`) between a subject and target geometry.
///
/// Supports both:
/// - 3 arguments: `(subjectGeoJSON, predicate, targetGeoJSON)`
/// - 4 arguments: `(subjectLon, subjectLat, predicate, targetGeoJSON)`
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if arguments cannot be resolved or the predicate is unknown.
pub fn evaluate_spatial_predicate(args: &[FactValue]) -> Result<FactValue> {
    let (subject, pred_str, target) = if args.len() >= 4 {
        let lon = arg_f64(args, 0, "EvaluateSpatialPredicate")?;
        let lat = arg_f64(args, 1, "EvaluateSpatialPredicate")?;
        let pred = args.get(2).and_then(FactValue::as_str).ok_or_else(|| {
            StreamError::EvaluationError(
                "EvaluateSpatialPredicate: predicate must be a string".into(),
            )
        })?;
        let target_geom = resolve_geom(args.get(3).ok_or_else(|| {
            StreamError::EvaluationError("EvaluateSpatialPredicate: missing target".into())
        })?)?;
        let subj: Arc<dyn SpatialGeometry> = Arc::new(Point::new(lon, lat));
        (subj, pred, target_geom)
    } else {
        let subj = resolve_geom(args.first().ok_or_else(|| {
            StreamError::EvaluationError("EvaluateSpatialPredicate: missing subject".into())
        })?)?;
        let pred = args.get(1).and_then(FactValue::as_str).ok_or_else(|| {
            StreamError::EvaluationError(
                "EvaluateSpatialPredicate: predicate must be a string".into(),
            )
        })?;
        let target_geom = resolve_geom(args.get(2).ok_or_else(|| {
            StreamError::EvaluationError("EvaluateSpatialPredicate: missing target".into())
        })?)?;
        (subj, pred, target_geom)
    };

    let matched = match pred_str.trim().to_ascii_uppercase().as_str() {
        "WITHIN" => SpatialPredicateEvaluator::evaluate(
            &subject.to_spatial_kind(),
            SpatialPredicate::Within,
            &target.to_spatial_kind(),
        ),
        "INTERSECTS" => subject.intersects_geometry(target.as_ref()),
        other => {
            return Err(StreamError::EvaluationError(format!(
                "EvaluateSpatialPredicate: unsupported predicate '{other}'"
            )));
        }
    };
    Ok(FactValue::Boolean(matched))
}
