// Copyright (c) 2026 the Sarita project authors

//! `LineString`, `MultiPolygon`, and [`sarita_spatial::index::GeometryKind`] bridge implementations.

use sarita_spatial::geometry::{Geodesic, SpatialGeometry as InnerSpatialGeometry};
use sarita_spatial::index::GeometryKind;

use super::geodesic::{haversine_distance, segments_intersect};
use super::geometry::{Polygon, Rect, SpatialGeometry};
use super::point::Point;

/// A line string geometry representing an ordered sequence of vertices.
#[derive(Debug, Clone, PartialEq)]
pub struct LineString {
    /// Ordered coordinate vertices.
    pub coordinates: Vec<Point>,
}

impl LineString {
    /// Creates a new line string with at least 2 vertices.
    #[must_use]
    pub fn new(coordinates: Vec<Point>) -> Option<Self> {
        if coordinates.len() >= 2 {
            Some(Self { coordinates })
        } else {
            None
        }
    }

    /// Computes total surface length in meters using spherical geodesic distance.
    #[must_use]
    pub fn length_meters(&self) -> f64 {
        self.coordinates
            .windows(2)
            .map(|w| haversine_distance(&w[0], &w[1]))
            .sum()
    }
}

impl SpatialGeometry for LineString {
    fn contains_point(&self, _point: &Point) -> bool {
        false
    }

    fn crosses_segment(&self, p1: &Point, p2: &Point) -> bool {
        self.coordinates
            .windows(2)
            .any(|w| segments_intersect(p1, p2, &w[0], &w[1]))
    }

    fn bbox(&self) -> Rect {
        let mut min_x = f64::MAX;
        let mut min_y = f64::MAX;
        let mut max_x = f64::MIN;
        let mut max_y = f64::MIN;
        for p in &self.coordinates {
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
        Rect::new(min_x, min_y, max_x, max_y)
    }

    fn centroid(&self) -> Point {
        self.bbox().center()
    }

    fn to_spatial_kind(&self) -> GeometryKind {
        let pts = self.coordinates.iter().map(Point::to_spatial).collect();
        sarita_spatial::geometry::LineString::new(pts)
            .map_or_else(|_| self.bbox().to_spatial_kind(), GeometryKind::LineString)
    }

    fn length_meters(&self) -> f64 {
        Self::length_meters(self)
    }
}

/// A multi-polygon geometry comprising one or more discrete polygons.
#[derive(Debug, Clone, PartialEq)]
pub struct MultiPolygon {
    /// Constituent polygons.
    pub polygons: Vec<Polygon>,
}

impl MultiPolygon {
    /// Creates a new multi-polygon from constituent polygons.
    #[must_use]
    pub const fn new(polygons: Vec<Polygon>) -> Self {
        Self { polygons }
    }
}

impl SpatialGeometry for MultiPolygon {
    fn contains_point(&self, point: &Point) -> bool {
        self.polygons.iter().any(|poly| poly.contains_point(point))
    }

    fn crosses_segment(&self, p1: &Point, p2: &Point) -> bool {
        self.polygons
            .iter()
            .any(|poly| poly.crosses_segment(p1, p2))
    }

    fn bbox(&self) -> Rect {
        let mut min_x = f64::MAX;
        let mut min_y = f64::MAX;
        let mut max_x = f64::MIN;
        let mut max_y = f64::MIN;
        for poly in &self.polygons {
            let b = poly.bbox();
            min_x = min_x.min(b.min_x);
            min_y = min_y.min(b.min_y);
            max_x = max_x.max(b.max_x);
            max_y = max_y.max(b.max_y);
        }
        Rect::new(min_x, min_y, max_x, max_y)
    }

    fn centroid(&self) -> Point {
        self.bbox().center()
    }

    fn to_spatial_kind(&self) -> GeometryKind {
        let polys: Vec<_> = self
            .polygons
            .iter()
            .filter_map(Polygon::to_spatial_polygon)
            .collect();
        sarita_spatial::geometry::MultiPolygon::new(polys).map_or_else(
            |_| self.bbox().to_spatial_kind(),
            GeometryKind::MultiPolygon,
        )
    }
}

impl SpatialGeometry for GeometryKind {
    fn contains_point(&self, point: &Point) -> bool {
        InnerSpatialGeometry::contains_point(self, &point.to_spatial())
    }

