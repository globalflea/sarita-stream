// Copyright (c) 2026 the Sarita project authors

//! Declarative event schema contracts, validation, and Dead-Letter Queue (DLQ) policies.

use crate::cep::RuleEvent;
use crate::model::FactValue;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Expected data type for an attribute within an [`EventSchema`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ExpectedFactType {
    /// 64-bit signed integer.
    Integer,
    /// 64-bit IEEE 754 floating point.
    Real,
    /// Any numeric type (`Integer` or `Real`).
    Number,
    /// UTF-8 string.
    String,
    /// Boolean flag.
    Boolean,
    /// Timestamp / civil date.
    Date,
    /// Homogeneous or heterogeneous array.
    Array,
    /// Nested dictionary / object.
    Object,
    /// Any non-nil value.
    Any,
}

impl ExpectedFactType {
    /// Verifies whether a given [`FactValue`] satisfies this expected type.
    #[must_use]
    pub fn matches(&self, value: &FactValue) -> bool {
        if matches!(value, FactValue::Null) {
            return false;
        }
        match self {
            Self::Any => true,
            Self::Number => matches!(value, FactValue::Integer(_) | FactValue::Real(_)),
            Self::Integer => matches!(value, FactValue::Integer(_)),
            Self::Real => matches!(value, FactValue::Real(_)),
            Self::String => matches!(value, FactValue::String(_)),
            Self::Boolean => matches!(value, FactValue::Boolean(_)),
            Self::Date => matches!(value, FactValue::Date(_)),
            Self::Array => matches!(value, FactValue::Array(_)),
            Self::Object => matches!(value, FactValue::Object(_)),
        }
    }

    /// Descriptive name of the expected type.
    #[must_use]
    pub const fn type_name(&self) -> &'static str {
        match self {
            Self::Integer => "integer",
            Self::Real => "real",
            Self::Number => "number",
            Self::String => "string",
            Self::Boolean => "boolean",
            Self::Date => "date",
            Self::Array => "array",
            Self::Object => "object",
            Self::Any => "any",
        }
    }
}

/// Result of evaluating a [`RuleEvent`] against an [`EventSchema`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventValidationResult {
    /// The event is conformant with the schema.
    Valid,
    /// The event violates schema constraints with diagnostic reasons.
    Invalid {
        /// Diagnostic error messages detailing schema violations.
        reasons: Vec<String>,
    },
}

impl EventValidationResult {
    /// Returns `true` if this validation result represents a valid event.
    #[must_use]
    pub const fn is_valid(&self) -> bool {
        matches!(self, Self::Valid)
    }

    /// Returns the reasons slice if invalid, or an empty slice if valid.
    #[must_use]
    pub fn reasons(&self) -> &[String] {
        match self {
            Self::Valid => &[],
            Self::Invalid { reasons } => reasons.as_slice(),
        }
    }
}

/// Policy dictating how invalid events failing schema validation are routed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum DeadLetterPolicy {
    /// Discards invalid events silently without forwarding.
    #[default]
    Drop,
    /// Routes invalid events to a designated dead-letter stage in the topology.
    RouteToDeadLetter {
        /// The name of the topology stage receiving dead-letter events.
        stage: String,
    },
    /// Aborts pipeline execution and returns an error when an invalid event is encountered.
    FailPipeline,
}

/// Type alias for custom fact validation predicate closures.
pub type FactPredicate = Arc<dyn Fn(&FactValue) -> bool + Send + Sync>;

/// Declarative specification validating structural contracts on incoming streaming events.
#[derive(Clone, Default)]
pub struct EventSchema {
    /// Permitted event type discriminators. If `None`, any event type is allowed.
    pub permitted_event_types: Option<HashSet<String>>,
    /// Mandatory attribute keys and their expected types.
    pub required_fields: HashMap<String, ExpectedFactType>,
    /// Custom validation predicates evaluating specific attributes.
    pub custom_predicates: HashMap<String, FactPredicate>,
}

impl EventSchema {
    /// Creates a new empty [`EventSchema`].
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the permitted event types.
    #[must_use]
    pub fn with_permitted_event_types<I, S>(mut self, types: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.permitted_event_types = Some(types.into_iter().map(Into::into).collect());
        self
    }

