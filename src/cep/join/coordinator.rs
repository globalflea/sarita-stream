// Copyright (c) 2026 the Sarita project authors

//! Dual-stream symmetric temporal interval join coordinator.

#![allow(clippy::missing_panics_doc)]

use super::interval::TemporalInterval;
use super::joined_event::JoinedRuleEvent;
use super::state::JoinState;
use super::types::TemporalJoinType;
use crate::cep::event::RuleEvent;
use crate::cep::watermark::Watermark;
use std::sync::{Arc, Mutex, PoisonError};

/// Key selector function mapping an event to an optional partition key.
pub type KeySelectorFn = Arc<dyn Fn(&RuleEvent) -> Option<String> + Send + Sync>;

/// Correlation predicate evaluated on candidate event pairs.
pub type PairPredicate = Arc<dyn Fn(&RuleEvent, &RuleEvent) -> bool + Send + Sync>;

/// Coordinates dual-stream temporal interval joins with watermark-driven eviction.
pub struct TemporalJoinCoordinator {
    join_id: String,
    left_stream_id: String,
    right_stream_id: String,
    interval: TemporalInterval,
    join_type: TemporalJoinType,
    left_key_selector: Option<KeySelectorFn>,
    right_key_selector: Option<KeySelectorFn>,
    predicate: Option<PairPredicate>,
    state: Mutex<JoinState>,
}

impl TemporalJoinCoordinator {
    /// Creates a new temporal join coordinator.
    #[must_use]
    pub fn new(
        join_id: impl Into<String>,
        left_stream_id: impl Into<String>,
        right_stream_id: impl Into<String>,
        interval: TemporalInterval,
        join_type: TemporalJoinType,
    ) -> Self {
        Self {
            join_id: join_id.into(),
            left_stream_id: left_stream_id.into(),
            right_stream_id: right_stream_id.into(),
            interval,
            join_type,
            left_key_selector: None,
            right_key_selector: None,
            predicate: None,
            state: Mutex::new(JoinState::default()),
        }
    }

    /// Join operator identifier.
    #[must_use]
    pub fn join_id(&self) -> &str {
        &self.join_id
    }

    /// Left stream identifier.
    #[must_use]
    pub fn left_stream_id(&self) -> &str {
        &self.left_stream_id
    }

    /// Right stream identifier.
    #[must_use]
    pub fn right_stream_id(&self) -> &str {
        &self.right_stream_id
    }

    /// Join semantics.
    #[must_use]
    pub const fn join_type(&self) -> TemporalJoinType {
        self.join_type
    }

    /// Sets left stream key selector.
    #[must_use]
    pub fn with_left_key_selector<F>(mut self, selector: F) -> Self
    where
        F: Fn(&RuleEvent) -> Option<String> + Send + Sync + 'static,
    {
        self.left_key_selector = Some(Arc::new(selector));
        self
    }

    /// Sets right stream key selector.
    #[must_use]
    pub fn with_right_key_selector<F>(mut self, selector: F) -> Self
    where
        F: Fn(&RuleEvent) -> Option<String> + Send + Sync + 'static,
    {
        self.right_key_selector = Some(Arc::new(selector));
        self
    }

    /// Sets cross-event correlation predicate.
    #[must_use]
    pub fn with_predicate<F>(mut self, predicate: F) -> Self
    where
        F: Fn(&RuleEvent, &RuleEvent) -> bool + Send + Sync + 'static,
    {
        self.predicate = Some(Arc::new(predicate));
        self
    }

    fn extract_key(selector: Option<&KeySelectorFn>, event: &RuleEvent) -> String {
        selector.and_then(|f| f(event)).unwrap_or_default()
    }

    /// Ingests an event from the Left stream, probes the Right buffer, and evaluates matches.
    pub fn ingest_left(&self, event: &RuleEvent) -> Vec<JoinedRuleEvent> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let key = Self::extract_key(self.left_key_selector.as_ref(), event);
        state.buffer_left(key.clone(), event.clone());

        let candidates = state.right_candidates(&key, event.timestamp, &self.interval);
        let mut emitted = Vec::new();

