// Copyright (c) 2026 the Sarita project authors

//! Active hypothesis state within the Non-Deterministic Finite Automaton (NFA).

use crate::cep::event::RuleEvent;
use std::collections::HashMap;
use std::time::SystemTime;

/// An active hypothesis in the NFA tracking a partial sequence match.
#[derive(Debug, Clone, PartialEq)]
pub struct PatternRun {
    /// Unique identifier for this run.
    run_id: u64,
    /// The index of the most recently matched stage.
    current_stage_index: usize,
    /// Repetition count of matches satisfied for the current stage.
    current_stage_count: usize,
    /// Latest matched events captured so far, keyed by stage name.
    matched_events: HashMap<String, RuleEvent>,
    /// Chronological list of all matched events per stage.
    stage_history: HashMap<String, Vec<RuleEvent>>,
    /// Event-time timestamp of the first stage event.
    start_time: SystemTime,
    /// Absolute event-time expiration deadline (`start_time + pattern.window`).
    expires_at: SystemTime,
    /// Partition key under which this run is tracked.
    partition_key: String,
}

impl PatternRun {
    /// Creates a new pattern run hypothesis.
    #[must_use]
    pub fn new(
        run_id: u64,
        stage_name: &str,
        event: RuleEvent,
        expires_at: SystemTime,
        partition_key: impl Into<String>,
    ) -> Self {
        let start_time = event.timestamp();
        let mut matched_events = HashMap::new();
        matched_events.insert(stage_name.to_string(), event.clone());

        let mut stage_history = HashMap::new();
        stage_history.insert(stage_name.to_string(), vec![event]);

        Self {
            run_id,
            current_stage_index: 0,
            current_stage_count: 1,
            matched_events,
            stage_history,
            start_time,
            expires_at,
            partition_key: partition_key.into(),
        }
    }

    /// Unique run ID.
    #[must_use]
    pub const fn run_id(&self) -> u64 {
        self.run_id
    }

    /// Current stage index.
    #[must_use]
    pub const fn current_stage_index(&self) -> usize {
        self.current_stage_index
    }

    /// Current stage occurrence count.
    #[must_use]
    pub const fn current_stage_count(&self) -> usize {
        self.current_stage_count
    }

    /// Matched events map (keyed by stage name).
    #[must_use]
    pub fn matched_events(&self) -> &HashMap<String, RuleEvent> {
        &self.matched_events
    }

    /// Full stage history map.
    #[must_use]
    pub fn stage_history(&self) -> &HashMap<String, Vec<RuleEvent>> {
        &self.stage_history
    }

    /// Start timestamp of first event.
    #[must_use]
    pub const fn start_time(&self) -> SystemTime {
        self.start_time
    }

    /// Absolute expiration timestamp.
    #[must_use]
    pub const fn expires_at(&self) -> SystemTime {
        self.expires_at
    }

    /// Partition key.
    #[must_use]
    pub fn partition_key(&self) -> &str {
        &self.partition_key
    }

    /// Loops on the current stage by consuming another matching event.
    pub fn loop_current_stage(&mut self, stage_name: &str, event: RuleEvent) {
        self.current_stage_count += 1;
        self.matched_events
            .insert(stage_name.to_string(), event.clone());
        self.stage_history
            .entry(stage_name.to_string())
            .or_default()
            .push(event);
    }

    /// Advances this run to a subsequent stage.
    pub fn advance_to_stage(
        &mut self,
        next_stage_index: usize,
        stage_name: &str,
        event: RuleEvent,
    ) {
        self.current_stage_index = next_stage_index;
        self.current_stage_count = 1;
        self.matched_events
            .insert(stage_name.to_string(), event.clone());
        self.stage_history
            .entry(stage_name.to_string())
            .or_default()
            .push(event);
    }
}
