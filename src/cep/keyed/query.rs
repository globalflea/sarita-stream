// Copyright (c) 2026 the Sarita project authors

//! Synchronous cache queries, watermark calculation, and reactive subscription endpoints.

#![allow(
    clippy::missing_panics_doc,
    clippy::cast_possible_truncation,
    clippy::must_use_candidate
)]

use std::sync::PoisonError;
use std::sync::atomic::Ordering;
use std::time::{Duration, SystemTime};

use super::stream::KeyedStream;
use crate::cep::RuleEvent;
use crate::cep::pattern::PatternMatch;
use crate::cep::watermark::Watermark;

impl KeyedStream {
    /// Synchronously returns cached arithmetic average for a window, key, and field.
    #[must_use]
    pub fn cached_avg(&self, window_id: &str, key: &str, field: &str) -> f64 {
        self.read_cache
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&format!("{window_id}:{key}"))
            .and_then(|s| s.averages.get(field).copied())
            .unwrap_or(0.0)
    }

    /// Synchronously returns cached count for a window and key.
    #[must_use]
    pub fn cached_count(&self, window_id: &str, key: &str) -> usize {
        self.read_cache
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&format!("{window_id}:{key}"))
            .map_or(0, |s| s.count)
    }

    /// Computes effective global watermark aligned across all shards.
    ///
    /// Prevents unaligned watermark skew.
    #[must_use]
    pub fn effective_watermark(&self) -> Watermark {
        let distant_future = SystemTime::UNIX_EPOCH + Duration::from_secs(4_000_000_000);
        let mut min_wm = Watermark::new(distant_future);
        let mut found_any = false;

        for worker in &self.workers {
            let w = worker.lock().unwrap_or_else(PoisonError::into_inner);
            let wm = w.watermark();
            if *wm != Watermark::DISTANT_PAST {
                found_any = true;
                if *wm < min_wm {
                    min_wm = *wm;
                }
            }
        }

        if found_any {
            min_wm
        } else {
            Watermark::DISTANT_PAST
        }
    }

    /// Total count of late-arriving events.
    #[must_use]
    pub fn late_events_count(&self) -> u64 {
        self.late_events_count.load(Ordering::Relaxed)
    }

    /// Subscribes to all events flowing through the keyed stream.
    #[must_use]
    pub fn subscribe_events(&self) -> tokio::sync::broadcast::Receiver<RuleEvent> {
        self.event_tx.subscribe()
    }

    /// Subscribes to all pattern matches detected across all keys.
    #[must_use]
    pub fn subscribe_matches(&self) -> tokio::sync::broadcast::Receiver<PatternMatch> {
        self.match_tx.subscribe()
    }

    /// Subscribes to events for a specific partition key.
    #[must_use]
    pub fn subscribe_key(&self, key: &str) -> tokio::sync::broadcast::Receiver<RuleEvent> {
        let mut keyed = self
            .keyed_event_tx
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let sender = keyed
            .entry(key.to_string())
            .or_insert_with(|| tokio::sync::broadcast::channel(128).0);
        sender.subscribe()
    }
}
