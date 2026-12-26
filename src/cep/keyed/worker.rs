// Copyright (c) 2026 the Sarita project authors

//! Dedicated partition worker managing windows and pattern matchers for a subset of keys.

use std::collections::{HashMap, HashSet};
use std::time::SystemTime;

use super::template::WindowTemplate;
use crate::cep::RuleEvent;
use crate::cep::pattern::{Pattern, PatternMatch, PatternMatcher};
use crate::cep::watermark::Watermark;
use crate::cep::window::{EventWindow, WindowSnapshot};

/// Result of an event ingestion into a partition worker shard.
#[derive(Debug, Clone)]
pub struct KeyedIngestResult {
    /// The partition key under which the event was ingested.
    pub key: String,
    /// Events evicted from keyed windows during ingestion, indexed by window identifier.
    pub evicted_by_window: HashMap<String, Vec<RuleEvent>>,
    /// Sequence pattern matches satisfied by this event for this key.
    pub matches: Vec<PatternMatch>,
}

/// Eviction and key pruning diagnostic report returned during periodic maintenance.
#[derive(Debug, Clone, Default)]
pub struct EvictionReport {
    /// Events evicted from windows indexed by `[window_id: [key: events]]`.
    pub evicted_by_window: HashMap<String, HashMap<String, Vec<RuleEvent>>>,
    /// Partition keys pruned due to inactivity expiration.
    pub pruned_keys: Vec<String>,
}

/// A dedicated worker managing isolated window and pattern states for an assigned shard.
pub struct KeyedPartitionWorker {
    /// Shard index (0 <= `shard_index` < `shard_count`).
    pub shard_index: usize,
    /// Optional idle key TTL threshold in milliseconds.
    pub idle_key_ttl_ms: Option<u64>,
    window_templates: HashMap<String, WindowTemplate>,
    pattern_templates: HashMap<String, Pattern>,
    windows: HashMap<String, HashMap<String, Box<dyn EventWindow>>>,
    patterns: HashMap<String, HashMap<String, PatternMatcher>>,
    last_activity: HashMap<String, SystemTime>,
    active_keys: HashSet<String>,
    current_watermark: Watermark,
}

impl KeyedPartitionWorker {
    /// Creates a new partition worker for the given shard index.
    #[must_use]
    pub fn new(shard_index: usize, idle_key_ttl_ms: Option<u64>) -> Self {
        Self {
            shard_index,
            idle_key_ttl_ms,
            window_templates: HashMap::new(),
            pattern_templates: HashMap::new(),
            windows: HashMap::new(),
            patterns: HashMap::new(),
            last_activity: HashMap::new(),
            active_keys: HashSet::new(),
            current_watermark: Watermark::DISTANT_PAST,
        }
    }

    /// Registers a window template to be instantiated on-demand per partition key.
    pub fn register_window_template(&mut self, template: WindowTemplate) {
        self.window_templates
            .insert(template.window_id.clone(), template);
    }

    /// Registers a sequence pattern to be evaluated independently per partition key.
    pub fn register_pattern(&mut self, pattern: Pattern) {
        self.pattern_templates
            .insert(pattern.id().to_string(), pattern);
    }

    /// Ingests an event into this partition worker for the designated key.
    pub fn ingest(&mut self, event: &RuleEvent, key: &str) -> KeyedIngestResult {
        self.active_keys.insert(key.to_string());
        self.last_activity.insert(key.to_string(), event.timestamp);

        let mut evicted_by_window = HashMap::new();
        let mut generated_matches = Vec::new();

        // 1. Process Keyed Windows
        for (wid, template) in &self.window_templates {
            if template.stream_id.is_empty() || template.stream_id == event.stream_id {
                let key_windows = self.windows.entry(wid.clone()).or_default();
                let window = key_windows
                    .entry(key.to_string())
                    .or_insert_with(|| template.instantiate(key));

                let evicted = window.ingest(event.clone());
                if !evicted.is_empty() {
                    evicted_by_window.insert(wid.clone(), evicted);
                }
            }
        }

        // 2. Process Keyed Patterns
        for (pid, pattern) in &self.pattern_templates {
            let key_patterns = self.patterns.entry(pid.clone()).or_default();
            let k = key.to_string();
            let matcher = key_patterns.entry(key.to_string()).or_insert_with(|| {
                PatternMatcher::new(pattern.clone().partition_by(move |_| k.clone()))
            });

            let new_matches = matcher.ingest(event);
            if !new_matches.is_empty() {
                generated_matches.extend(new_matches);
            }
        }

        KeyedIngestResult {
            key: key.to_string(),
            evicted_by_window,
            matches: generated_matches,
        }
    }

