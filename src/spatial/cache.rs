// Copyright (c) 2026 the Sarita project authors

//! Thread-safe bounded FIFO spatial geometry cache and `GeoJSON` RFC 7946 parser.
//!
//! Enforces a bounded `max_capacity` (default `1024`) with FIFO eviction
//! so high-cardinality ad-hoc `GeoJSON` geometries cannot cause unbounded memory growth.
//! Delegates RFC 7946 `GeoJSON` and 3D `Feature` parsing to [`sarita_spatial::geometry::GeoJSONParser`].

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, OnceLock, RwLock};

use sarita_spatial::geometry::GeoJSONParser;
use serde_json::Value;

use super::geometry::SpatialGeometry;
use crate::error::{Result, StreamError};

/// Default maximum number of cached geometries before FIFO eviction.
pub const DEFAULT_MAX_CAPACITY: usize = 1024;

#[derive(Debug, Default)]
struct CacheStore {
    map: HashMap<String, Arc<dyn SpatialGeometry>>,
    order: VecDeque<String>,
}

/// Thread-safe bounded FIFO in-memory cache of named spatial geometries.
#[derive(Debug)]
pub struct SpatialCache {
    store: RwLock<CacheStore>,
    max_capacity: usize,
}

impl Default for SpatialCache {
    fn default() -> Self {
        Self::new()
    }
}

impl SpatialCache {
    /// Creates a new empty spatial cache with the default capacity (`1024`).
    #[must_use]
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_MAX_CAPACITY)
    }

    /// Creates a new empty spatial cache with the specified maximum capacity.
    #[must_use]
    pub fn with_capacity(max_capacity: usize) -> Self {
        Self {
            store: RwLock::new(CacheStore::default()),
            max_capacity: max_capacity.max(1),
        }
    }

    /// Returns the maximum capacity of this cache.
    #[must_use]
    pub const fn max_capacity(&self) -> usize {
        self.max_capacity
    }

    /// Accesses the global shared spatial cache singleton.
    #[must_use]
    pub fn shared() -> &'static Self {
        static INSTANCE: OnceLock<SpatialCache> = OnceLock::new();
        INSTANCE.get_or_init(Self::new)
    }

    /// Stores a geometry under the specified identifier, evicting the oldest entry if at capacity.
    pub fn insert(&self, id: impl Into<String>, geometry: Arc<dyn SpatialGeometry>) {
        let key = id.into();
        if let Ok(mut store) = self.store.write() {
            if !store.map.contains_key(&key) {
                while store.order.len() >= self.max_capacity {
                    if let Some(oldest) = store.order.pop_front() {
                        store.map.remove(&oldest);
                    }
                }
                store.order.push_back(key.clone());
            }
            store.map.insert(key, geometry);
        }
    }

    /// Retrieves a geometry by identifier.
    #[must_use]
    pub fn get(&self, id: &str) -> Option<Arc<dyn SpatialGeometry>> {
        self.store
            .read()
            .ok()
            .and_then(|store| store.map.get(id).cloned())
    }

    /// Removes a geometry from the cache.
    pub fn remove(&self, id: &str) -> Option<Arc<dyn SpatialGeometry>> {
        self.store.write().ok().and_then(|mut store| {
            store.order.retain(|k| k != id);
            store.map.remove(id)
        })
    }

    /// Clears all geometries from the cache.
    pub fn clear(&self) {
        if let Ok(mut store) = self.store.write() {
            store.map.clear();
            store.order.clear();
        }
    }

    /// Returns the number of cached geometries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.store.read().map_or(0, |s| s.map.len())
    }

    /// Returns whether the cache is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Parses a `GeoJSON` string, stores it under `id`, and returns the geometry.
    ///
    /// # Errors
    /// Returns [`StreamError::EvaluationError`] if the `GeoJSON` string is malformed or invalid.
    pub fn load_geojson(&self, id: &str, json_str: &str) -> Result<Arc<dyn SpatialGeometry>> {
        let geom = Self::parse_geojson(json_str)?;
        self.insert(id, Arc::clone(&geom));
        Ok(geom)
    }

    /// Parses a `GeoJSON` string into a [`SpatialGeometry`] (supporting all RFC 7946 2D and 3D `Feature` types).
    ///
    /// # Errors
    /// Returns [`StreamError::EvaluationError`] on JSON syntax or `GeoJSON` schema errors.
    pub fn parse_geojson(json_str: &str) -> Result<Arc<dyn SpatialGeometry>> {
        let kind = GeoJSONParser::parse(json_str)
            .map_err(|e| StreamError::EvaluationError(e.to_string()))?;
        Ok(Arc::new(kind))
    }

    /// Parses a `serde_json::Value` into an `Arc<dyn SpatialGeometry>`.
    ///
    /// # Errors
    /// Returns [`StreamError::EvaluationError`] if the JSON value does not represent a valid `GeoJSON` object.
    pub fn parse_geojson_value(val: &Value) -> Result<Arc<dyn SpatialGeometry>> {
        let kind = GeoJSONParser::parse_value(val)
            .map_err(|e| StreamError::EvaluationError(e.to_string()))?;
        Ok(Arc::new(kind))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spatial::point::Point;

    #[test]
    fn test_cache_insert_get_remove_and_fifo_eviction_ref_bug_068() {
        let cache = SpatialCache::with_capacity(2);
        cache.insert("p1", Arc::new(Point::new(1.0, 1.0)));
        cache.insert("p2", Arc::new(Point::new(2.0, 2.0)));
        assert_eq!(cache.len(), 2);

        // Inserting third entry evicts oldest ("p1")
        cache.insert("p3", Arc::new(Point::new(3.0, 3.0)));
        assert_eq!(cache.len(), 2);
        assert!(
            cache.get("p1").is_none(),
            "REF-BUG-068: oldest entry evicted"
        );
        assert!(cache.get("p2").is_some());
        assert!(cache.get("p3").is_some());
    }

    #[test]
    fn test_parse_geojson_polygon_and_3d_feature() {
        let geojson = r#"{
            "type": "Polygon",
            "coordinates": [
                [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0], [0.0, 0.0]]
            ]
        }"#;
        let cache = SpatialCache::new();
        let geom = cache.load_geojson("box", geojson).expect("should parse");
        assert!(geom.contains_point(&Point::new(5.0, 5.0)));
        assert!(!geom.contains_point(&Point::new(15.0, 5.0)));

        let sphere_json = r#"{
            "type": "Feature",
            "geometry": { "type": "Point", "coordinates": [0.0, 0.0, 500.0] },
            "properties": { "shape": "Sphere3D", "radius_meters": 100.0 }
        }"#;
        let sphere = SpatialCache::parse_geojson(sphere_json).expect("should parse Sphere3D");
        assert!(sphere.contains_point(&Point::with_altitude(0.0, 0.0, 550.0)));
        assert!(!sphere.contains_point(&Point::with_altitude(0.0, 0.0, 700.0)));
    }
}
