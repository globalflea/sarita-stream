// Copyright (c) 2026 the Sarita project authors

//! Event stream coordinator for ingestion, window routing, and rule engine execution.

use crate::cep::event::RuleEvent;
use crate::cep::grl_bindings::{StreamSharedState, register_cep_functions};
use crate::cep::join::TemporalJoinCoordinator;
use crate::cep::pattern::{Pattern, PatternMatcher};
use crate::cep::watermark::{BoundedOutOfOrdernessGenerator, Watermark, WatermarkGenerator};
use crate::cep::window::{EventWindow, WindowSnapshot};
use crate::engine::{KnowledgeBase, RuleEngine};
use crate::error::Result;
use crate::model::data_context::DataContext;
use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::{Duration, SystemTime};

/// Defines when the bound [`RuleEngine`] execution cycle is automatically triggered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StreamTriggerPolicy {
    /// Evaluates the rule engine on every single ingested event.
    #[default]
    OnEveryEvent,
    /// Evaluates the rule engine only when one or more events are evicted from a window.
    OnWindowEviction,
    /// Never triggers the rule engine automatically; caller must invoke execution manually.
    Manual,
}

/// Structured summary of an event ingestion transaction.
#[derive(Debug, Clone, PartialEq)]
pub struct IngestResult {
    /// Ingested event ID.
    pub event_id: String,
    /// Number of events evicted across windows during this transaction.
    pub total_evicted: usize,
    /// Authoritative watermark after ingestion.
    pub current_watermark: Watermark,
    /// Number of rule cycles fired if rule execution was triggered.
    pub rules_fired: usize,
}

type EventHook = Box<dyn Fn(&RuleEvent) + Send + Sync>;
type EvictionHook = Box<dyn Fn(&str, &[RuleEvent]) + Send + Sync>;

/// Coordinates stream event ingestion, memory window management, and rule evaluation.
pub struct EventStream {
    trigger_policy: StreamTriggerPolicy,
    watermark_generator: Box<dyn WatermarkGenerator>,
    windows: HashMap<String, Box<dyn EventWindow>>,
    shared_state: Arc<RwLock<StreamSharedState>>,
    on_event_ingested: Option<EventHook>,
    on_events_evicted: Option<EvictionHook>,
}

impl Default for EventStream {
    fn default() -> Self {
        Self::new(StreamTriggerPolicy::OnEveryEvent)
    }
}

impl EventStream {
    /// Creates a new event stream with the specified triggering policy.
    #[must_use]
    pub fn new(trigger_policy: StreamTriggerPolicy) -> Self {
        Self {
            trigger_policy,
            watermark_generator: Box::new(BoundedOutOfOrdernessGenerator::new(Duration::ZERO)),
            windows: HashMap::new(),
            shared_state: Arc::new(RwLock::new(StreamSharedState::default())),
            on_event_ingested: None,
            on_events_evicted: None,
        }
    }

    fn read_shared(&self) -> RwLockReadGuard<'_, StreamSharedState> {
        self.shared_state
            .read()
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn write_shared(&self) -> RwLockWriteGuard<'_, StreamSharedState> {
        self.shared_state
            .write()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Sets the watermark generator strategy.
    pub fn set_watermark_generator(&mut self, generator: Box<dyn WatermarkGenerator>) {
        self.watermark_generator = generator;
    }

    /// Registers a memory window with this stream.
    pub fn add_window(&mut self, window: Box<dyn EventWindow>) {
        let wid = window.window_id().to_string();
        self.windows.insert(wid, window);
        self.sync_shared_windows();
    }

    /// Returns a reference to a window by ID.
    #[must_use]
    pub fn get_window(&self, id: &str) -> Option<&dyn EventWindow> {
        self.windows.get(id).map(AsRef::as_ref)
    }

    /// Returns a mutable reference to a window by ID.
    pub fn get_window_mut(&mut self, id: &str) -> Option<&mut (dyn EventWindow + 'static)> {
        self.windows.get_mut(id).map(AsMut::as_mut)
    }

    /// Returns snapshots for all windows registered with this stream.
    #[must_use]
    pub fn window_snapshots(&self) -> HashMap<String, WindowSnapshot> {
        self.windows
            .iter()
            .map(|(k, w)| (k.clone(), w.snapshot()))
            .collect()
    }

    /// Registers a sequence pattern matcher with this stream.
    pub fn add_pattern(&mut self, matcher: PatternMatcher) {
        let pid = matcher.pattern().id().to_string();
        self.write_shared().patterns.insert(pid, Arc::new(matcher));
    }

    /// Registers a declarative sequence pattern with this stream.
    pub fn register_pattern(&mut self, pattern: Pattern) {
        self.add_pattern(PatternMatcher::new(pattern));
    }

    /// Registers a temporal join coordinator with this stream for GRL inspection.
    pub fn add_join(&mut self, coordinator: Arc<TemporalJoinCoordinator>) {
        let jid = coordinator.join_id().to_string();
        self.write_shared().joins.insert(jid, coordinator);
    }

    /// Binds GRL CEP built-in functions (`CEPWindowCount`, `CEPWindowAvg`, etc.) onto `context`.
    pub fn bind_to_context(&self, context: &mut DataContext) {
        self.sync_shared_windows();
        register_cep_functions(&self.shared_state, context);
    }

    /// Alias for [`Self::bind_to_context`].
    pub fn attach_to_context(&self, context: &mut DataContext) {
        self.bind_to_context(context);
    }

    /// Increments the dead-letter / late-event counter on this stream.
    pub fn record_dead_letter(&self) {
        self.write_shared().dead_letter_count += 1;
    }

