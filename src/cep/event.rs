// Copyright (c) 2026 the Sarita project authors

//! Immutable temporal event model for Complex Event Processing (CEP).

use crate::model::fact_value::FactValue;
use std::collections::HashMap;
use std::time::SystemTime;

/// Represents an immutable, timestamped event in a Complex Event Processing (CEP) stream.
#[derive(Debug, Clone, PartialEq)]
pub struct RuleEvent {
    /// Unique event identifier.
    pub id: String,
    /// Stream partition or topic identifier.
    pub stream_id: String,
    /// Discriminator identifying the type of event.
    pub event_type: String,
    /// Event-time when the physical event occurred.
    pub timestamp: SystemTime,
    /// Processing-time when the engine ingested the event.
    pub ingested_at: SystemTime,
    /// Payload attributes associated with this event.
    pub payload: HashMap<String, FactValue>,
}

impl RuleEvent {
    /// Creates a new immutable temporal event using `timestamp` for deterministic `ingested_at`.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        stream_id: impl Into<String>,
        event_type: impl Into<String>,
        timestamp: SystemTime,
        payload: HashMap<String, FactValue>,
    ) -> Self {
        Self {
            id: id.into(),
            stream_id: stream_id.into(),
            event_type: event_type.into(),
            timestamp,
            ingested_at: timestamp,
            payload,
        }
    }

    /// Sets an explicit event-time timestamp on this event.
    #[must_use]
    pub const fn with_timestamp(mut self, timestamp: SystemTime) -> Self {
        self.timestamp = timestamp;
        self
    }

    /// Sets an explicit ingestion timestamp on this event.
    #[must_use]
    pub const fn with_ingested_at(mut self, ingested_at: SystemTime) -> Self {
        self.ingested_at = ingested_at;
        self
    }

    /// Event unique ID.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Stream identifier.
    #[must_use]
    pub fn stream_id(&self) -> &str {
        &self.stream_id
    }

    /// Event discriminator type.
    #[must_use]
    pub fn event_type(&self) -> &str {
        &self.event_type
    }

    /// Event timestamp.
    #[must_use]
    pub const fn timestamp(&self) -> SystemTime {
        self.timestamp
    }

    /// Event payload attributes map.
    #[must_use]
    pub const fn payload(&self) -> &HashMap<String, FactValue> {
        &self.payload
    }

    /// Accesses a payload attribute by name.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&FactValue> {
        self.payload.get(key)
    }

    /// Accesses a floating-point numeric attribute from the payload.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn double(&self, key: &str) -> Option<f64> {
        match self.payload.get(key)? {
            FactValue::Real(r) => Some(*r),
            FactValue::Integer(i) => Some(*i as f64),
            _ => None,
        }
    }

    /// Accesses an integer numeric attribute from the payload.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn int(&self, key: &str) -> Option<i64> {
        match self.payload.get(key)? {
            FactValue::Integer(i) => Some(*i),
            FactValue::Real(r) => Some(*r as i64),
            _ => None,
        }
    }

    /// Accesses a string attribute from the payload.
    #[must_use]
    pub fn string(&self, key: &str) -> Option<&str> {
        match self.payload.get(key)? {
            FactValue::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    /// Accesses a boolean attribute from the payload.
    #[must_use]
    pub fn bool(&self, key: &str) -> Option<bool> {
        match self.payload.get(key)? {
            FactValue::Boolean(b) => Some(*b),
            _ => None,
        }
    }

    /// Returns latitude if present in the payload.
    #[must_use]
    pub fn latitude(&self) -> Option<f64> {
        self.double("latitude")
            .or_else(|| self.double("lat"))
            .or_else(|| self.double("Latitude"))
            .or_else(|| self.double("Lat"))
    }

    /// Returns longitude if present in the payload.
    #[must_use]
    pub fn longitude(&self) -> Option<f64> {
        self.double("longitude")
            .or_else(|| self.double("lon"))
            .or_else(|| self.double("lng"))
            .or_else(|| self.double("Longitude"))
            .or_else(|| self.double("Lon"))
    }

    /// Returns altitude if present in the payload.
    #[must_use]
    pub fn altitude(&self) -> Option<f64> {
        self.double("altitude")
            .or_else(|| self.double("alt"))
            .or_else(|| self.double("Altitude"))
            .or_else(|| self.double("Alt"))
    }

    /// Converts this event into a [`FactValue::Object`] for rule engine working memory.
    #[must_use]
    pub fn to_fact_value(&self) -> FactValue {
        let mut map = self.payload.clone();
        map.insert("Id".to_string(), FactValue::String(self.id.clone()));
        map.insert("id".to_string(), FactValue::String(self.id.clone()));
        map.insert(
            "StreamId".to_string(),
            FactValue::String(self.stream_id.clone()),
        );
        map.insert(
            "streamId".to_string(),
            FactValue::String(self.stream_id.clone()),
        );
        map.insert(
            "Type".to_string(),
            FactValue::String(self.event_type.clone()),
        );
        map.insert(
            "type".to_string(),
            FactValue::String(self.event_type.clone()),
        );
        map.insert(
            "EventType".to_string(),
            FactValue::String(self.event_type.clone()),
        );
        map.insert(
            "eventType".to_string(),
            FactValue::String(self.event_type.clone()),
        );

        let dur = self
            .timestamp
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or_default();
        map.insert("Timestamp".to_string(), FactValue::Real(dur.as_secs_f64()));
        map.insert("timestamp".to_string(), FactValue::Real(dur.as_secs_f64()));
        map.insert(
            "Payload".to_string(),
            FactValue::Object(self.payload.clone()),
        );
        map.insert(
            "payload".to_string(),
            FactValue::Object(self.payload.clone()),
        );

        FactValue::Object(map)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rule_event_accessors_and_fact_conversion() {
        let mut payload = HashMap::new();
        payload.insert("Pressure".into(), FactValue::Real(12.5));
        payload.insert("Count".into(), FactValue::Integer(42));
        payload.insert("Status".into(), FactValue::String("OK".into()));
        payload.insert("Active".into(), FactValue::Boolean(true));

        let now = SystemTime::UNIX_EPOCH;
        let event = RuleEvent::new("E1", "Sensors", "Telemetry", now, payload);

        assert_eq!(event.double("Pressure"), Some(12.5));
        assert_eq!(event.int("Count"), Some(42));
        assert_eq!(event.string("Status"), Some("OK"));
        assert_eq!(event.bool("Active"), Some(true));

        let fact = event.to_fact_value();
        if let FactValue::Object(map) = fact {
            assert_eq!(map.get("Id"), Some(&FactValue::String("E1".into())));
            assert_eq!(
                map.get("StreamId"),
                Some(&FactValue::String("Sensors".into()))
            );
        } else {
            panic!("Expected Object FactValue");
        }
    }
}
