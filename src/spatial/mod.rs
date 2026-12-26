// Copyright (c) 2026 the Sarita project authors

//! Spatial rule engine, geospatial math, WGS84 geodesics, and geofencing.

pub mod cache;
pub mod cartesian_fences;
pub mod cartesian_ops;
pub mod encoding;
pub mod encoding_ops;
pub mod functions;
pub mod geodesic;
pub mod geodesic_ops;
pub mod geofence;
pub mod geometry;
pub mod point;
pub mod polyline;
pub mod tile38;

pub use cache::SpatialCache;
pub use encoding::{BingQuadKey, Geohash};
pub use geodesic::{
    cross_track_distance, destination_point, haversine_distance, haversine_distance_3d,
    initial_bearing, segments_intersect,
};
pub use geofence::{GeofenceTransition, detect_transition, detect_transition_3d};
pub use geometry::{Polygon, Rect, SpatialGeometry};
pub use point::{Point, Point3D};
pub use polyline::{LineString, MultiPolygon};
pub use tile38::{SpatialStreamBridge, Tile38StreamBridge};
