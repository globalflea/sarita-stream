// Copyright (c) 2026 the Sarita project authors

//! Keyed event stream coordinating partitioned routing, multi-core worker shards, and fast read caching.

#![allow(
    clippy::missing_panics_doc,
    clippy::cast_possible_truncation,
    clippy::must_use_candidate
)]

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};
use std::time::{Duration, SystemTime};

use super::policy::LateDataPolicy;
use super::router::PartitionRouter;
use super::template::WindowTemplate;
use super::worker::{EvictionReport, KeyedIngestResult, KeyedPartitionWorker};
use crate::cep::RuleEvent;
use crate::cep::pattern::{Pattern, PatternMatch};
use crate::cep::watermark::{BoundedOutOfOrdernessGenerator, Watermark, WatermarkGenerator};
use crate::cep::window::WindowSnapshot;

/// An actor/coordinator managing partitioned event streams, multi-core routing, and fast read caches.
pub struct KeyedStream {
    /// Stream identifier.
    pub stream_id: String,
    pub(crate) router: PartitionRouter,
    pub(crate) workers: Vec<Arc<Mutex<KeyedPartitionWorker>>>,
    pub(crate) read_cache: Arc<RwLock<HashMap<String, WindowSnapshot>>>,
    pub(crate) templates: HashMap<String, WindowTemplate>,
    pub(crate) patterns: HashMap<String, Pattern>,
    pub(crate) watermark_generator: Arc<Mutex<Box<dyn WatermarkGenerator>>>,
    pub(crate) late_data_policy: LateDataPolicy,
    pub(crate) stream_watermark: Arc<RwLock<Watermark>>,
    pub(crate) late_events_count: Arc<AtomicU64>,
    pub(crate) event_tx: tokio::sync::broadcast::Sender<RuleEvent>,
    pub(crate) match_tx: tokio::sync::broadcast::Sender<PatternMatch>,
    pub(crate) keyed_event_tx:
        Arc<RwLock<HashMap<String, tokio::sync::broadcast::Sender<RuleEvent>>>>,
}

impl KeyedStream {
    /// Creates a new keyed stream with the given router and shard configurations.
    #[must_use]
    pub fn new<S: Into<String>>(
        stream_id: S,
        router: PartitionRouter,
        idle_key_ttl_ms: Option<u64>,
    ) -> Self {
        let workers = (0..router.shard_count())
            .map(|i| Arc::new(Mutex::new(KeyedPartitionWorker::new(i, idle_key_ttl_ms))))
            .collect();
        let (event_tx, _) = tokio::sync::broadcast::channel(256);
        let (match_tx, _) = tokio::sync::broadcast::channel(256);

        Self {
            stream_id: stream_id.into(),
            router,
            workers,
            read_cache: Arc::new(RwLock::new(HashMap::default())),
            templates: HashMap::default(),
            patterns: HashMap::default(),
            watermark_generator: Arc::new(Mutex::new(Box::new(
                BoundedOutOfOrdernessGenerator::new(Duration::ZERO),
            ))),
            late_data_policy: LateDataPolicy::SideOutput,
            stream_watermark: Arc::new(RwLock::new(Watermark::DISTANT_PAST)),
            late_events_count: Arc::new(AtomicU64::new(0)),
            event_tx,
            match_tx,
            keyed_event_tx: Arc::new(RwLock::new(HashMap::default())),
        }
    }

    /// Sets the watermark generator strategy.
    pub fn set_watermark_generator(&self, generator: Box<dyn WatermarkGenerator>) {
        let mut generator_lock = self
            .watermark_generator
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *generator_lock = generator;
    }

    /// Sets the late data handling policy.
    pub fn set_late_data_policy(&mut self, policy: LateDataPolicy) {
        self.late_data_policy = policy;
    }

    /// Registers a window template across all partition worker shards.
    #[allow(clippy::needless_pass_by_value)]
    pub fn register_window_template(&mut self, template: WindowTemplate) {
        self.templates
            .insert(template.window_id.clone(), template.clone());
        for worker in &self.workers {
            worker
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .register_window_template(template.clone());
        }
    }