    /// Advances the stream watermark across all windows and pattern matchers in this shard.
    pub fn advance_watermark(
        &mut self,
        watermark: &Watermark,
    ) -> HashMap<String, HashMap<String, Vec<RuleEvent>>> {
        if *watermark > self.current_watermark {
            self.current_watermark = *watermark;
        }

        let mut evicted = HashMap::new();
        for (wid, key_dict) in &mut self.windows {
            for (key, window) in key_dict.iter_mut() {
                let wm_evicted = window.advance_watermark(*watermark);
                if !wm_evicted.is_empty() {
                    evicted
                        .entry(wid.clone())
                        .or_insert_with(HashMap::new)
                        .insert(key.clone(), wm_evicted);
                }
            }
        }

        for key_dict in self.patterns.values_mut() {
            for matcher in key_dict.values_mut() {
                matcher.advance_watermark(*watermark);
            }
        }

        evicted
    }

    /// Evicts time-expired events and prunes idle keys that have exceeded their TTL.
    ///
    /// Verifies both windows and pending pattern hypotheses are clear.
    pub fn evict_expired(&mut self, current_time: SystemTime) -> EvictionReport {
        let mut evicted_by_window = HashMap::new();

        // 1. Evict time-expired events from active windows
        for (wid, key_dict) in &mut self.windows {
            for (key, window) in key_dict.iter_mut() {
                let exp = window.evict_expired(current_time);
                if !exp.is_empty() {
                    evicted_by_window
                        .entry(wid.clone())
                        .or_insert_with(HashMap::new)
                        .insert(key.clone(), exp);
                }
            }
        }

        // 2. Prune idle keys if TTL is configured
        let mut pruned_keys = Vec::new();
        if let Some(ttl_ms) = self.idle_key_ttl_ms {
            let ttl = std::time::Duration::from_millis(ttl_ms);
            for key in &self.active_keys {
                let last_time = self
                    .last_activity
                    .get(key)
                    .copied()
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                if let Ok(elapsed) = current_time.duration_since(last_time) {
                    if elapsed > ttl {
                        // Verify all windows for this key are empty
                        let mut windows_empty = true;
                        for key_dict in self.windows.values() {
                            if let Some(win) = key_dict.get(key) {
                                if win.count() > 0 {
                                    windows_empty = false;
                                    break;
                                }
                            }
                        }

                        // Verify pattern matchers have no pending hypotheses
                        let mut patterns_empty = true;
                        for key_dict in self.patterns.values() {
                            if let Some(matcher) = key_dict.get(key) {
                                if matcher.active_runs_count() > 0 {
                                    patterns_empty = false;
                                    break;
                                }
                            }
                        }

                        if windows_empty && patterns_empty {
                            pruned_keys.push(key.clone());
                        }
                    }
                }
            }

            for key in &pruned_keys {
                self.active_keys.remove(key);
                self.last_activity.remove(key);
                for key_dict in self.windows.values_mut() {
                    key_dict.remove(key);
                }
                for key_dict in self.patterns.values_mut() {
                    key_dict.remove(key);
                }
            }
        }

        EvictionReport {
            evicted_by_window,
            pruned_keys,
        }
    }

    /// Generates a point-in-time snapshot for a keyed window.
    #[must_use]
    pub fn snapshot(&self, window_id: &str, key: &str) -> Option<WindowSnapshot> {
        self.windows
            .get(window_id)?
            .get(key)
            .map(|win| win.snapshot())
    }

    /// Returns running average for a window, key, and field.
    #[must_use]
    pub fn avg(&self, window_id: &str, key: &str, field: &str) -> f64 {
        self.windows
            .get(window_id)
            .and_then(|k| k.get(key))
            .map_or(0.0, |w| w.avg(field))
    }

    /// Returns running sum for a window, key, and field.
    #[must_use]
    pub fn sum(&self, window_id: &str, key: &str, field: &str) -> f64 {
        self.windows
            .get(window_id)
            .and_then(|k| k.get(key))
            .map_or(0.0, |w| w.sum(field))
    }

    /// Returns current event count for a window and key.
    #[must_use]
    pub fn count(&self, window_id: &str, key: &str) -> usize {
        self.windows
            .get(window_id)
            .and_then(|k| k.get(key))
            .map_or(0, |w| w.count())
    }

    /// Returns current minimum value for a window, key, and field.
    #[must_use]
    pub fn min(&self, window_id: &str, key: &str, field: &str) -> Option<f64> {
        self.windows
            .get(window_id)
            .and_then(|k| k.get(key))
            .and_then(|w| w.min(field))
    }

    /// Returns current maximum value for a window, key, and field.
    #[must_use]
    pub fn max(&self, window_id: &str, key: &str, field: &str) -> Option<f64> {
        self.windows
            .get(window_id)
            .and_then(|k| k.get(key))
            .and_then(|w| w.max(field))
    }

    /// Current watermark observed by this shard.
    #[must_use]
    pub fn watermark(&self) -> &Watermark {
        &self.current_watermark
    }

    /// All active partition keys in this shard.
    #[must_use]
    pub fn active_keys(&self) -> &HashSet<String> {
        &self.active_keys
    }
}
