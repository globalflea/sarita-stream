// Copyright (c) 2026 the Sarita project authors

//! Built-in geodesic standard library functions: distances, bearing, destination, cross-track.

use std::collections::HashMap;

use super::geodesic::{
    cross_track_distance, destination_point, haversine_distance, haversine_distance_3d,
    initial_bearing,
};
use super::point::Point;
use crate::error::{Result, StreamError};
use crate::model::fact_value::FactValue;

fn arg_f64(args: &[FactValue], idx: usize, fn_name: &str) -> Result<f64> {
    args.get(idx).and_then(FactValue::as_f64).ok_or_else(|| {
        StreamError::EvaluationError(format!("{fn_name}: arg #{idx} must be a number"))
    })
}

fn point_obj(lat: f64, lon: f64) -> FactValue {
    let mut map = HashMap::new();
    map.insert("latitude".into(), FactValue::Real(lat));
    map.insert("longitude".into(), FactValue::Real(lon));
    FactValue::Object(map)
}

/// Computes great-circle Haversine distance in meters between two coordinates.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if coordinate arguments are invalid numbers.
pub fn geo_distance(args: &[FactValue]) -> Result<FactValue> {
    let (lat1, lon1) = (
        arg_f64(args, 0, "GeoDistance")?,
        arg_f64(args, 1, "GeoDistance")?,
    );
    let (lat2, lon2) = (
        arg_f64(args, 2, "GeoDistance")?,
        arg_f64(args, 3, "GeoDistance")?,
    );
    let p1 = Point::new(lon1, lat1);
    let p2 = Point::new(lon2, lat2);
    Ok(FactValue::Real(haversine_distance(&p1, &p2)))
}

/// Computes 3D geodesic distance in meters including altitude.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if coordinate arguments are invalid numbers.
pub fn geo_distance_3d(args: &[FactValue]) -> Result<FactValue> {
    let (lat1, lon1, alt1) = (
        arg_f64(args, 0, "GeoDistance3D")?,
        arg_f64(args, 1, "GeoDistance3D")?,
        arg_f64(args, 2, "GeoDistance3D")?,
    );
    let (lat2, lon2, alt2) = (
        arg_f64(args, 3, "GeoDistance3D")?,
        arg_f64(args, 4, "GeoDistance3D")?,
        arg_f64(args, 5, "GeoDistance3D")?,
    );
    let p1 = Point::with_altitude(lon1, lat1, alt1);
    let p2 = Point::with_altitude(lon2, lat2, alt2);
    Ok(FactValue::Real(haversine_distance_3d(&p1, &p2)))
}

/// Computes initial bearing from coordinate 1 to coordinate 2 in degrees `[0, 360)`.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if coordinate arguments are invalid numbers.
pub fn geo_bearing(args: &[FactValue]) -> Result<FactValue> {
    let (lat1, lon1) = (
        arg_f64(args, 0, "GeoBearing")?,
        arg_f64(args, 1, "GeoBearing")?,
    );
    let (lat2, lon2) = (
        arg_f64(args, 2, "GeoBearing")?,
        arg_f64(args, 3, "GeoBearing")?,
    );
    Ok(FactValue::Real(initial_bearing(
        &Point::new(lon1, lat1),
        &Point::new(lon2, lat2),
    )))
}

/// Computes destination coordinate given origin, distance in meters, and bearing in degrees.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if origin coordinate, distance, or bearing are invalid numbers.
pub fn geo_destination(args: &[FactValue]) -> Result<FactValue> {
    let (lat, lon) = (
        arg_f64(args, 0, "GeoDestination")?,
        arg_f64(args, 1, "GeoDestination")?,
    );
    let (dist, brng) = (
        arg_f64(args, 2, "GeoDestination")?,
        arg_f64(args, 3, "GeoDestination")?,
    );
    let target_pt = destination_point(&Point::new(lon, lat), dist, brng);
    Ok(point_obj(target_pt.latitude(), target_pt.longitude()))
}

/// Computes perpendicular cross-track distance in meters from point to segment.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if coordinate arguments are invalid numbers.
pub fn geo_cross_track_distance(args: &[FactValue]) -> Result<FactValue> {
    let (p_lat, p_lon) = (
        arg_f64(args, 0, "GeoCrossTrack")?,
        arg_f64(args, 1, "GeoCrossTrack")?,
    );
    let (a_lat, a_lon) = (
        arg_f64(args, 2, "GeoCrossTrack")?,
        arg_f64(args, 3, "GeoCrossTrack")?,
    );
    let (b_lat, b_lon) = (
        arg_f64(args, 4, "GeoCrossTrack")?,
        arg_f64(args, 5, "GeoCrossTrack")?,
    );
    let d = cross_track_distance(
        &Point::new(p_lon, p_lat),
        &Point::new(a_lon, a_lat),
        &Point::new(b_lon, b_lat),
    );
    Ok(FactValue::Real(d))
}
