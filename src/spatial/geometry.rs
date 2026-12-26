// Copyright (c) 2026 the Sarita project authors

//! Spatial geometry primitives, polygonal containment, and bounding boxes.

use std::fmt::Debug;

use sarita_spatial::index::GeometryKind;

use super::geodesic::segments_intersect;
use super::point::Point;

/// Common interface implemented by all 2D and 3D spatial geometries.
pub trait SpatialGeometry: Send + Sync + Debug {
    /// Evaluates whether the given point is strictly contained within the geometry.
    fn contains_point(&self, point: &Point) -> bool;

    /// Evaluates whether a line segment crosses the geometry boundary.
    fn crosses_segment(&self, p1: &Point, p2: &Point) -> bool;

    /// Computes the axis-aligned minimum bounding box enclosing the geometry.
    fn bbox(&self) -> Rect;

    /// Computes the approximate centroid coordinate.
    fn centroid(&self) -> Point;

    /// Converts this geometry into a [`sarita_spatial::index::GeometryKind`].
    fn to_spatial_kind(&self) -> GeometryKind;

    /// Evaluates true 2D/3D geometric intersection against another geometry.
    fn intersects_geometry(&self, other: &dyn SpatialGeometry) -> bool {
        super::polyline::geometry_kind_intersects(&self.to_spatial_kind(), &other.to_spatial_kind())
    }

    /// Computes geodesic surface length or exterior perimeter in meters.
    fn length_meters(&self) -> f64 {
        super::polyline::geometry_kind_length_meters(&self.to_spatial_kind())
    }
}

impl SpatialGeometry for Point {
    fn contains_point(&self, point: &Point) -> bool {
        (self.x - point.x).abs() < 1e-9 && (self.y - point.y).abs() < 1e-9
    }

    fn crosses_segment(&self, _p1: &Point, _p2: &Point) -> bool {
        false
    }

    fn bbox(&self) -> Rect {
        Rect::new(self.x, self.y, self.x, self.y)
    }

    fn centroid(&self) -> Point {
        *self
    }

    fn to_spatial_kind(&self) -> GeometryKind {
        GeometryKind::Point(self.to_spatial())
    }
}

/// An axis-aligned 2D bounding rectangle in geographic or Cartesian coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    /// Minimum longitude or X coordinate.
    pub min_x: f64,
    /// Minimum latitude or Y coordinate.
    pub min_y: f64,
    /// Maximum longitude or X coordinate.
    pub max_x: f64,
    /// Maximum latitude or Y coordinate.
    pub max_y: f64,
}

impl Rect {
    /// Creates a new bounding rectangle.
    #[must_use]
    pub const fn new(min_x: f64, min_y: f64, max_x: f64, max_y: f64) -> Self {
        Self {
            min_x,
            min_y,
            max_x,
            max_y,
        }
    }

    /// Returns true if this bounding rectangle crosses the $180^\circ$ antimeridian (`min_x > max_x`).
    #[must_use]
    pub const fn crosses_antimeridian(&self) -> bool {
        self.min_x > self.max_x
    }

    /// Evaluates whether a point is contained inside this rectangle.
    ///
    /// Handles bounding boxes crossing the $180^\circ$ antimeridian
    /// where `min_x > max_x`.
    #[must_use]
    pub fn contains_point(&self, point: &Point) -> bool {
        let lat_ok = point.y >= self.min_y && point.y <= self.max_y;
        if !lat_ok {
            return false;
        }

        if self.min_x <= self.max_x {
            point.x >= self.min_x && point.x <= self.max_x
        } else {
            point.x >= self.min_x || point.x <= self.max_x
        }
    }

    /// Computes the center point of the rectangle.
    #[must_use]
    pub fn center(&self) -> Point {
        let cx = if self.min_x <= self.max_x {
            f64::midpoint(self.min_x, self.max_x)
        } else {
            let span = (180.0 - self.min_x) + (self.max_x - (-180.0));
            let mut mid = self.min_x + span * 0.5;
            if mid > 180.0 {
                mid -= 360.0;
            }
            mid
        };
        Point::new(cx, f64::midpoint(self.min_y, self.max_y))
    }
}

impl SpatialGeometry for Rect {
    fn contains_point(&self, point: &Point) -> bool {
        self.contains_point(point)
    }

