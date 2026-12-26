// Copyright (c) 2026 the Sarita project authors

//! WGS84 geodesic calculations, spherical trigonometry, and cross-track navigation.
//!
//! Delegates all geodesic math to [`sarita_spatial::geometry::Geodesic`] and
//! [`sarita_spatial::geometry::Geodesic3D`].

use sarita_spatial::geometry::{Geodesic, Geodesic3D};

use super::point::Point;

/// Mean volumetric Earth radius in meters (IUGG / WGS84 standard: $6,371,008.8\text{ m}$).
pub const EARTH_RADIUS_METERS: f64 = sarita_spatial::geometry::geodesic::EARTH_RADIUS_METERS;

/// Computes great-circle surface distance in meters between two points using the Haversine formula.
///
/// Clamps numerical drift in spherical distance calculations to preserve non-negativity.
#[must_use]
pub fn haversine_distance(p1: &Point, p2: &Point) -> f64 {
    Geodesic::haversine_distance(&p1.to_spatial(), &p2.to_spatial())
}

/// Computes 3D geodesic surface and altitude distance in meters.
///
/// Combines spherical surface Haversine distance with vertical elevation difference:
/// `d_3D = sqrt(d_surface^2 + dz^2)`
#[must_use]
pub fn haversine_distance_3d(p1: &Point, p2: &Point) -> f64 {
    Geodesic3D::distance(&p1.to_spatial(), &p2.to_spatial())
}

/// Computes the initial forward azimuth (compass bearing) in degrees $[0^\circ, 360^\circ)$ from `p1` to `p2`.
///
/// Normalized where $0^\circ$ is true North, $90^\circ$ is East, $180^\circ$ is South, and $270^\circ$ is West.
#[must_use]
pub fn initial_bearing(p1: &Point, p2: &Point) -> f64 {
    Geodesic::initial_bearing(&p1.to_spatial(), &p2.to_spatial())
}

/// Computes the destination point after traveling the specified distance along a given bearing.
///
/// Longitude is normalized to $[-180^\circ, 180^\circ]$.
#[must_use]
pub fn destination_point(origin: &Point, distance_meters: f64, bearing_degrees: f64) -> Point {
    let mut dest = Point::from_spatial(Geodesic::destination_point(
        &origin.to_spatial(),
        distance_meters,
        bearing_degrees,
    ));
    dest.z = origin.z;
    dest
}

/// Computes perpendicular cross-track error in meters from a point to a great-circle path.
///
/// Clamps trigonometric product to $[-1.0, 1.0]$ before calling `asin`,
/// preventing `NaN` generation from floating-point numerical precision drift.
#[must_use]
pub fn cross_track_distance(point: &Point, start: &Point, end: &Point) -> f64 {
    Geodesic::cross_track_distance(&point.to_spatial(), &start.to_spatial(), &end.to_spatial())
        .abs()
}

/// Evaluates whether line segment (`p1`, `p2`) intersects or touches line segment (`p3`, `p4`).
#[must_use]
pub fn segments_intersect(p1: &Point, p2: &Point, p3: &Point, p4: &Point) -> bool {
    Geodesic::segments_intersect(
        &p1.to_spatial(),
        &p2.to_spatial(),
        &p3.to_spatial(),
        &p4.to_spatial(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_haversine_distance_known_coordinates() {
        // Paris to London: ~343-344 km
        let london = Point::new(-0.1278, 51.5074);
        let paris = Point::new(2.3522, 48.8566);
        let dist = haversine_distance(&london, &paris);
        assert!((dist - 343_500.0).abs() < 5000.0);
    }

    #[test]
    fn test_cross_track_clamping_eliminates_ref_bug_032() {
        let start = Point::new(0.0, 0.0);
        let end = Point::new(10.0, 0.0);
        // Orthogonal query point
        let pt = Point::new(5.0, 90.0);
        let d = cross_track_distance(&pt, &start, &end);
        assert!(!d.is_nan(), "cross_track_distance must never return NaN");
    }
}