    fn crosses_segment(&self, p1: &Point, p2: &Point) -> bool {
        InnerSpatialGeometry::crosses_segment(self, &p1.to_spatial(), &p2.to_spatial())
    }

    fn bbox(&self) -> Rect {
        let r = InnerSpatialGeometry::bounding_rect(self);
        Rect::new(r.min.x, r.min.y, r.max.x, r.max.y)
    }

    fn centroid(&self) -> Point {
        Point::from_spatial(InnerSpatialGeometry::center(self))
    }

    fn to_spatial_kind(&self) -> GeometryKind {
        self.clone()
    }
}

pub(crate) fn geometry_kind_intersects(a: &GeometryKind, b: &GeometryKind) -> bool {
    match a {
        GeometryKind::MultiPoint(mp) => mp
            .points
            .iter()
            .any(|p| geometry_kind_intersects(&GeometryKind::Point(*p), b)),
        GeometryKind::MultiLineString(mls) => mls
            .lines
            .iter()
            .any(|l| geometry_kind_intersects(&GeometryKind::LineString(l.clone()), b)),
        GeometryKind::MultiPolygon(mp) => mp
            .polygons
            .iter()
            .any(|p| geometry_kind_intersects(&GeometryKind::Polygon(p.clone()), b)),
        GeometryKind::GeometryCollection(gc) => {
            gc.geometries.iter().any(|g| geometry_kind_intersects(g, b))
        }
        GeometryKind::Feature(f) => f
            .geometry
            .as_ref()
            .is_some_and(|g| geometry_kind_intersects(g, b)),
        GeometryKind::FeatureCollection(fc) => fc.features.iter().any(|f| {
            f.geometry
                .as_ref()
                .is_some_and(|g| geometry_kind_intersects(g, b))
        }),
        _ => match b {
            GeometryKind::MultiPoint(_)
            | GeometryKind::MultiLineString(_)
            | GeometryKind::MultiPolygon(_)
            | GeometryKind::GeometryCollection(_)
            | GeometryKind::Feature(_)
            | GeometryKind::FeatureCollection(_) => geometry_kind_intersects(b, a),
            _ => sarita_spatial::geometry::geometry_intersects(a, b),
        },
    }
}

pub(crate) fn geometry_kind_length_meters(kind: &GeometryKind) -> f64 {
    match kind {
        GeometryKind::LineString(ls) => ls.length_meters(),
        GeometryKind::MultiLineString(mls) => mls
            .lines
            .iter()
            .map(sarita_spatial::geometry::LineString::length_meters)
            .sum(),
        GeometryKind::Polygon(poly) => poly
            .exterior
            .windows(2)
            .map(|w| Geodesic::haversine_distance(&w[0], &w[1]))
            .sum(),
        GeometryKind::MultiPolygon(mp) => mp
            .polygons
            .iter()
            .map(|poly| {
                poly.exterior
                    .windows(2)
                    .map(|w| Geodesic::haversine_distance(&w[0], &w[1]))
                    .sum::<f64>()
            })
            .sum(),
        GeometryKind::Rect(r) => {
            let c = r.corners();
            Geodesic::haversine_distance(&c[0], &c[1])
                + Geodesic::haversine_distance(&c[1], &c[2])
                + Geodesic::haversine_distance(&c[2], &c[3])
                + Geodesic::haversine_distance(&c[3], &c[0])
        }
        GeometryKind::Circle(c) => 2.0 * std::f64::consts::PI * c.radius_meters,
        GeometryKind::GeometryCollection(gc) => {
            gc.geometries.iter().map(geometry_kind_length_meters).sum()
        }
        GeometryKind::Feature(f) => f.geometry.as_ref().map_or(0.0, geometry_kind_length_meters),
        GeometryKind::FeatureCollection(fc) => fc
            .features
            .iter()
            .filter_map(|f| f.geometry.as_ref())
            .map(geometry_kind_length_meters)
            .sum(),
        _ => 0.0,
    }
}
