// Copyright (c) 2026 the Sarita project authors

//! Tile38 / `Sarita Spatial` integration bridge for `Sarita Stream`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use sarita_spatial::core::{
    keyspace::Keyspace,
    spatial_query::{QueryTarget, SpatialQuery},
};
use sarita_spatial::geofence::{GeofenceEngine, GeofenceEvent, GeofenceFence};
use sarita_spatial::geometry::{GeoJSONParser, Point as SpatialPoint};
use sarita_spatial::index::{GeometryKind, SpatialObject};

use crate::cep::EventStream;
use crate::cep::event::RuleEvent;
use crate::error::{Result, StreamError};
use crate::model::{DataContext, FactValue};

/// Bidirectional bridge coupling `Sarita Spatial` collections and geofences with `Sarita Stream` GRL rules and CEP event streams.
#[derive(Clone)]
pub struct SpatialStreamBridge {
    keyspace: Arc<Keyspace>,
    geofence_engine: Arc<GeofenceEngine>,
    outbox: Arc<Mutex<Vec<GeofenceEvent>>>,
}

/// Type alias preserving Tile38 naming compatibility.
pub type Tile38StreamBridge = SpatialStreamBridge;

impl std::fmt::Debug for SpatialStreamBridge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SpatialStreamBridge")
            .field("collections", &self.keyspace.key_count())
            .field("hooks", &self.geofence_engine.hook_count())
            .field("pending_events", &self.pending_event_count())
            .finish_non_exhaustive()
    }
}

impl Default for SpatialStreamBridge {
    fn default() -> Self {
        Self::new()
    }
}

impl SpatialStreamBridge {
    /// Creates a new `SpatialStreamBridge` with an isolated in-memory [`Keyspace`] and [`GeofenceEngine`].
    #[must_use]
    pub fn new() -> Self {
        Self::with_components(
            Arc::new(Keyspace::new()),
            Arc::new(GeofenceEngine::default()),
        )
    }

