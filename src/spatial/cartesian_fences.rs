// Copyright (c) 2026 the Sarita project authors

//! Built-in 2D and 3D Cartesian geofence transition GRL functions.

use sarita_spatial::geometry::{Euclidean, Euclidean3D, Point as SpatialPoint};

use super::cartesian_ops::{arg_f64, resolve_geom};
use super::geofence::{detect_transition, detect_transition_3d};
use super::point::Point;
use crate::error::Result;
use crate::model::fact_value::FactValue;

/// Detects 2D Cartesian geofence transition `(prevX, prevY, currX, currY, geom)`.
///
/// # Errors
/// Returns [`crate::error::StreamError::EvaluationError`] if coordinates or geometry are invalid.
pub fn cartesian_fence_transition(args: &[FactValue]) -> Result<FactValue> {
    let prev = Point::new(
        arg_f64(args, 0, "CartesianFenceTransition")?,
        arg_f64(args, 1, "CartesianFenceTransition")?,
    );
    let curr = Point::new(
        arg_f64(args, 2, "CartesianFenceTransition")?,
        arg_f64(args, 3, "CartesianFenceTransition")?,
    );
    let geom = resolve_geom(args, 4, "CartesianFenceTransition")?;
    let tr = detect_transition(&prev, &curr, geom.as_ref());
    Ok(FactValue::String(tr.as_str().to_string()))
}

/// Detects 3D Cartesian geofence transition `(prevX, prevY, prevZ, currX, currY, currZ, geom)`.
///
/// # Errors
/// Returns [`crate::error::StreamError::EvaluationError`] if coordinates or geometry are invalid.
pub fn cartesian_fence_transition_3d(args: &[FactValue]) -> Result<FactValue> {
    let prev = Point::with_altitude(
        arg_f64(args, 0, "CartesianFenceTransition3D")?,
        arg_f64(args, 1, "CartesianFenceTransition3D")?,
        arg_f64(args, 2, "CartesianFenceTransition3D")?,
    );
    let curr = Point::with_altitude(
        arg_f64(args, 3, "CartesianFenceTransition3D")?,
        arg_f64(args, 4, "CartesianFenceTransition3D")?,
        arg_f64(args, 5, "CartesianFenceTransition3D")?,
    );
    let geom = resolve_geom(args, 6, "CartesianFenceTransition3D")?;
    let tr = detect_transition_3d(&prev, &curr, geom.as_ref());
    Ok(FactValue::String(tr.as_str().to_string()))
}

/// Detects 2D Cartesian circle fence transition `(prevX, prevY, currX, currY, cx, cy, r)`.
///
/// # Errors
/// Returns [`crate::error::StreamError::EvaluationError`] if arguments are not valid numbers.
pub fn cartesian_circle_fence_transition(args: &[FactValue]) -> Result<FactValue> {
    let prev = SpatialPoint::new(
        arg_f64(args, 0, "CartesianCircleFenceTransition")?,
        arg_f64(args, 1, "CartesianCircleFenceTransition")?,
    );
    let curr = SpatialPoint::new(
        arg_f64(args, 2, "CartesianCircleFenceTransition")?,
        arg_f64(args, 3, "CartesianCircleFenceTransition")?,
    );
    let center = SpatialPoint::new(
        arg_f64(args, 4, "CartesianCircleFenceTransition")?,
        arg_f64(args, 5, "CartesianCircleFenceTransition")?,
    );
    let r = arg_f64(args, 6, "CartesianCircleFenceTransition")?;
    Ok(FactValue::String(
        Euclidean::circle_detect_transition(&prev, &curr, &center, r).to_string(),
    ))
}

