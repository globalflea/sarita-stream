// Copyright (c) 2026 the Sarita project authors

//! 2D and 3D geospatial and Cartesian coordinate primitives.

use sarita_spatial::geometry::{Euclidean, Euclidean3D, Point as SpatialPoint};
use serde::{Deserialize, Serialize};

/// A 2D or 3D coordinate point representing longitude ($x$), latitude ($y$), and optional altitude ($z$).
///
/// In accordance with RFC 7946 `GeoJSON` and standard geospatial coordinate specifications:
/// - $x$ represents Longitude in degrees $[-180.0, 180.0]$.
/// - $y$ represents Latitude in degrees $[-90.0, 90.0]$.
/// - $z$ represents optional Altitude in meters above the WGS84 ellipsoid.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point {
    /// Longitude (or Cartesian X) coordinate.
    pub x: f64,
    /// Latitude (or Cartesian Y) coordinate.
    pub y: f64,
    /// Optional altitude (or Cartesian Z) in meters.
    pub z: Option<f64>,
}

impl Point {
    /// Creates a 2D coordinate point from longitude and latitude.
    #[must_use]
    pub const fn new(longitude: f64, latitude: f64) -> Self {
        Self {
            x: longitude,
            y: latitude,
            z: None,
        }
    }

    /// Creates a 3D coordinate point with altitude in meters.
    #[must_use]
    pub const fn with_altitude(longitude: f64, latitude: f64, altitude: f64) -> Self {
        Self {
            x: longitude,
            y: latitude,
            z: Some(altitude),
        }
    }

    /// Converts this point to a [`sarita_spatial::geometry::Point`].
    #[must_use]
    pub const fn to_spatial(&self) -> SpatialPoint {
        SpatialPoint {
            x: self.x,
            y: self.y,
            z: self.z,
        }
    }

    /// Constructs a point from a [`sarita_spatial::geometry::Point`].
    #[must_use]
    pub const fn from_spatial(point: SpatialPoint) -> Self {
        Self {
            x: point.x,
            y: point.y,
            z: point.z,
        }
    }

    /// Returns the latitude ($y$) in degrees.
    #[must_use]
    pub const fn latitude(&self) -> f64 {
        self.y
    }

    /// Returns the longitude ($x$) in degrees.
    #[must_use]
    pub const fn longitude(&self) -> f64 {
        self.x
    }

    /// Returns the altitude ($z$) in meters, if present.
    #[must_use]
    pub const fn altitude(&self) -> Option<f64> {
        self.z
    }

    /// Computes planar 2D Euclidean distance between two points.
    #[must_use]
    pub fn cartesian_distance(&self, other: &Self) -> f64 {
        Euclidean::distance(&self.to_spatial(), &other.to_spatial())
    }

    /// Computes planar 3D Euclidean distance between two points.
    #[must_use]
    pub fn cartesian_distance_3d(&self, other: &Self) -> f64 {
        Euclidean3D::distance(&self.to_spatial(), &other.to_spatial())
    }

    /// Computes planar heading angle in degrees $[0, 360)$ from this point to `other`.
    #[must_use]
    pub fn cartesian_angle_degrees(&self, other: &Self) -> f64 {
        Euclidean::angle_degrees(&self.to_spatial(), &other.to_spatial())
    }

    /// Projects a coordinate at a given distance and angle (degrees) on a 2D Cartesian plane.
    #[must_use]
    pub fn cartesian_point_at(&self, distance: f64, angle_degrees: f64) -> Self {
        let mut projected = Self::from_spatial(Euclidean::point_at(
            &self.to_spatial(),
            distance,
            angle_degrees,
        ));
        projected.z = self.z;
        projected
    }
}

impl From<SpatialPoint> for Point {
    fn from(point: SpatialPoint) -> Self {
        Self::from_spatial(point)
    }
}

impl From<Point> for SpatialPoint {
    fn from(point: Point) -> Self {
        point.to_spatial()
    }
}

impl Default for Point {
    fn default() -> Self {
        Self::new(0.0, 0.0)
    }
}

/// Type alias for 3D coordinate points.
pub type Point3D = Point;