    /// Creates a `SpatialStreamBridge` wrapping an existing [`Keyspace`] and [`GeofenceEngine`].
    #[must_use]
    pub fn with_components(keyspace: Arc<Keyspace>, geofence_engine: Arc<GeofenceEngine>) -> Self {
        Self {
            keyspace,
            geofence_engine,
            outbox: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Returns a reference to the underlying spatial [`Keyspace`].
    #[must_use]
    pub const fn keyspace(&self) -> &Arc<Keyspace> {
        &self.keyspace
    }

    /// Returns a reference to the underlying [`GeofenceEngine`].
    #[must_use]
    pub const fn geofence_engine(&self) -> &Arc<GeofenceEngine> {
        &self.geofence_engine
    }

    /// Inserts or updates a `GeoJSON` object in `key` and evaluates active geofence hooks.
    ///
    /// # Errors
    /// Returns [`StreamError::EvaluationError`] if `geojson` is not valid RFC 7946 `GeoJSON`.
    pub fn set_geojson(&self, key: &str, id: &str, geojson: &str) -> Result<Vec<GeofenceEvent>> {
        let kind = GeoJSONParser::parse(geojson)
            .map_err(|e| StreamError::EvaluationError(e.to_string()))?;
        Ok(self.upsert_object(key, &SpatialObject::new(id, kind)))
    }

    /// Inserts or updates a 2D/3D coordinate point in `key` and evaluates active geofence hooks.
    #[must_use]
    pub fn set_point(
        &self,
        key: &str,
        id: &str,
        lat: f64,
        lon: f64,
        alt: Option<f64>,
    ) -> Vec<GeofenceEvent> {
        let pt = alt.map_or_else(
            || SpatialPoint::new(lon, lat),
            |z| SpatialPoint::new_3d(lon, lat, z),
        );
        self.upsert_object(key, &SpatialObject::new(id, GeometryKind::Point(pt)))
    }

    fn upsert_object(&self, key: &str, obj: &SpatialObject) -> Vec<GeofenceEvent> {
        let prev = self.keyspace.set(key, obj.clone());
        let roam_col = self
            .geofence_engine
            .roaming_target_key(key)
            .and_then(|tk| self.keyspace.collection_snapshot(&tk));
        let events = self.geofence_engine.evaluate(
            "set",
            key,
            prev.as_ref(),
            Some(obj),
            roam_col.as_ref(),
            SystemTime::now(),
        );
        if !events.is_empty() {
            if let Ok(mut guard) = self.outbox.lock() {
                guard.extend(events.iter().cloned());
            }
        }
        events
    }

    /// Deletes an object from `key` and evaluates active geofence hooks.
    #[must_use]
    pub fn delete(&self, key: &str, id: &str) -> bool {
        let Some(prev) = self.keyspace.delete(key, id) else {
            return false;
        };
        let events =
            self.geofence_engine
                .evaluate("del", key, Some(&prev), None, None, SystemTime::now());
        if !events.is_empty() {
            if let Ok(mut guard) = self.outbox.lock() {
                guard.extend(events);
            }
        }
        true
    }

    /// Retrieves an object's `GeoJSON` representation from `key`.
    #[must_use]
    pub fn get_geojson(&self, key: &str, id: &str) -> Option<String> {
        self.keyspace
            .get(key, id, SystemTime::now())
            .map(|o| o.to_geojson())
    }

    /// Returns the number of objects stored in `key`.
    #[must_use]
    pub fn count(&self, key: &str) -> usize {
        self.keyspace.count(key)
    }

    /// Registers a persistent `WITHIN` geofence hook backed by a `GeoJSON` boundary.
    ///
    /// # Errors
    /// Returns [`StreamError::EvaluationError`] if `fence_geojson` is invalid.
    pub fn register_fence_geojson(&self, name: &str, key: &str, fence_geojson: &str) -> Result<()> {
        let kind = GeoJSONParser::parse(fence_geojson)
            .map_err(|e| StreamError::EvaluationError(e.to_string()))?;
        let fence = GeofenceFence::new(name, key, SpatialQuery::new(QueryTarget::Within(kind)));
        self.geofence_engine.set_hook(fence);
        Ok(())
    }

    /// Removes a geofence hook by name.
    #[must_use]
    pub fn remove_hook(&self, name: &str) -> bool {
        self.geofence_engine.del_hook(name)
    }

    /// Returns the number of queued geofence transition events awaiting stream emission.
    #[must_use]
    pub fn pending_event_count(&self) -> usize {
        self.outbox.lock().map_or(0, |g| g.len())
    }

    /// Drains all queued [`GeofenceEvent`] notifications from the bridge outbox.
    #[must_use]
    pub fn drain_events(&self) -> Vec<GeofenceEvent> {
        self.outbox
            .lock()
            .map_or_else(|_| Vec::new(), |mut g| std::mem::take(&mut *g))
    }

    /// Drains all queued [`GeofenceEvent`] notifications and ingests them into an [`EventStream`].
    ///
    /// # Errors
    /// Returns [`StreamError`] if downstream rule execution on the stream fails.
    pub fn flush_to_stream(&self, stream: &mut EventStream, event_type: &str) -> Result<usize> {
        let events = self.drain_events();
        let count = events.len();
        for ev in events {
            let c = ev.object.center();
            let ev_id = format!("{}:{}:{}", ev.key, ev.id, ev.detect.as_str());
            let stream_id = ev.key.clone();
            let ts = ev.timestamp;
            let mut payload = HashMap::from([
                ("command".into(), FactValue::String(ev.command)),
                ("key".into(), FactValue::String(ev.key)),
                ("id".into(), FactValue::String(ev.id)),
                (
                    "detect".into(),
                    FactValue::String(ev.detect.as_str().into()),
                ),
                ("latitude".into(), FactValue::Real(c.y)),
                ("longitude".into(), FactValue::Real(c.x)),
            ]);
            if let Some(alt) = c.z {
                payload.insert("altitude".into(), FactValue::Real(alt));
            }
            if let Some(hook) = ev.hook {
                payload.insert("hook".into(), FactValue::String(hook));
            }
            let rule_ev = RuleEvent::new(ev_id, stream_id, event_type, ts, payload);
            stream.ingest(&rule_ev, None, None, None)?;
        }
        Ok(count)
    }

    /// Registers `Spatial*` and `Tile38*` GRL functions onto a [`DataContext`].
    #[allow(clippy::cast_possible_wrap)]
    pub fn bind_context(&self, context: &mut DataContext) {
        let b1 = self.clone();
        register_pair(context, "SpatialSet", "Tile38Set", move |args| {
            let evs = b1.set_geojson(
                arg_str(args, 0, "Tile38Set")?,
                arg_str(args, 1, "Tile38Set")?,
                arg_str(args, 2, "Tile38Set")?,
            )?;
            Ok(FactValue::Integer(evs.len() as i64))
        });

        let b2 = self.clone();
        let set_pt = Arc::new(move |args: &[FactValue]| -> Result<FactValue> {
            let evs = b2.set_point(
                arg_str(args, 0, "Tile38SetPoint")?,
                arg_str(args, 1, "Tile38SetPoint")?,
                arg_f64(args, 2, "Tile38SetPoint")?,
                arg_f64(args, 3, "Tile38SetPoint")?,
                args.get(4).and_then(FactValue::as_f64),
            );
            Ok(FactValue::Integer(evs.len() as i64))
        });
        for n in [
            "SpatialSetPoint",
            "Tile38SetPoint",
            "SpatialSetPoint3D",
            "Tile38SetPoint3D",
        ] {
            let f = Arc::clone(&set_pt);
            context.register_function(n, move |args| f(args));
        }

        let b3 = self.clone();
        register_pair(context, "SpatialDelete", "Tile38Del", move |args| {
            Ok(FactValue::Boolean(b3.delete(
                arg_str(args, 0, "Tile38Del")?,
                arg_str(args, 1, "Tile38Del")?,
            )))
        });

        let b4 = self.clone();
        register_pair(context, "SpatialGet", "Tile38Get", move |args| {
            Ok(b4
                .get_geojson(
                    arg_str(args, 0, "Tile38Get")?,
                    arg_str(args, 1, "Tile38Get")?,
                )
                .map_or(FactValue::Null, FactValue::String))
        });

        let b5 = self.clone();
        register_pair(context, "SpatialCount", "Tile38Count", move |args| {
            Ok(FactValue::Integer(
                b5.count(arg_str(args, 0, "Tile38Count")?) as i64,
            ))
        });

        let b6 = self.clone();
        register_pair(context, "SpatialSetHook", "Tile38SetHook", move |args| {
            b6.register_fence_geojson(
                arg_str(args, 0, "Tile38SetHook")?,
                arg_str(args, 1, "Tile38SetHook")?,
                arg_str(args, 2, "Tile38SetHook")?,
            )?;
            Ok(FactValue::Boolean(true))
        });

        let b7 = self.clone();
        register_pair(
            context,
            "SpatialOutboxPendingCount",
            "Tile38OutboxPendingCount",
            move |_| Ok(FactValue::Integer(b7.pending_event_count() as i64)),
        );
    }
}

fn register_pair<F>(ctx: &mut DataContext, primary: &str, alias: &str, f: F)
where
    F: Fn(&[FactValue]) -> Result<FactValue> + Send + Sync + 'static,
{
    let arc = Arc::new(f);
    let f1 = Arc::clone(&arc);
    ctx.register_function(primary, move |args| f1(args));
    ctx.register_function(alias, move |args| arc(args));
}

fn arg_str<'a>(args: &'a [FactValue], idx: usize, fn_name: &str) -> Result<&'a str> {
    args.get(idx).and_then(FactValue::as_str).ok_or_else(|| {
        StreamError::EvaluationError(format!("{fn_name}: arg #{idx} must be a string"))
    })
}

fn arg_f64(args: &[FactValue], idx: usize, fn_name: &str) -> Result<f64> {
    args.get(idx).and_then(FactValue::as_f64).ok_or_else(|| {
        StreamError::EvaluationError(format!("{fn_name}: arg #{idx} must be a number"))
    })
}
