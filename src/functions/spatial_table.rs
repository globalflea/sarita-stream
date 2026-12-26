// Copyright (c) 2026 the Sarita project authors

//! Table of the geodesic and Cartesian built-ins implemented in [`crate::spatial::functions`].

use crate::functions::args::BuiltinEntry;
use crate::spatial::functions as s;

/// Spatial built-ins by GRL name (aliases included).
pub(crate) const FUNCTIONS: &[BuiltinEntry] = &[
    ("GeoDistance", s::geo_distance),
    ("HaversineDistance", s::geo_distance),
    ("GeoDistance3D", s::geo_distance_3d),
    ("GeoBearing", s::geo_bearing),
    ("Bearing", s::geo_bearing),
    ("GeoDestination", s::geo_destination),
    ("DestinationPoint", s::geo_destination),
    ("GeoCrossTrackDistance", s::geo_cross_track_distance),
    ("GeoWithin", s::geo_within),
    ("WithinRadius", s::geo_within),
    ("GeoContains", s::geo_contains),
    ("GeoCircleContains", s::geo_circle_contains),
    ("GeoBBoxContains", s::geo_bbox_contains),
    ("InBoundingBox", s::geo_bbox_contains),
    ("GeoIntersects", s::geo_intersects),
    ("GeoCentroid", s::geo_centroid),
    ("GeoLength", s::geo_length),
    ("GeofenceDetectTransition", s::geofence_detect_transition),
    ("GeohashEncode", s::geohash_encode),
    ("GeohashNeighbors", s::geohash_neighbors),
    ("QuadKeyEncode", s::quadkey_encode),
    ("CartesianDistance", s::cartesian_distance),
    ("CartesianDistance3D", s::cartesian_distance_3d),
    ("CartesianAngle", s::cartesian_angle),
    ("CartesianPointAt", s::cartesian_point_at),
    ("CartesianLineDistance", s::cartesian_line_distance),
    ("CartesianCircleContains", s::cartesian_circle_contains),
    ("CartesianSphereContains", s::cartesian_sphere_contains),
    ("CartesianBoxContains", s::cartesian_box_contains),
    ("CartesianBox3DContains", s::cartesian_box_3d_contains),
    ("CartesianWithin", s::cartesian_within),
    ("CartesianContains", s::cartesian_contains),
    ("CartesianFenceTransition", s::cartesian_fence_transition),
    (
        "CartesianFenceTransition3D",
        s::cartesian_fence_transition_3d,
    ),
    (
        "CartesianCircleFenceTransition",
        s::cartesian_circle_fence_transition,
    ),
    (
        "CartesianBoxFenceTransition",
        s::cartesian_box_fence_transition,
    ),
    (
        "CartesianBox3DFenceTransition",
        s::cartesian_box_3d_fence_transition,
    ),
    (
        "CartesianSphereFenceTransition",
        s::cartesian_sphere_fence_transition,
    ),
    ("EvaluateSpatialPredicate", s::evaluate_spatial_predicate),
];
