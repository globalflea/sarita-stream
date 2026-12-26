// Copyright (c) 2026 the Sarita project authors

//! Zero-copy and fluent event payload transformations, renaming, and context enrichment.

use crate::cep::RuleEvent;
use crate::model::{DataContext, FactValue};
use std::collections::{HashMap, HashSet};

/// Type alias for dynamic fact extraction closures.
pub type DynamicFactExtractor = dyn Fn(&RuleEvent) -> Option<FactValue>;

/// Type alias for attribute name and dynamic extraction closure pairs.
pub type DynamicFieldMapping<'a> = (&'a str, &'a DynamicFactExtractor);

/// Extension trait equipping [`RuleEvent`] with in-flight streaming ETL projection methods.
pub trait EventProjectionExt {
    /// Reshapes this event's payload by evaluating dynamic transformation closures for each target key.
    #[must_use]
    fn projecting(&self, mapping: &[DynamicFieldMapping<'_>]) -> RuleEvent;

    /// Replaces this event's payload with a static dictionary of attribute keys and values.
    #[must_use]
    fn projecting_static(&self, fields: HashMap<String, FactValue>) -> RuleEvent;

    /// Renames specified payload attribute keys while preserving their values and unmentioned keys.
    #[must_use]
    fn renaming_keys(&self, renames: &[(&str, &str)]) -> RuleEvent;

    /// Removes the specified attribute keys from this event's payload.
    #[must_use]
    fn dropping_keys(&self, keys: &[&str]) -> RuleEvent;

    /// Enriches this event's payload with additional attribute key-value pairs.
    #[must_use]
    fn enriching(&self, attributes: &[(&str, FactValue)], overwrite: bool) -> RuleEvent;

    /// Enriches this event's payload with facts resolved from a [`DataContext`].
    #[must_use]
    fn enriching_from_context(
        &self,
        context: &DataContext,
        fact_keys: Option<&[&str]>,
        overwrite: bool,
    ) -> RuleEvent;

    /// Returns a copy of this event with a modified `event_type` discriminator.
    #[must_use]
    fn with_event_type(&self, new_type: impl Into<String>) -> RuleEvent;

    /// Returns a copy of this event with a modified `stream_id` partition identifier.
    #[must_use]
    fn with_stream_id(&self, new_stream_id: impl Into<String>) -> RuleEvent;
}

impl EventProjectionExt for RuleEvent {
    fn projecting(&self, mapping: &[DynamicFieldMapping<'_>]) -> RuleEvent {
        let mut new_payload = HashMap::with_capacity(mapping.len());
        for (key, transform) in mapping {
            if let Some(val) = transform(self) {
                new_payload.insert((*key).to_string(), val);
            }
        }
        RuleEvent {
            id: self.id.clone(),
            stream_id: self.stream_id.clone(),
            event_type: self.event_type.clone(),
            timestamp: self.timestamp,
            ingested_at: self.ingested_at,
            payload: new_payload,
        }
    }

    fn projecting_static(&self, fields: HashMap<String, FactValue>) -> RuleEvent {
        RuleEvent {
            id: self.id.clone(),
            stream_id: self.stream_id.clone(),
            event_type: self.event_type.clone(),
            timestamp: self.timestamp,
            ingested_at: self.ingested_at,
            payload: fields,
        }
    }

    fn renaming_keys(&self, renames: &[(&str, &str)]) -> RuleEvent {
        let mut updated = self.payload.clone();
        let mut staged = Vec::with_capacity(renames.len());
        for (old_key, new_key) in renames {
            if let Some(val) = self.payload.get(*old_key) {
                updated.remove(*old_key);
                staged.push(((*new_key).to_string(), val.clone()));
            }
        }
        for (new_key, val) in staged {
            updated.insert(new_key, val);
        }
        RuleEvent {
            id: self.id.clone(),
            stream_id: self.stream_id.clone(),
            event_type: self.event_type.clone(),
            timestamp: self.timestamp,
            ingested_at: self.ingested_at,
            payload: updated,
        }
    }

    fn dropping_keys(&self, keys: &[&str]) -> RuleEvent {
        let key_set: HashSet<&str> = keys.iter().copied().collect();
        let mut updated = self.payload.clone();
        updated.retain(|k, _| !key_set.contains(k.as_str()));
        RuleEvent {
            id: self.id.clone(),
            stream_id: self.stream_id.clone(),
            event_type: self.event_type.clone(),
            timestamp: self.timestamp,
            ingested_at: self.ingested_at,
            payload: updated,
        }
    }

    fn enriching(&self, attributes: &[(&str, FactValue)], overwrite: bool) -> RuleEvent {
        let mut updated = self.payload.clone();
        for (k, v) in attributes {
            if overwrite || !updated.contains_key(*k) {
                updated.insert((*k).to_string(), v.clone());
            }
        }
        RuleEvent {
            id: self.id.clone(),
            stream_id: self.stream_id.clone(),
            event_type: self.event_type.clone(),
            timestamp: self.timestamp,
            ingested_at: self.ingested_at,
            payload: updated,
        }
    }

    fn enriching_from_context(
        &self,
        context: &DataContext,
        fact_keys: Option<&[&str]>,
        overwrite: bool,
    ) -> RuleEvent {
        if let Some(keys) = fact_keys {
            let mut additional = Vec::new();
            for key in keys {
                if let Some(fact) = context.get(key) {
                    additional.push((*key, fact.clone()));
                }
            }
            self.enriching(&additional, overwrite)
        } else {
            let facts = context.all_facts();
            let refs: Vec<(&str, FactValue)> =
                facts.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
            self.enriching(&refs, overwrite)
        }
    }

    fn with_event_type(&self, new_type: impl Into<String>) -> RuleEvent {
        RuleEvent {
            id: self.id.clone(),
            stream_id: self.stream_id.clone(),
            event_type: new_type.into(),
            timestamp: self.timestamp,
            ingested_at: self.ingested_at,
            payload: self.payload.clone(),
        }
    }

    fn with_stream_id(&self, new_stream_id: impl Into<String>) -> RuleEvent {
        RuleEvent {
            id: self.id.clone(),
            stream_id: new_stream_id.into(),
            event_type: self.event_type.clone(),
            timestamp: self.timestamp,
            ingested_at: self.ingested_at,
            payload: self.payload.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    #[test]
    fn test_event_projection_operations() {
        let mut payload = HashMap::new();
        payload.insert("a".into(), FactValue::Integer(10));
        payload.insert("b".into(), FactValue::Real(20.5));
        payload.insert("c".into(), FactValue::String("drop_me".into()));

        let event = RuleEvent::new("e1", "s1", "TEST", SystemTime::UNIX_EPOCH, payload);

        // Renaming and dropping
        let step1 = event.renaming_keys(&[("a", "alpha")]).dropping_keys(&["c"]);
        assert_eq!(step1.payload.get("alpha"), Some(&FactValue::Integer(10)));
        assert!(!step1.payload.contains_key("a"));
        assert!(!step1.payload.contains_key("c"));
        assert_eq!(step1.payload.get("b"), Some(&FactValue::Real(20.5)));

        // Enriching
        let step2 = step1.enriching(&[("flag", FactValue::Boolean(true))], true);
        assert_eq!(step2.payload.get("flag"), Some(&FactValue::Boolean(true)));

        // Closure projecting
        let step3 = event.projecting(&[
            ("doubled_a", &|e| {
                e.int("a").map(|v| FactValue::Integer(v * 2))
            }),
            ("type", &|e| {
                Some(FactValue::String(e.event_type().to_string()))
            }),
        ]);
        assert_eq!(
            step3.payload.get("doubled_a"),
            Some(&FactValue::Integer(20))
        );
        assert_eq!(
            step3.payload.get("type"),
            Some(&FactValue::String("TEST".into()))
        );
        assert!(!step3.payload.contains_key("b"));

        // Mutation of type and stream
        let step4 = event
            .with_event_type("MUTATED")
            .with_stream_id("NEW_STREAM");
        assert_eq!(step4.event_type(), "MUTATED");
        assert_eq!(step4.stream_id(), "NEW_STREAM");
    }
}