    fn crosses_segment(&self, p1: &Point, p2: &Point) -> bool {
        let c = [
            Point::new(self.min_x, self.min_y),
            Point::new(self.max_x, self.min_y),
            Point::new(self.max_x, self.max_y),
            Point::new(self.min_x, self.max_y),
        ];
        segments_intersect(p1, p2, &c[0], &c[1])
            || segments_intersect(p1, p2, &c[1], &c[2])
            || segments_intersect(p1, p2, &c[2], &c[3])
            || segments_intersect(p1, p2, &c[3], &c[0])
    }

    fn bbox(&self) -> Rect {
        *self
    }

    fn centroid(&self) -> Point {
        self.center()
    }

    fn to_spatial_kind(&self) -> GeometryKind {
        GeometryKind::Rect(sarita_spatial::geometry::Rect::new(
            sarita_spatial::geometry::Point::new(self.min_x, self.min_y),
            sarita_spatial::geometry::Point::new(self.max_x, self.max_y),
        ))
    }
}

/// A 2D planar polygon composed of an outer exterior boundary ring and zero or more interior hole rings.
#[derive(Debug, Clone, PartialEq)]
pub struct Polygon {
    /// Outer exterior ring vertices.
    pub exterior: Vec<Point>,
    /// Closed interior hole rings.
    pub holes: Vec<Vec<Point>>,
    bbox: Rect,
}

impl Polygon {
    /// Creates a new polygon, validating vertex counts and computing bounding box.
    #[must_use]
    pub fn new(mut exterior: Vec<Point>, holes: Vec<Vec<Point>>) -> Option<Self> {
        if exterior.len() < 3 {
            return None;
        }
        if exterior.first() != exterior.last() {
            exterior.push(exterior[0]);
        }

        let mut min_x = exterior[0].x;
        let mut min_y = exterior[0].y;
        let mut max_x = exterior[0].x;
        let mut max_y = exterior[0].y;

        for p in &exterior {
            min_x = min_x.min(p.x);
            max_x = max_x.max(p.x);
            min_y = min_y.min(p.y);
            max_y = max_y.max(p.y);
        }

        Some(Self {
            exterior,
            holes,
            bbox: Rect::new(min_x, min_y, max_x, max_y),
        })
    }

    /// Converts this polygon into a [`sarita_spatial::geometry::Polygon`].
    #[must_use]
    pub fn to_spatial_polygon(&self) -> Option<sarita_spatial::geometry::Polygon> {
        let ext = self.exterior.iter().map(Point::to_spatial).collect();
        let holes = self
            .holes
            .iter()
            .map(|h| h.iter().map(Point::to_spatial).collect())
            .collect();
        sarita_spatial::geometry::Polygon::new(ext, holes).ok()
    }
}

/// Ray-casting Jordan curve point-in-ring algorithm.
fn point_in_ring(point: &Point, ring: &[Point]) -> bool {
    if ring.len() < 3 {
        return false;
    }
    let mut inside = false;
    let n = ring.len();
    let mut j = n - 1;
    for i in 0..n {
        let pi = &ring[i];
        let pj = &ring[j];
        if (pi.y > point.y) != (pj.y > point.y) {
            let intersect_x = pj.x + (point.y - pj.y) * (pi.x - pj.x) / (pi.y - pj.y);
            if point.x < intersect_x {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

impl SpatialGeometry for Polygon {
    fn contains_point(&self, point: &Point) -> bool {
        if !self.bbox.contains_point(point) || !point_in_ring(point, &self.exterior) {
            return false;
        }
        !self.holes.iter().any(|hole| point_in_ring(point, hole))
    }

    fn crosses_segment(&self, p1: &Point, p2: &Point) -> bool {
        self.exterior
            .windows(2)
            .any(|w| segments_intersect(p1, p2, &w[0], &w[1]))
            || self.holes.iter().any(|hole| {
                hole.windows(2)
                    .any(|w| segments_intersect(p1, p2, &w[0], &w[1]))
            })
    }

    fn bbox(&self) -> Rect {
        self.bbox
    }

    #[allow(clippy::cast_precision_loss)]
    fn centroid(&self) -> Point {
        if self.exterior.is_empty() {
            return Point::default();
        }
        let count = (self.exterior.len() - 1).max(1);
        let sum_x: f64 = self.exterior.iter().take(count).map(|p| p.x).sum();
        let sum_y: f64 = self.exterior.iter().take(count).map(|p| p.y).sum();
        Point::new(sum_x / (count as f64), sum_y / (count as f64))
    }

    fn to_spatial_kind(&self) -> GeometryKind {
        self.to_spatial_polygon()
            .map_or_else(|| self.bbox.to_spatial_kind(), GeometryKind::Polygon)
    }
}