    /// Registers a sequence pattern across all partition worker shards.
    #[allow(clippy::needless_pass_by_value)]
    pub fn register_pattern(&mut self, pattern: Pattern) {
        self.patterns
            .insert(pattern.id().to_string(), pattern.clone());
        for worker in &self.workers {
            worker
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .register_pattern(pattern.clone());
        }
    }

    /// Ingests a single event into the keyed stream.
    pub fn ingest(&self, event: &RuleEvent) -> KeyedIngestResult {
        let key = self.router.extract_key(event);

        // 1. Watermark check for late-arriving events
        let effective_wm = self.effective_watermark();
        let is_late =
            effective_wm != Watermark::DISTANT_PAST && event.timestamp < effective_wm.timestamp;

        if is_late {
            self.late_events_count.fetch_add(1, Ordering::Relaxed);
            let allow = match self.late_data_policy {
                LateDataPolicy::Drop | LateDataPolicy::SideOutput => false,
                LateDataPolicy::AllowWithGracePeriod(grace) => effective_wm
                    .timestamp
                    .duration_since(event.timestamp)
                    .map_or(true, |d| (d.as_millis() as u64) <= grace),
            };
            if !allow {
                return KeyedIngestResult {
                    key,
                    evicted_by_window: HashMap::default(),
                    matches: Vec::new(),
                };
            }
        }

        // 2. Route event to designated partition worker shard
        let shard_idx = self.router.shard_index(&key);
        let result = self.workers[shard_idx]
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .ingest(event, &key);

        // 3. Broadcast to reactive subscribers
        let _ = self.event_tx.send(event.clone());
        if let Some(tx) = self
            .keyed_event_tx
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
        {
            let _ = tx.send(event.clone());
        }
        for m in &result.matches {
            let _ = self.match_tx.send(m.clone());
        }

        // 4. Update fast synchronous read cache
        {
            let mut cache = self
                .read_cache
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            let worker = self.workers[shard_idx]
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            for wid in self.templates.keys() {
                if let Some(snap) = worker.snapshot(wid, &key) {
                    cache.insert(format!("{wid}:{key}"), snap);
                }
            }
        }

        // 5. Advance watermark if applicable
        if let Some(new_wm) = self
            .watermark_generator
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .on_event(event.timestamp)
        {
            self.advance_watermark(&new_wm);
        }

        result
    }

    /// Advances the stream watermark across all worker shards.
    pub fn advance_watermark(&self, watermark: &Watermark) {
        let mut current = self
            .stream_watermark
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        if *watermark > *current {
            *current = *watermark;
            for worker in &self.workers {
                let _ = worker
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .advance_watermark(watermark);
            }
        }
    }

    /// Triggers time-based window evictions and prunes idle keys across all shards.
    ///
    /// Cleanly purges pruned keys from `read_cache`.
    #[must_use]
    pub fn evict_expired(&self, current_time: SystemTime) -> EvictionReport {
        let mut aggregated = EvictionReport::default();

        for worker in &self.workers {
            let report = worker
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .evict_expired(current_time);
            for (wid, key_dict) in report.evicted_by_window {
                let entry = aggregated.evicted_by_window.entry(wid).or_default();
                for (k, events) in key_dict {
                    entry.entry(k).or_default().extend(events);
                }
            }
            aggregated.pruned_keys.extend(report.pruned_keys);
        }

        // Refresh snapshots for windows that had evictions
        {
            let mut cache = self
                .read_cache
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            for (wid, key_dict) in &aggregated.evicted_by_window {
                for key in key_dict.keys() {
                    let shard_idx = self.router.shard_index(key);
                    let worker = self.workers[shard_idx]
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    if let Some(snap) = worker.snapshot(wid, key) {
                        cache.insert(format!("{wid}:{key}"), snap);
                    }
                }
            }
        }

        // Remove pruned keys from read cache
        if !aggregated.pruned_keys.is_empty() {
            let mut cache = self
                .read_cache
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            for key in &aggregated.pruned_keys {
                for wid in self.templates.keys() {
                    cache.remove(&format!("{wid}:{key}"));
                }
            }
            // Clean empty keyed subscriber channels
            let mut keyed_tx = self
                .keyed_event_tx
                .write()
                .unwrap_or_else(PoisonError::into_inner);
            for key in &aggregated.pruned_keys {
                keyed_tx.remove(key);
            }
        }

        aggregated
    }
}
