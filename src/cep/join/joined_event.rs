// Copyright (c) 2026 the Sarita project authors

//! Representation of a correlated joined event resulting from a temporal join.

use super::types::TemporalJoinType;
use crate::cep::event::RuleEvent;
use crate::model::fact_value::FactValue;
use std::collections::HashMap;
use std::time::SystemTime;

/// Represents the correlated result of a temporal join between two event streams.
#[derive(Debug, Clone, PartialEq)]
pub struct JoinedRuleEvent {
    /// Unique identifier for this joined event.
    id: String,
    /// Identifier of the temporal join operator that produced this match.
    join_id: String,
    /// Join semantics.
    join_type: TemporalJoinType,
    /// Event from Left stream (or `None` for unmatched Right outer record).
    left_event: Option<RuleEvent>,
    /// Event from Right stream (or `None` for unmatched Left outer record).
    right_event: Option<RuleEvent>,
    /// Partition key on which events were correlated.
    join_key: Option<String>,
    /// Authoritative event-time timestamp of the join.
    timestamp: SystemTime,
    /// Processing-time timestamp when match was produced.
    matched_at: SystemTime,
    /// Consolidated attribute payload with `left_` and `right_` key prefixes.
    payload: HashMap<String, FactValue>,
}

impl JoinedRuleEvent {
    /// Creates a new joined event.
    ///
    /// # Panics
    ///
    /// Panics if both `left_event` and `right_event` are `None`.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        join_id: impl Into<String>,
        join_type: TemporalJoinType,
        left_event: Option<RuleEvent>,
        right_event: Option<RuleEvent>,
        join_key: Option<String>,
        matched_at: SystemTime,
    ) -> Self {
        assert!(
            left_event.is_some() || right_event.is_some(),
            "At least one event (left or right) must be present in a JoinedRuleEvent"
        );

        let timestamp = match (&left_event, &right_event) {
            (Some(l), Some(r)) => std::cmp::max(l.timestamp(), r.timestamp()),
            (Some(l), None) => l.timestamp(),
            (None, Some(r)) => r.timestamp(),
            (None, None) => unreachable!(),
        };

        let mut payload = HashMap::new();
        if let Some(left) = &left_event {
            for (k, v) in left.payload() {
                payload.insert(format!("left_{k}"), v.clone());
            }
        }
        if let Some(right) = &right_event {
            for (k, v) in right.payload() {
                payload.insert(format!("right_{k}"), v.clone());
            }
        }

        Self {
            id: id.into(),
            join_id: join_id.into(),
            join_type,
            left_event,
            right_event,
            join_key,
            timestamp,
            matched_at,
            payload,
        }
    }

    /// Event ID.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Join operator ID.
    #[must_use]
    pub fn join_id(&self) -> &str {
        &self.join_id
    }

    /// Join semantics.
    #[must_use]
    pub const fn join_type(&self) -> TemporalJoinType {
        self.join_type
    }

    /// Left event reference.
    #[must_use]
    pub fn left_event(&self) -> Option<&RuleEvent> {
        self.left_event.as_ref()
    }

    /// Right event reference.
    #[must_use]
    pub fn right_event(&self) -> Option<&RuleEvent> {
        self.right_event.as_ref()
    }

    /// Join key.
    #[must_use]
    pub fn join_key(&self) -> Option<&str> {
        self.join_key.as_deref()
    }

    /// Event-time timestamp.
    #[must_use]
    pub const fn timestamp(&self) -> SystemTime {
        self.timestamp
    }

    /// Processing-time match timestamp.
    #[must_use]
    pub const fn matched_at(&self) -> SystemTime {
        self.matched_at
    }

    /// Merged attributes payload.
    #[must_use]
    pub fn payload(&self) -> &HashMap<String, FactValue> {
        &self.payload
    }

    /// Indicates whether both left and right events are present (inner match).
    #[must_use]
    pub const fn is_matched(&self) -> bool {
        self.left_event.is_some() && self.right_event.is_some()
    }

    /// Serializes this joined event into an engine-compatible dictionary fact.
    #[must_use]
    pub fn to_fact_value(&self) -> FactValue {
        let mut obj = self.payload.clone();
        obj.insert("id".to_string(), FactValue::String(self.id.clone()));
        obj.insert(
            "joinId".to_string(),
            FactValue::String(self.join_id.clone()),
        );
        obj.insert(
            "joinType".to_string(),
            FactValue::String(self.join_type.as_str().to_string()),
        );
        obj.insert(
            "isMatched".to_string(),
            FactValue::Boolean(self.is_matched()),
        );
        obj.insert("matched".to_string(), FactValue::Boolean(self.is_matched()));

        if let Some(key) = &self.join_key {
            obj.insert("joinKey".to_string(), FactValue::String(key.clone()));
        }

        if let Some(left) = &self.left_event {
            obj.insert("left".to_string(), left.to_fact_value());
        }
        if let Some(right) = &self.right_event {
            obj.insert("right".to_string(), right.to_fact_value());
        }

        FactValue::Object(obj)
    }
}
