// Copyright (c) 2026 the Sarita project authors

//! Representation of scheduled timers and alarm metadata.

use crate::error::{Result, StreamError};
use crate::model::fact_value::FactValue;
use std::collections::HashMap;
use std::time::{Duration, SystemTime};

/// An entry describing a scheduled timer or periodic alarm.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleTimerEntry {
    /// Unique identifier for this timer.
    pub id: String,
    /// Duration of delay or periodic interval.
    pub duration: Duration,
    /// Event category or type asserted upon expiration.
    pub event_type: String,
    /// Whether this timer repeats periodically.
    pub is_repeating: bool,
    /// Timestamp when this timer was armed.
    pub scheduled_at: SystemTime,
    /// Target timestamp when this timer will fire.
    pub fires_at: SystemTime,
}

impl RuleTimerEntry {
    /// Creates a new timer entry.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        duration: Duration,
        event_type: impl Into<String>,
        is_repeating: bool,
        scheduled_at: SystemTime,
        fires_at: SystemTime,
    ) -> Self {
        Self {
            id: id.into(),
            duration,
            event_type: event_type.into(),
            is_repeating,
            scheduled_at,
            fires_at,
        }
    }

    /// Converts this timer's expiration into an `Event` fact object for working memory.
    #[must_use]
    pub fn as_event_fact(&self) -> FactValue {
        let mut map = HashMap::new();
        map.insert(
            "Type".to_string(),
            FactValue::String(self.event_type.clone()),
        );
        map.insert("TimerId".to_string(), FactValue::String(self.id.clone()));
        map.insert("Handled".to_string(), FactValue::Boolean(false));
        FactValue::Object(map)
    }
}

#[allow(clippy::cast_precision_loss)]
pub(crate) fn parse_timer_args(
    args: &[FactValue],
    fn_name: &str,
) -> Result<(String, Duration, String)> {
    if args.len() < 2 {
        return Err(StreamError::EvaluationError(format!(
            "{fn_name} requires 2 or 3 arguments: (id, seconds[, eventType])"
        )));
    }
    let id = args[0]
        .as_str()
        .ok_or_else(|| StreamError::EvaluationError(format!("{fn_name} id must be string")))?
        .to_string();
    let secs = match &args[1] {
        FactValue::Integer(i) => *i as f64,
        FactValue::Real(r) => *r,
        _ => {
            return Err(StreamError::EvaluationError(format!(
                "{fn_name} duration must be numeric"
            )));
        }
    };
    if secs < 0.0 || secs.is_nan() {
        return Err(StreamError::EvaluationError(format!(
            "{fn_name} duration must be non-negative"
        )));
    }
    let event_type = args
        .get(2)
        .and_then(FactValue::as_str)
        .unwrap_or("TimerExpired")
        .to_string();
    Ok((id, Duration::from_secs_f64(secs), event_type))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_entry_fact_creation() {
        let now = SystemTime::UNIX_EPOCH;
        let entry = RuleTimerEntry::new(
            "T1",
            Duration::from_secs(5),
            "Heartbeat",
            false,
            now,
            now + Duration::from_secs(5),
        );
        assert_eq!(entry.id, "T1");
        assert_eq!(entry.duration, Duration::from_secs(5));
        let fact = entry.as_event_fact();
        if let FactValue::Object(map) = fact {
            assert_eq!(
                map.get("Type"),
                Some(&FactValue::String("Heartbeat".into()))
            );
            assert_eq!(map.get("TimerId"), Some(&FactValue::String("T1".into())));
            assert_eq!(map.get("Handled"), Some(&FactValue::Boolean(false)));
        } else {
            panic!("Expected object fact");
        }
    }
}