        for right in candidates {
            let pred_ok = self.predicate.as_ref().is_none_or(|p| p(event, &right));
            if pred_ok {
                state.matched_left_ids.insert(event.id.clone());
                state.matched_right_ids.insert(right.id.clone());

                let id = format!("joined_{}", state.next_event_id);
                state.next_event_id += 1;
                state.matches_count += 1;

                let join_key = if key.is_empty() {
                    None
                } else {
                    Some(key.clone())
                };
                let joined_ts = event.timestamp.max(right.timestamp);
                let joined = JoinedRuleEvent::new(
                    id,
                    &self.join_id,
                    self.join_type,
                    Some(event.clone()),
                    Some(right),
                    join_key,
                    joined_ts,
                );
                state.latest_match = Some(joined.clone());
                emitted.push(joined);
            }
        }
        emitted
    }

    /// Ingests an event from the Right stream, probes the Left buffer, and evaluates matches.
    pub fn ingest_right(&self, event: &RuleEvent) -> Vec<JoinedRuleEvent> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let key = Self::extract_key(self.right_key_selector.as_ref(), event);
        state.buffer_right(key.clone(), event.clone());

        let candidates = state.left_candidates(&key, event.timestamp, &self.interval);
        let mut emitted = Vec::new();

        for left in candidates {
            let pred_ok = self.predicate.as_ref().is_none_or(|p| p(&left, event));
            if pred_ok {
                state.matched_left_ids.insert(left.id.clone());
                state.matched_right_ids.insert(event.id.clone());

                let id = format!("joined_{}", state.next_event_id);
                state.next_event_id += 1;
                state.matches_count += 1;

                let join_key = if key.is_empty() {
                    None
                } else {
                    Some(key.clone())
                };
                let joined_ts = left.timestamp.max(event.timestamp);
                let joined = JoinedRuleEvent::new(
                    id,
                    &self.join_id,
                    self.join_type,
                    Some(left),
                    Some(event.clone()),
                    join_key,
                    joined_ts,
                );
                state.latest_match = Some(joined.clone());
                emitted.push(joined);
            }
        }
        emitted
    }

    /// Advances the Left stream watermark and triggers state eviction.
    pub fn advance_left_watermark(&self, watermark: Watermark) -> Vec<JoinedRuleEvent> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if watermark > state.left_watermark {
            state.left_watermark = watermark;
        }
        drop(state);
        self.perform_eviction()
    }

    /// Advances the Right stream watermark and triggers state eviction.
    pub fn advance_right_watermark(&self, watermark: Watermark) -> Vec<JoinedRuleEvent> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if watermark > state.right_watermark {
            state.right_watermark = watermark;
        }
        drop(state);
        self.perform_eviction()
    }

    /// Evicts expired events from both buffers and emits delayed outer-join unmatches.
    pub fn perform_eviction(&self) -> Vec<JoinedRuleEvent> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let ref_ts = std::cmp::min(state.left_watermark, state.right_watermark).timestamp();
        let mut unmatches = state.evict_left(&self.interval, self.join_type, &self.join_id, ref_ts);
        let right_unmatches =
            state.evict_right(&self.interval, self.join_type, &self.join_id, ref_ts);
        unmatches.extend(right_unmatches);
        unmatches
    }

    /// Effective joint watermark $W_{\text{join}} = \min(W_{\text{left}}, W_{\text{right}})$.
    #[must_use]
    pub fn effective_join_watermark(&self) -> Watermark {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        std::cmp::min(state.left_watermark, state.right_watermark)
    }

    /// Telemetry: total matches emitted.
    #[must_use]
    pub fn matches_count(&self) -> u64 {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .matches_count
    }

    /// Returns the most recently emitted join match, if any.
    #[must_use]
    pub fn latest_match(&self) -> Option<JoinedRuleEvent> {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .latest_match
            .clone()
    }

    /// Telemetry: total left unmatched events emitted.
    #[must_use]
    pub fn left_unmatched_count(&self) -> u64 {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .left_unmatched_count
    }

    /// Telemetry: total right unmatched events emitted.
    #[must_use]
    pub fn right_unmatched_count(&self) -> u64 {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .right_unmatched_count
    }

    /// Total buffered events across all keys: `(left_count, right_count)`.
    #[must_use]
    pub fn total_buffered_count(&self) -> (usize, usize) {
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let l: usize = state.left_buffers.values().map(Vec::len).sum();
        let r: usize = state.right_buffers.values().map(Vec::len).sum();
        (l, r)
    }
}