/// Detects 2D Cartesian box fence transition `(prevX, prevY, currX, currY, minX, minY, maxX, maxY)`.
///
/// # Errors
/// Returns [`crate::error::StreamError::EvaluationError`] if arguments are not valid numbers.
pub fn cartesian_box_fence_transition(args: &[FactValue]) -> Result<FactValue> {
    let prev = SpatialPoint::new(
        arg_f64(args, 0, "CartesianBoxFenceTransition")?,
        arg_f64(args, 1, "CartesianBoxFenceTransition")?,
    );
    let curr = SpatialPoint::new(
        arg_f64(args, 2, "CartesianBoxFenceTransition")?,
        arg_f64(args, 3, "CartesianBoxFenceTransition")?,
    );
    let (min_x, min_y, max_x, max_y) = (
        arg_f64(args, 4, "CartesianBoxFenceTransition")?,
        arg_f64(args, 5, "CartesianBoxFenceTransition")?,
        arg_f64(args, 6, "CartesianBoxFenceTransition")?,
        arg_f64(args, 7, "CartesianBoxFenceTransition")?,
    );
    Ok(FactValue::String(
        Euclidean::box_detect_transition(&prev, &curr, min_x, min_y, max_x, max_y).to_string(),
    ))
}

/// Detects 3D Cartesian box fence transition `(prevX, prevY, prevZ, currX, currY, currZ, minX, minY, minZ, maxX, maxY, maxZ)`.
///
/// # Errors
/// Returns [`crate::error::StreamError::EvaluationError`] if arguments are not valid numbers.
pub fn cartesian_box_3d_fence_transition(args: &[FactValue]) -> Result<FactValue> {
    let prev = SpatialPoint::new_3d(
        arg_f64(args, 0, "CartesianBox3DFenceTransition")?,
        arg_f64(args, 1, "CartesianBox3DFenceTransition")?,
        arg_f64(args, 2, "CartesianBox3DFenceTransition")?,
    );
    let curr = SpatialPoint::new_3d(
        arg_f64(args, 3, "CartesianBox3DFenceTransition")?,
        arg_f64(args, 4, "CartesianBox3DFenceTransition")?,
        arg_f64(args, 5, "CartesianBox3DFenceTransition")?,
    );
    let (min_x, min_y, min_z, max_x, max_y, max_z) = (
        arg_f64(args, 6, "CartesianBox3DFenceTransition")?,
        arg_f64(args, 7, "CartesianBox3DFenceTransition")?,
        arg_f64(args, 8, "CartesianBox3DFenceTransition")?,
        arg_f64(args, 9, "CartesianBox3DFenceTransition")?,
        arg_f64(args, 10, "CartesianBox3DFenceTransition")?,
        arg_f64(args, 11, "CartesianBox3DFenceTransition")?,
    );
    Ok(FactValue::String(
        Euclidean3D::box3d_detect_transition(
            &prev, &curr, min_x, min_y, min_z, max_x, max_y, max_z,
        )
        .to_string(),
    ))
}

/// Detects 3D Cartesian sphere fence transition `(prevX, prevY, prevZ, currX, currY, currZ, cx, cy, cz, r)`.
///
/// # Errors
/// Returns [`crate::error::StreamError::EvaluationError`] if arguments are not valid numbers.
pub fn cartesian_sphere_fence_transition(args: &[FactValue]) -> Result<FactValue> {
    let prev = SpatialPoint::new_3d(
        arg_f64(args, 0, "CartesianSphereFenceTransition")?,
        arg_f64(args, 1, "CartesianSphereFenceTransition")?,
        arg_f64(args, 2, "CartesianSphereFenceTransition")?,
    );
    let curr = SpatialPoint::new_3d(
        arg_f64(args, 3, "CartesianSphereFenceTransition")?,
        arg_f64(args, 4, "CartesianSphereFenceTransition")?,
        arg_f64(args, 5, "CartesianSphereFenceTransition")?,
    );
    let center = SpatialPoint::new_3d(
        arg_f64(args, 6, "CartesianSphereFenceTransition")?,
        arg_f64(args, 7, "CartesianSphereFenceTransition")?,
        arg_f64(args, 8, "CartesianSphereFenceTransition")?,
    );
    let r = arg_f64(args, 9, "CartesianSphereFenceTransition")?;
    Ok(FactValue::String(
        Euclidean3D::sphere_detect_transition(&prev, &curr, &center, r).to_string(),
    ))
}
