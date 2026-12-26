// Copyright (c) 2026 the Sarita project authors

//! Stateful manager for named Complex Event Processing (CEP) streams on the server.

use std::collections::HashMap;
use std::sync::{PoisonError, RwLock};
use std::time::{Duration, UNIX_EPOCH};

use super::cep_dto::{
    CEPEventDto, CEPStreamIngestSummary, CEPStreamStats, CEPWindowConfig, CEPWindowSnapshot,
};
use crate::cep::event::RuleEvent;
use crate::cep::stream::{EventStream, StreamTriggerPolicy};
use crate::cep::watermark::Watermark;
use crate::cep::window::{
    CountSlidingWindow, EventWindow, SessionWindow, TimeSlidingWindow, TimeTumblingWindow,
};
use crate::engine::{KnowledgeBase, RuleEngine};
use crate::model::{DataContext, FactValue};

struct ManagedCEPStream {
    stream_id: String,
    ruleset_name: Option<String>,
    stream: EventStream,
    context: DataContext,
    events_ingested: u64,
    events_evicted: u64,
    rules_fired: u64,
}

impl ManagedCEPStream {
    fn new(stream_id: &str, ruleset_name: Option<String>) -> Self {
        let mut stream = EventStream::new(StreamTriggerPolicy::OnEveryEvent);
        stream.add_window(Box::new(TimeSlidingWindow::new(
            "default",
            stream_id,
            Duration::from_secs(60),
            Duration::ZERO,
        )));
        Self {
            stream_id: stream_id.to_string(),
            ruleset_name,
            stream,
            context: DataContext::new(),
            events_ingested: 0,
            events_evicted: 0,
            rules_fired: 0,
        }
    }

    fn apply_window_config(&mut self, cfg: &CEPWindowConfig) {
        let dur = Duration::from_secs_f64(cfg.duration_secs.unwrap_or(60.0).max(0.001));
        let lateness = Duration::from_secs_f64(cfg.allowed_lateness_secs.unwrap_or(0.0).max(0.0));
        let win: Box<dyn EventWindow> = match cfg.window_type.to_ascii_lowercase().as_str() {
            "count_sliding" | "sliding_count" | "count" => Box::new(CountSlidingWindow::new(
                &cfg.name,
                &self.stream_id,
                cfg.max_count.unwrap_or(100).max(1),
            )),
            "tumbling" | "time_tumbling" => Box::new(TimeTumblingWindow::new(
                &cfg.name,
                &self.stream_id,
                dur,
                lateness,
            )),
            "session" => Box::new(SessionWindow::new(&cfg.name, &self.stream_id, dur)),
            _ => Box::new(TimeSlidingWindow::new(
                &cfg.name,
                &self.stream_id,
                dur,
                lateness,
            )),
        };
        self.stream.add_window(win);
    }

    fn watermark_ms(&self) -> i64 {
        let wm = self.stream.current_watermark();
        if wm == Watermark::DISTANT_PAST {
            0
        } else {
            wm.timestamp
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        }
    }

    fn to_stats(&self) -> CEPStreamStats {
        let windows: HashMap<String, CEPWindowSnapshot> = self
            .stream
            .window_snapshots()
            .into_iter()
            .map(|(name, snap)| {
                let events = self
                    .stream
                    .get_window(&name)
                    .map(|w| w.events().iter().map(CEPEventDto::from).collect())
                    .unwrap_or_default();
                let ws = CEPWindowSnapshot {
                    window_name: name.clone(),
                    stream_id: self.stream_id.clone(),
                    event_count: snap.count,
                    sums: snap.sums,
                    averages: snap.averages,
                    events,
                };
                (name, ws)
            })
            .collect();
        CEPStreamStats {
            stream_id: self.stream_id.clone(),
            ruleset_name: self.ruleset_name.clone(),
            events_ingested: self.events_ingested,
            events_evicted: self.events_evicted,
            rules_fired: self.rules_fired,
            active_windows: windows.len(),
            current_watermark_ms: self.watermark_ms(),
            late_event_count: self.stream.dead_letter_count(),
            windows,
        }
    }
}

/// Thread-safe registry of named CEP streams for REST, WebSocket, and gRPC endpoints.
#[derive(Default)]
pub struct CEPStreamManager {
    streams: RwLock<HashMap<String, ManagedCEPStream>>,
}

impl CEPStreamManager {
    /// Creates a new stream manager with a pre-allocated `"default"` stream.
    #[must_use]
    pub fn new() -> Self {
        let mut map = HashMap::new();
        map.insert(
            "default".to_string(),
            ManagedCEPStream::new("default", None),
        );
        Self {
            streams: RwLock::new(map),
        }
    }

