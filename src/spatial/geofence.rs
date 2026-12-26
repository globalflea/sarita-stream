// Copyright (c) 2026 the Sarita project authors

//! Geofence boundary state transition detection and trajectory crossing analysis.

use sarita_spatial::geometry::{
    AltitudeInterval, Euclidean, Euclidean3D, Geodesic3D, SpatialGeometry as InnerSpatialGeometry,
};
use sarita_spatial::index::GeometryKind;

use super::geometry::SpatialGeometry;
use super::point::Point;

/// Disjoint spatial geofence transition states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GeofenceTransition {
    /// Object was outside and moved inside the geofence perimeter.
    Enter,
    /// Object was inside and moved outside the geofence perimeter.
    Exit,
    /// Object remained inside the geofence perimeter across successive updates.
    Inside,
    /// Object remained outside the geofence without crossing boundary edges.
    Outside,
    /// Object was outside at both intervals, but its linear trajectory crossed the geofence.
    Cross,
}

impl GeofenceTransition {
    /// Returns the canonical GRL string representation.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Enter => "enter",
            Self::Exit => "exit",
            Self::Inside => "inside",
            Self::Outside => "outside",
            Self::Cross => "cross",
        }
    }
}

/// Detects the spatial transition state for a displacement from `prev` to `curr` relative to a geofence.
///
/// Uses slice window iterators (`windows(2)`) preventing range crashes on degenerate rings.
/// Evaluates segment intersections across both exterior boundaries and interior hole rings.
#[must_use]
pub fn detect_transition(
    prev: &Point,
    curr: &Point,
    fence: &dyn SpatialGeometry,
) -> GeofenceTransition {
    let prev_inside = fence.contains_point(prev);
    let curr_inside = fence.contains_point(curr);

    if !prev_inside && curr_inside {
        GeofenceTransition::Enter
    } else if prev_inside && !curr_inside {
        GeofenceTransition::Exit
    } else if prev_inside && curr_inside {
        GeofenceTransition::Inside
    } else if fence.crosses_segment(prev, curr) {
        GeofenceTransition::Cross
    } else {
        GeofenceTransition::Outside
    }
}

/// Detects the 3D spatial transition state for a displacement from `prev` to `curr` relative to a 2D/3D geofence.
#[must_use]
pub fn detect_transition_3d(
    prev: &Point,
    curr: &Point,
    fence: &dyn SpatialGeometry,
) -> GeofenceTransition {
    detect_kind_transition_3d(prev, curr, &fence.to_spatial_kind(), fence)
}

fn detect_kind_transition_3d(
    prev: &Point,
    curr: &Point,
    kind: &GeometryKind,
    fallback: &dyn SpatialGeometry,
) -> GeofenceTransition {
    let p1 = prev.to_spatial();
    let p2 = curr.to_spatial();
    match kind {
        GeometryKind::Sphere3D(sphere) => {
            let in_prev = InnerSpatialGeometry::contains_point(sphere, &p1)
                || Euclidean3D::sphere_contains(&sphere.center, sphere.radius_meters, &p1);
            let in_curr = InnerSpatialGeometry::contains_point(sphere, &p2)
                || Euclidean3D::sphere_contains(&sphere.center, sphere.radius_meters, &p2);
            if !in_prev && in_curr {
                GeofenceTransition::Enter
            } else if in_prev && !in_curr {
                GeofenceTransition::Exit
            } else if in_prev && in_curr {
                GeofenceTransition::Inside
            } else if Geodesic3D::segment_intersects_sphere3d(&p1, &p2, sphere)
                || Euclidean3D::segment_intersects_sphere(
                    &p1,
                    &p2,
                    &sphere.center,
                    sphere.radius_meters,
                )
            {
                GeofenceTransition::Cross
            } else {
                GeofenceTransition::Outside
            }
        }
        GeometryKind::Cylinder3D(cylinder) => {
            let in_prev = InnerSpatialGeometry::contains_point(cylinder, &p1);
            let in_curr = InnerSpatialGeometry::contains_point(cylinder, &p2);
            if !in_prev && in_curr {
                GeofenceTransition::Enter
            } else if in_prev && !in_curr {
                GeofenceTransition::Exit
            } else if in_prev && in_curr {
                GeofenceTransition::Inside
            } else {
                let seg_alt = AltitudeInterval::new(
                    p1.altitude_or_zero().min(p2.altitude_or_zero()),
                    p1.altitude_or_zero().max(p2.altitude_or_zero()),
                );
                let crosses = Geodesic3D::segment_intersects_cylinder3d(&p1, &p2, cylinder)
                    || (cylinder.altitude.intersects(&seg_alt)
                        && Euclidean::distance_to_segment(&cylinder.center, &p1, &p2)
                            <= cylinder.radius_meters);
                if crosses {
                    GeofenceTransition::Cross
                } else {
                    GeofenceTransition::Outside
                }
            }
        }
        GeometryKind::Box3D(box3d) => {
            let in_prev = InnerSpatialGeometry::contains_point(box3d, &p1);
            let in_curr = InnerSpatialGeometry::contains_point(box3d, &p2);
            if !in_prev && in_curr {
                GeofenceTransition::Enter
            } else if in_prev && !in_curr {
                GeofenceTransition::Exit
            } else if in_prev && in_curr {
                GeofenceTransition::Inside
            } else if Geodesic3D::segment_intersects_box3d(&p1, &p2, box3d) {
                GeofenceTransition::Cross
            } else {
                GeofenceTransition::Outside
            }
        }
        GeometryKind::Prism3D(prism) => {
            let in_prev = InnerSpatialGeometry::contains_point(prism, &p1);
            let in_curr = InnerSpatialGeometry::contains_point(prism, &p2);
            if !in_prev && in_curr {
                GeofenceTransition::Enter
            } else if in_prev && !in_curr {
                GeofenceTransition::Exit
            } else if in_prev && in_curr {
                GeofenceTransition::Inside
            } else if Geodesic3D::segment_intersects_prism3d(&p1, &p2, prism) {
                GeofenceTransition::Cross
            } else {
                GeofenceTransition::Outside
            }
        }
        GeometryKind::Feature(feat) => feat.geometry.as_ref().map_or_else(
            || detect_transition(prev, curr, fallback),
            |inner| detect_kind_transition_3d(prev, curr, inner, fallback),
        ),
        _ => detect_transition(prev, curr, fallback),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spatial::geometry::Polygon;

    #[test]
    fn test_geofence_enter_exit_cross() {
        let poly = Polygon::new(
            vec![
                Point::new(0.0, 0.0),
                Point::new(10.0, 0.0),
                Point::new(10.0, 10.0),
                Point::new(0.0, 10.0),
            ],
            Vec::new(),
        )
        .unwrap();

        let outside1 = Point::new(-5.0, 5.0);
        let inside = Point::new(5.0, 5.0);
        let outside2 = Point::new(15.0, 5.0);

        assert_eq!(
            detect_transition(&outside1, &inside, &poly),
            GeofenceTransition::Enter
        );
        assert_eq!(
            detect_transition(&inside, &outside2, &poly),
            GeofenceTransition::Exit
        );
        assert_eq!(
            detect_transition(&inside, &inside, &poly),
            GeofenceTransition::Inside
        );
        assert_eq!(
            detect_transition(&outside1, &outside2, &poly),
            GeofenceTransition::Cross
        );
    }
}