    /// Adds a required field and its expected data type.
    #[must_use]
    pub fn with_required_field(
        mut self,
        field: impl Into<String>,
        expected_type: ExpectedFactType,
    ) -> Self {
        self.required_fields.insert(field.into(), expected_type);
        self
    }

    /// Adds a custom validation predicate for a specific attribute key.
    #[must_use]
    pub fn with_predicate<F>(mut self, field: impl Into<String>, predicate: F) -> Self
    where
        F: Fn(&FactValue) -> bool + Send + Sync + 'static,
    {
        self.custom_predicates
            .insert(field.into(), Arc::new(predicate));
        self
    }

    /// Validates an incoming [`RuleEvent`] against this schema.
    #[must_use]
    pub fn validate(&self, event: &RuleEvent) -> EventValidationResult {
        let mut errors = Vec::new();

        // 1. Verify event type if restricted
        if let Some(permitted) = &self.permitted_event_types {
            if !permitted.contains(event.event_type()) {
                errors.push(format!(
                    "Disallowed eventType '{}'. Permitted: {:?}",
                    event.event_type(),
                    permitted
                ));
            }
        }

        // 2. Verify required fields and types
        for (field, expected_type) in &self.required_fields {
            match event.payload().get(field) {
                None => {
                    errors.push(format!("Missing required field '{field}'"));
                }
                Some(val) if !expected_type.matches(val) => {
                    errors.push(format!(
                        "Field '{field}' expected type '{}', got '{:?}'",
                        expected_type.type_name(),
                        val
                    ));
                }
                Some(_) => {}
            }
        }

        // 3. Evaluate custom predicates
        for (field, predicate) in &self.custom_predicates {
            if let Some(val) = event.payload().get(field) {
                if !predicate(val) {
                    errors.push(format!("Custom predicate failed for field '{field}'"));
                }
            }
        }

        if errors.is_empty() {
            EventValidationResult::Valid
        } else {
            EventValidationResult::Invalid { reasons: errors }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::SystemTime;

    #[test]
    fn test_expected_fact_type_matching() {
        assert!(ExpectedFactType::Integer.matches(&FactValue::Integer(10)));
        assert!(!ExpectedFactType::Integer.matches(&FactValue::Real(10.5)));
        assert!(ExpectedFactType::Number.matches(&FactValue::Integer(10)));
        assert!(ExpectedFactType::Number.matches(&FactValue::Real(10.5)));
        assert!(ExpectedFactType::String.matches(&FactValue::String("test".into())));
        assert!(!ExpectedFactType::String.matches(&FactValue::Integer(10)));
        assert!(ExpectedFactType::Any.matches(&FactValue::Boolean(true)));
        assert!(!ExpectedFactType::Any.matches(&FactValue::Null));
    }

    #[test]
    fn test_event_schema_validation() {
        let schema = EventSchema::new()
            .with_permitted_event_types(["ORDER"])
            .with_required_field("userId", ExpectedFactType::String)
            .with_required_field("amount", ExpectedFactType::Number)
            .with_predicate("amount", |val| match val {
                FactValue::Real(r) => *r > 0.0,
                FactValue::Integer(i) => *i > 0,
                _ => false,
            });

        let mut payload = HashMap::new();
        payload.insert("userId".into(), FactValue::String("alice".into()));
        payload.insert("amount".into(), FactValue::Real(45.0));

        let valid_evt =
            RuleEvent::new("e1", "s1", "ORDER", SystemTime::UNIX_EPOCH, payload.clone());
        assert!(schema.validate(&valid_evt).is_valid());

        // Disallowed event type
        let bad_type_evt = RuleEvent::new("e2", "s1", "REFUND", SystemTime::UNIX_EPOCH, payload);
        assert!(!schema.validate(&bad_type_evt).is_valid());

        // Missing field
        let mut missing_payload = HashMap::new();
        missing_payload.insert("userId".into(), FactValue::String("alice".into()));
        let missing_evt =
            RuleEvent::new("e3", "s1", "ORDER", SystemTime::UNIX_EPOCH, missing_payload);
        assert!(!schema.validate(&missing_evt).is_valid());
    }
}