    /// Total count of dead-letter or late events observed by this stream.
    #[must_use]
    pub fn dead_letter_count(&self) -> u64 {
        self.read_shared().dead_letter_count
    }

    /// Returns all events emitted via GRL `CEPEmitEvent` / `EmitEvent`.
    #[must_use]
    pub fn emitted_events(&self) -> Vec<RuleEvent> {
        self.read_shared().emitted_events.clone()
    }

    /// Drains and returns all events emitted via GRL `CEPEmitEvent` / `EmitEvent`.
    #[must_use]
    pub fn drain_emitted_events(&self) -> Vec<RuleEvent> {
        std::mem::take(&mut self.write_shared().emitted_events)
    }

    /// Sets the callback invoked whenever an event is ingested.
    pub fn set_on_event_ingested<F: Fn(&RuleEvent) + Send + Sync + 'static>(&mut self, hook: F) {
        self.on_event_ingested = Some(Box::new(hook));
    }

    /// Sets the callback invoked whenever events are evicted from a window.
    pub fn set_on_events_evicted<F: Fn(&str, &[RuleEvent]) + Send + Sync + 'static>(
        &mut self,
        hook: F,
    ) {
        self.on_events_evicted = Some(Box::new(hook));
    }

    /// Advances the stream's watermark by observing an event or watermark timestamp.
    pub fn advance_watermark(&mut self, timestamp: SystemTime) -> Option<Watermark> {
        let maybe_wm = self.watermark_generator.on_event(timestamp);
        if let Some(wm) = maybe_wm {
            self.propagate_watermark(wm);
            self.sync_shared_windows();
        }
        maybe_wm
    }

    /// Returns the current stream watermark.
    #[must_use]
    pub fn current_watermark(&self) -> Watermark {
        self.watermark_generator.current_watermark()
    }

    /// Clears all windows, pattern matchers, and shared telemetry on this stream.
    pub fn clear(&mut self) {
        for window in self.windows.values_mut() {
            window.clear();
        }
        let mut guard = self.write_shared();
        for matcher in guard.patterns.values() {
            matcher.reset();
        }
        guard.window_snapshots.clear();
        guard.window_events.clear();
        guard.emitted_events.clear();
    }

    fn propagate_watermark(&mut self, wm: Watermark) -> (usize, bool) {
        let mut total_evicted = 0;
        let mut had_eviction = false;
        for (w_id, window) in &mut self.windows {
            let wm_evicted = window.advance_watermark(wm);
            if !wm_evicted.is_empty() {
                had_eviction = true;
                total_evicted += wm_evicted.len();
                if let Some(hook) = &self.on_events_evicted {
                    hook(w_id, &wm_evicted);
                }
            }
        }
        for matcher in self.read_shared().patterns.values() {
            matcher.advance_watermark(wm);
        }
        self.write_shared().current_watermark = Some(wm);
        (total_evicted, had_eviction)
    }

    fn sync_shared_windows(&self) {
        let mut guard = self.write_shared();
        for (w_id, window) in &self.windows {
            guard
                .window_snapshots
                .insert(w_id.clone(), window.snapshot());
            guard.window_events.insert(w_id.clone(), window.events());
        }
    }

    /// Ingests a temporal event, routing to matching windows and optionally firing rules.
    ///
    /// # Errors
    /// Returns [`crate::error::StreamError`] if rule execution fails.
    pub fn ingest(
        &mut self,
        event: &RuleEvent,
        engine: Option<&RuleEngine>,
        kb: Option<&KnowledgeBase>,
        context: Option<&mut DataContext>,
    ) -> Result<IngestResult> {
        let event_id = event.id.clone();
        let prev_wm = self.watermark_generator.current_watermark();
        if prev_wm != Watermark::DISTANT_PAST && event.timestamp < prev_wm.timestamp {
            self.record_dead_letter();
        }
        if let Some(hook) = &self.on_event_ingested {
            hook(event);
        }

        let mut total_evicted = 0;
        let mut had_eviction = false;
        for (w_id, window) in &mut self.windows {
            if window.stream_id().is_empty() || window.stream_id() == event.stream_id {
                let evicted = window.ingest(event.clone());
                if !evicted.is_empty() {
                    had_eviction = true;
                    total_evicted += evicted.len();
                    if let Some(hook) = &self.on_events_evicted {
                        hook(w_id, &evicted);
                    }
                }
            }
        }
        for matcher in self.read_shared().patterns.values() {
            let _ = matcher.ingest(event);
        }
        if let Some(wm) = self.watermark_generator.on_event(event.timestamp) {
            let (wm_evicted, wm_had) = self.propagate_watermark(wm);
            total_evicted += wm_evicted;
            had_eviction |= wm_had;
        }
        self.write_shared().last_event_timestamp = Some(event.timestamp);
        self.sync_shared_windows();

        let mut rules_fired = 0;
        let should_trigger = match self.trigger_policy {
            StreamTriggerPolicy::OnEveryEvent => true,
            StreamTriggerPolicy::OnWindowEviction => had_eviction,
            StreamTriggerPolicy::Manual => false,
        };
        if should_trigger {
            if let (Some(eng), Some(kbase), Some(ctx)) = (engine, kb, context) {
                self.bind_to_context(ctx);
                ctx.insert("Event", event.to_fact_value());
                rules_fired = eng.execute(kbase, ctx)?.fired_rules.len();
            }
        }

        Ok(IngestResult {
            event_id,
            total_evicted,
            current_watermark: self.watermark_generator.current_watermark(),
            rules_fired,
        })
    }
}
