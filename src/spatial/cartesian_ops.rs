// Copyright (c) 2026 the Sarita project authors

//! Built-in Cartesian 2D and 3D standard library functions.
//!
//! Delegates planar and 3D Euclidean geometry to [`sarita_spatial::geometry::Euclidean`]
//! and [`sarita_spatial::geometry::Euclidean3D`].

use std::collections::HashMap;
use std::sync::Arc;

use sarita_spatial::geometry::{Euclidean, Euclidean3D, Point as SpatialPoint};

use super::cache::SpatialCache;
use super::geometry::SpatialGeometry;
use super::point::Point;
use crate::error::{Result, StreamError};
use crate::model::fact_value::FactValue;

pub use super::cartesian_fences::{
    cartesian_box_3d_fence_transition, cartesian_box_fence_transition,
    cartesian_circle_fence_transition, cartesian_fence_transition, cartesian_fence_transition_3d,
    cartesian_sphere_fence_transition,
};

pub(crate) fn arg_f64(args: &[FactValue], idx: usize, fn_name: &str) -> Result<f64> {
    args.get(idx).and_then(FactValue::as_f64).ok_or_else(|| {
        StreamError::EvaluationError(format!("{fn_name}: arg #{idx} must be a number"))
    })
}

pub(crate) fn resolve_geom(
    args: &[FactValue],
    idx: usize,
    fn_name: &str,
) -> Result<Arc<dyn SpatialGeometry>> {
    let s = args.get(idx).and_then(FactValue::as_str).ok_or_else(|| {
        StreamError::EvaluationError(format!(
            "{fn_name}: arg #{idx} must be a cache ID or GeoJSON string"
        ))
    })?;
    SpatialCache::shared()
        .get(s)
        .map_or_else(|| SpatialCache::parse_geojson(s), Ok)
}

/// Computes Cartesian 2D Euclidean distance.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if coordinate arguments are not valid numbers.
pub fn cartesian_distance(args: &[FactValue]) -> Result<FactValue> {
    let x1 = arg_f64(args, 0, "CartesianDistance")?;
    let y1 = arg_f64(args, 1, "CartesianDistance")?;
    let x2 = arg_f64(args, 2, "CartesianDistance")?;
    let y2 = arg_f64(args, 3, "CartesianDistance")?;
    Ok(FactValue::Real(Euclidean::distance_coords(x1, y1, x2, y2)))
}

/// Computes Cartesian 3D Euclidean distance.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if coordinate arguments are not valid numbers.
pub fn cartesian_distance_3d(args: &[FactValue]) -> Result<FactValue> {
    let x1 = arg_f64(args, 0, "CartesianDistance3D")?;
    let y1 = arg_f64(args, 1, "CartesianDistance3D")?;
    let z1 = arg_f64(args, 2, "CartesianDistance3D")?;
    let x2 = arg_f64(args, 3, "CartesianDistance3D")?;
    let y2 = arg_f64(args, 4, "CartesianDistance3D")?;
    let z2 = arg_f64(args, 5, "CartesianDistance3D")?;
    Ok(FactValue::Real(Euclidean3D::distance_coords(
        x1, y1, z1, x2, y2, z2,
    )))
}

/// Computes Cartesian heading angle in degrees `[0, 360)`.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if coordinate arguments are not valid numbers.
pub fn cartesian_angle(args: &[FactValue]) -> Result<FactValue> {
    let a = SpatialPoint::new(
        arg_f64(args, 0, "CartesianAngle")?,
        arg_f64(args, 1, "CartesianAngle")?,
    );
    let b = SpatialPoint::new(
        arg_f64(args, 2, "CartesianAngle")?,
        arg_f64(args, 3, "CartesianAngle")?,
    );
    Ok(FactValue::Real(Euclidean::angle_degrees(&a, &b)))
}

/// Computes Cartesian destination point given origin, distance, and angle in degrees.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if coordinate arguments are not valid numbers.
pub fn cartesian_point_at(args: &[FactValue]) -> Result<FactValue> {
    let start = SpatialPoint::new(
        arg_f64(args, 0, "CartesianPointAt")?,
        arg_f64(args, 1, "CartesianPointAt")?,
    );
    let dist = arg_f64(args, 2, "CartesianPointAt")?;
    let deg = arg_f64(args, 3, "CartesianPointAt")?;
    let pt = Euclidean::point_at(&start, dist, deg);
    let mut map = HashMap::new();
    map.insert("x".into(), FactValue::Real(pt.x));
    map.insert("y".into(), FactValue::Real(pt.y));
    Ok(FactValue::Object(map))
}

/// Computes minimum Euclidean distance from a point to a 2D (6 args) or 3D (9 args) line segment.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if coordinate arguments are not valid numbers.
pub fn cartesian_line_distance(args: &[FactValue]) -> Result<FactValue> {
    if args.len() >= 9 {
        let p = SpatialPoint::new_3d(
            arg_f64(args, 0, "CartesianLineDistance")?,
            arg_f64(args, 1, "CartesianLineDistance")?,
            arg_f64(args, 2, "CartesianLineDistance")?,
        );
        let a = SpatialPoint::new_3d(
            arg_f64(args, 3, "CartesianLineDistance")?,
            arg_f64(args, 4, "CartesianLineDistance")?,
            arg_f64(args, 5, "CartesianLineDistance")?,
        );
        let b = SpatialPoint::new_3d(
            arg_f64(args, 6, "CartesianLineDistance")?,
            arg_f64(args, 7, "CartesianLineDistance")?,
            arg_f64(args, 8, "CartesianLineDistance")?,
        );
        Ok(FactValue::Real(Euclidean3D::distance_to_segment(
            &p, &a, &b,
        )))
    } else {
        let p = SpatialPoint::new(
            arg_f64(args, 0, "CartesianLineDistance")?,
            arg_f64(args, 1, "CartesianLineDistance")?,
        );
        let a = SpatialPoint::new(
            arg_f64(args, 2, "CartesianLineDistance")?,
            arg_f64(args, 3, "CartesianLineDistance")?,
        );
        let b = SpatialPoint::new(
            arg_f64(args, 4, "CartesianLineDistance")?,
            arg_f64(args, 5, "CartesianLineDistance")?,
        );
        Ok(FactValue::Real(Euclidean::distance_to_segment(&p, &a, &b)))
    }
}