    /// Creates or reconfigures a named CEP stream with optional windows and bound ruleset.
    pub fn create_stream(
        &self,
        stream_id: &str,
        windows: &[CEPWindowConfig],
        ruleset_name: Option<String>,
    ) -> CEPStreamStats {
        let mut guard = self.streams.write().unwrap_or_else(PoisonError::into_inner);
        let entry = guard
            .entry(stream_id.to_string())
            .or_insert_with(|| ManagedCEPStream::new(stream_id, ruleset_name.clone()));
        if ruleset_name.is_some() {
            entry.ruleset_name = ruleset_name;
        }
        for cfg in windows {
            entry.apply_window_config(cfg);
        }
        entry.to_stats()
    }

    /// Destroys a named CEP stream, returning `true` if it existed.
    pub fn destroy_stream(&self, stream_id: &str) -> bool {
        self.streams
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(stream_id)
            .is_some()
    }

    /// Clears all buffered events in a named stream and returns the number of cleared events.
    pub fn clear_stream(&self, stream_id: &str) -> u64 {
        let mut guard = self.streams.write().unwrap_or_else(PoisonError::into_inner);
        let Some(managed) = guard.get_mut(stream_id) else {
            return 0;
        };
        let cleared: usize = managed
            .stream
            .window_snapshots()
            .values()
            .map(|s| s.count)
            .sum();
        managed.stream.clear();
        managed.events_ingested = 0;
        managed.events_evicted = 0;
        managed.rules_fired = 0;
        cleared as u64
    }

    /// Lists statistics for all active CEP streams.
    #[must_use]
    pub fn list_streams(&self) -> Vec<CEPStreamStats> {
        self.streams
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .values()
            .map(ManagedCEPStream::to_stats)
            .collect()
    }

    /// Returns statistics for a named CEP stream if it exists.
    #[must_use]
    pub fn get_stream_stats(&self, stream_id: &str) -> Option<CEPStreamStats> {
        self.streams
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(stream_id)
            .map(ManagedCEPStream::to_stats)
    }

    /// Returns statistics for a named CEP stream, or an empty stats snapshot if not created yet.
    #[must_use]
    pub fn get_or_default_stream_stats(&self, stream_id: &str) -> CEPStreamStats {
        self.get_stream_stats(stream_id)
            .unwrap_or_else(|| CEPStreamStats {
                stream_id: stream_id.to_string(),
                ruleset_name: None,
                events_ingested: 0,
                events_evicted: 0,
                rules_fired: 0,
                active_windows: 0,
                current_watermark_ms: 0,
                late_event_count: 0,
                windows: HashMap::new(),
            })
    }

    /// Returns the snapshot for a specific window on a named CEP stream.
    #[must_use]
    pub fn get_window_snapshot(
        &self,
        stream_id: &str,
        window_name: &str,
    ) -> Option<CEPWindowSnapshot> {
        self.get_stream_stats(stream_id)?
            .windows
            .remove(window_name)
    }

    /// Returns the ruleset name bound to a stream, if any.
    #[must_use]
    pub fn stream_ruleset_name(&self, stream_id: &str) -> Option<String> {
        self.streams
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(stream_id)
            .and_then(|s| s.ruleset_name.clone())
    }

    /// Ingests an event into a named CEP stream (auto-creating the stream if not yet present).
    pub fn ingest_event(
        &self,
        stream_id: &str,
        event: &RuleEvent,
        kb: Option<&KnowledgeBase>,
    ) -> CEPStreamIngestSummary {
        let mut guard = self.streams.write().unwrap_or_else(PoisonError::into_inner);
        let managed = guard
            .entry(stream_id.to_string())
            .or_insert_with(|| ManagedCEPStream::new(stream_id, None));
        let engine = RuleEngine::new();
        let res = if let Some(kbase) = kb {
            managed.stream.ingest(
                event,
                Some(&engine),
                Some(kbase),
                Some(&mut managed.context),
            )
        } else {
            managed.stream.ingest(event, None, None, None)
        };
        let (total_evicted, rules_fired) = res.map_or((0, 0), |r| (r.total_evicted, r.rules_fired));
        managed.events_ingested += 1;
        managed.events_evicted += total_evicted as u64;
        managed.rules_fired += rules_fired as u64;
        CEPStreamIngestSummary {
            stream_id: stream_id.to_string(),
            event_id: event.id.clone(),
            windows_updated: managed.stream.window_snapshots().len(),
            total_evicted,
            rules_fired,
            watermark_ms: managed.watermark_ms(),
        }
    }

    /// Helper to construct a [`RuleEvent`] from an event type, millisecond timestamp, and payload.
    #[must_use]
    pub fn build_event(
        id: impl Into<String>,
        stream_id: impl Into<String>,
        event_type: impl Into<String>,
        timestamp_ms: i64,
        payload: HashMap<String, FactValue>,
    ) -> RuleEvent {
        let ts = if timestamp_ms > 0 {
            UNIX_EPOCH + Duration::from_millis(u64::try_from(timestamp_ms).unwrap_or(0))
        } else {
            UNIX_EPOCH
        };
        RuleEvent::new(id, stream_id, event_type, ts, payload)
    }
}
