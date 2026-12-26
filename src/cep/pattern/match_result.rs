// Copyright (c) 2026 the Sarita project authors

//! Representation of a detected complex event sequence pattern match.

use crate::cep::event::RuleEvent;
use crate::model::fact_value::FactValue;
use std::collections::HashMap;
use std::time::{Duration, SystemTime};

/// Represents a successfully detected complex event sequence pattern.
#[derive(Debug, Clone, PartialEq)]
pub struct PatternMatch {
    /// Unique identifier for this match instance.
    id: String,
    /// Identifier of the pattern that produced this match.
    pattern_id: String,
    /// Human-readable pattern name.
    pattern_name: String,
    /// Stream partition key.
    partition_key: String,
    /// All matched events, indexed by stage name.
    events: HashMap<String, RuleEvent>,
    /// Chronological list of all matched events per stage.
    stage_history: HashMap<String, Vec<RuleEvent>>,
    /// Timestamp of the earliest event in this sequence.
    first_event_timestamp: SystemTime,
    /// Timestamp of the final event that completed the sequence.
    last_event_timestamp: SystemTime,
    /// Time at which the pattern match was detected.
    matched_at: SystemTime,
    /// Total duration elapsed between first and last events.
    duration: Duration,
}

impl PatternMatch {
    /// Creates a new completed pattern match.
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: impl Into<String>,
        pattern_id: impl Into<String>,
        pattern_name: impl Into<String>,
        partition_key: impl Into<String>,
        events: HashMap<String, RuleEvent>,
        stage_history: HashMap<String, Vec<RuleEvent>>,
        first_event_timestamp: SystemTime,
        last_event_timestamp: SystemTime,
        matched_at: SystemTime,
    ) -> Self {
        let duration = last_event_timestamp
            .duration_since(first_event_timestamp)
            .unwrap_or(Duration::ZERO);

        Self {
            id: id.into(),
            pattern_id: pattern_id.into(),
            pattern_name: pattern_name.into(),
            partition_key: partition_key.into(),
            events,
            stage_history,
            first_event_timestamp,
            last_event_timestamp,
            matched_at,
            duration,
        }
    }

    /// Match ID.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Pattern ID.
    #[must_use]
    pub fn pattern_id(&self) -> &str {
        &self.pattern_id
    }

    /// Pattern Name.
    #[must_use]
    pub fn pattern_name(&self) -> &str {
        &self.pattern_name
    }

    /// Partition key.
    #[must_use]
    pub fn partition_key(&self) -> &str {
        &self.partition_key
    }

    /// Matched events map.
    #[must_use]
    pub fn events(&self) -> &HashMap<String, RuleEvent> {
        &self.events
    }

    /// Stage history map.
    #[must_use]
    pub fn stage_history(&self) -> &HashMap<String, Vec<RuleEvent>> {
        &self.stage_history
    }

    /// Duration between first and last events.
    #[must_use]
    pub const fn duration(&self) -> Duration {
        self.duration
    }

    /// First event timestamp.
    #[must_use]
    pub const fn first_event_timestamp(&self) -> SystemTime {
        self.first_event_timestamp
    }

    /// Last event timestamp.
    #[must_use]
    pub const fn last_event_timestamp(&self) -> SystemTime {
        self.last_event_timestamp
    }

    /// Matched at processing timestamp.
    #[must_use]
    pub const fn matched_at(&self) -> SystemTime {
        self.matched_at
    }

    /// Returns the matched event for a stage name.
    #[must_use]
    pub fn event(&self, stage: &str) -> Option<&RuleEvent> {
        self.events.get(stage)
    }

    /// Returns all matched events for a repeated stage.
    #[must_use]
    pub fn all_events(&self, stage: &str) -> &[RuleEvent] {
        self.stage_history
            .get(stage)
            .map_or(&[], |vec| vec.as_slice())
    }

    /// Accesses a field from a stage's event payload.
    #[must_use]
    pub fn value(&self, stage: &str, field: &str) -> Option<&FactValue> {
        self.events.get(stage).and_then(|ev| ev.get(field))
    }

    /// Converts this pattern match into an engine-compatible dictionary fact value.
    #[must_use]
    pub fn to_fact_value(&self) -> FactValue {
        let mut obj = HashMap::new();
        obj.insert("id".to_string(), FactValue::String(self.id.clone()));
        obj.insert(
            "patternId".to_string(),
            FactValue::String(self.pattern_id.clone()),
        );
        obj.insert(
            "patternName".to_string(),
            FactValue::String(self.pattern_name.clone()),
        );
        obj.insert(
            "partitionKey".to_string(),
            FactValue::String(self.partition_key.clone()),
        );
        obj.insert(
            "durationMs".to_string(),
            FactValue::Integer(i64::try_from(self.duration.as_millis()).unwrap_or(i64::MAX)),
        );

        let mut events_map = HashMap::new();
        for (stage, ev) in &self.events {
            events_map.insert(stage.clone(), ev.to_fact_value());
        }
        obj.insert("events".to_string(), FactValue::Object(events_map.clone()));
        obj.insert("Events".to_string(), FactValue::Object(events_map));

        let mut history_map = HashMap::new();
        for (stage, list) in &self.stage_history {
            let arr = list.iter().map(RuleEvent::to_fact_value).collect();
            history_map.insert(stage.clone(), FactValue::Array(arr));
        }
        obj.insert(
            "stageHistory".to_string(),
            FactValue::Object(history_map.clone()),
        );
        obj.insert("History".to_string(), FactValue::Object(history_map));

        FactValue::Object(obj)
    }
}