/// Evaluates whether `(x, y)` lies inside a 2D Cartesian circle `(cx, cy, r)`.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if arguments are not valid numbers.
pub fn cartesian_circle_contains(args: &[FactValue]) -> Result<FactValue> {
    let center = SpatialPoint::new(
        arg_f64(args, 0, "CartesianCircleContains")?,
        arg_f64(args, 1, "CartesianCircleContains")?,
    );
    let r = arg_f64(args, 2, "CartesianCircleContains")?;
    let pt = SpatialPoint::new(
        arg_f64(args, 3, "CartesianCircleContains")?,
        arg_f64(args, 4, "CartesianCircleContains")?,
    );
    Ok(FactValue::Boolean(Euclidean::circle_contains(
        &center, r, &pt,
    )))
}

/// Evaluates whether `(x, y, z)` lies inside a 3D Cartesian sphere `(cx, cy, cz, r)`.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if arguments are not valid numbers.
pub fn cartesian_sphere_contains(args: &[FactValue]) -> Result<FactValue> {
    let center = SpatialPoint::new_3d(
        arg_f64(args, 0, "CartesianSphereContains")?,
        arg_f64(args, 1, "CartesianSphereContains")?,
        arg_f64(args, 2, "CartesianSphereContains")?,
    );
    let r = arg_f64(args, 3, "CartesianSphereContains")?;
    let pt = SpatialPoint::new_3d(
        arg_f64(args, 4, "CartesianSphereContains")?,
        arg_f64(args, 5, "CartesianSphereContains")?,
        arg_f64(args, 6, "CartesianSphereContains")?,
    );
    Ok(FactValue::Boolean(Euclidean3D::sphere_contains(
        &center, r, &pt,
    )))
}

/// Evaluates whether `(x, y)` lies inside a 2D Cartesian box `(minX, minY, maxX, maxY)`.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if arguments are not valid numbers.
pub fn cartesian_box_contains(args: &[FactValue]) -> Result<FactValue> {
    let (min_x, min_y, max_x, max_y) = (
        arg_f64(args, 0, "CartesianBoxContains")?,
        arg_f64(args, 1, "CartesianBoxContains")?,
        arg_f64(args, 2, "CartesianBoxContains")?,
        arg_f64(args, 3, "CartesianBoxContains")?,
    );
    let pt = SpatialPoint::new(
        arg_f64(args, 4, "CartesianBoxContains")?,
        arg_f64(args, 5, "CartesianBoxContains")?,
    );
    Ok(FactValue::Boolean(Euclidean::box_contains(
        min_x, min_y, max_x, max_y, &pt,
    )))
}

/// Evaluates whether `(x, y, z)` lies inside a 3D Cartesian box `(minX, minY, minZ, maxX, maxY, maxZ)`.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if arguments are not valid numbers.
pub fn cartesian_box_3d_contains(args: &[FactValue]) -> Result<FactValue> {
    let (min_x, min_y, min_z, max_x, max_y, max_z) = (
        arg_f64(args, 0, "CartesianBox3DContains")?,
        arg_f64(args, 1, "CartesianBox3DContains")?,
        arg_f64(args, 2, "CartesianBox3DContains")?,
        arg_f64(args, 3, "CartesianBox3DContains")?,
        arg_f64(args, 4, "CartesianBox3DContains")?,
        arg_f64(args, 5, "CartesianBox3DContains")?,
    );
    let pt = SpatialPoint::new_3d(
        arg_f64(args, 6, "CartesianBox3DContains")?,
        arg_f64(args, 7, "CartesianBox3DContains")?,
        arg_f64(args, 8, "CartesianBox3DContains")?,
    );
    Ok(FactValue::Boolean(Euclidean3D::box3d_contains(
        min_x, min_y, min_z, max_x, max_y, max_z, &pt,
    )))
}

/// Evaluates whether planar coordinate `(x, y)` lies inside `geom`.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if coordinates or geometry are invalid.
pub fn cartesian_within(args: &[FactValue]) -> Result<FactValue> {
    let x = arg_f64(args, 0, "CartesianWithin")?;
    let y = arg_f64(args, 1, "CartesianWithin")?;
    let geom = resolve_geom(args, 2, "CartesianWithin")?;
    Ok(FactValue::Boolean(geom.contains_point(&Point::new(x, y))))
}

/// Evaluates whether `geom` contains planar coordinate `(x, y)`.
///
/// # Errors
/// Returns [`StreamError::EvaluationError`] if geometry or coordinates are invalid.
pub fn cartesian_contains(args: &[FactValue]) -> Result<FactValue> {
    let geom = resolve_geom(args, 0, "CartesianContains")?;
    let x = arg_f64(args, 1, "CartesianContains")?;
    let y = arg_f64(args, 2, "CartesianContains")?;
    Ok(FactValue::Boolean(geom.contains_point(&Point::new(x, y))))
}
