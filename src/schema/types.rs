// Copyright (c) 2026 the Sarita project authors

//! Property type constraints supported by `FactSchema`.

use crate::model::fact_value::FactValue;
use std::fmt;

/// Expected data type for a fact property within a [`FactSchema`](crate::schema::FactSchema).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum PropertyType {
    /// Strict 64-bit integer (`i64`).
    Integer,
    /// Strict floating-point double (`f64`).
    Real,
    /// Flexible numeric value matching either [`PropertyType::Integer`] or [`PropertyType::Real`].
    Number,
    /// String payload.
    String,
    /// Boolean flag.
    Boolean,
    /// UTC timestamp in milliseconds.
    Date,
    /// Array of values, optionally constrained by an inner element type.
    Array(Option<Box<PropertyType>>),
    /// Key-value dictionary object.
    Object,
    /// Any non-nil value.
    Any,
}

impl PropertyType {
    /// Evaluates whether a runtime [`FactValue`] matches this property type contract.
    #[must_use]
    pub fn matches(&self, value: &FactValue) -> bool {
        match (self, value) {
            (Self::Array(inner), FactValue::Array(elements)) => {
                if let Some(elem_type) = inner {
                    elements.iter().all(|elem| elem_type.matches(elem))
                } else {
                    true
                }
            }
            (Self::Any, FactValue::Null) => false,
            (Self::Integer, FactValue::Integer(_))
            | (Self::Real, FactValue::Real(_))
            | (Self::Number, FactValue::Integer(_) | FactValue::Real(_))
            | (Self::String, FactValue::String(_))
            | (Self::Boolean, FactValue::Boolean(_))
            | (Self::Date, FactValue::Date(_))
            | (Self::Object, FactValue::Object(_))
            | (Self::Any, _) => true,
            _ => false,
        }
    }
}

impl fmt::Display for PropertyType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Integer => write!(f, "integer"),
            Self::Real => write!(f, "real"),
            Self::Number => write!(f, "number"),
            Self::String => write!(f, "string"),
            Self::Boolean => write!(f, "boolean"),
            Self::Date => write!(f, "date"),
            Self::Array(Some(inner)) => write!(f, "array<{inner}>"),
            Self::Array(None) => write!(f, "array"),
            Self::Object => write!(f, "object"),
            Self::Any => write!(f, "any"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn property_type_matching() {
        assert!(PropertyType::Integer.matches(&FactValue::Integer(42)));
        assert!(!PropertyType::Integer.matches(&FactValue::Real(42.0)));
        assert!(PropertyType::Number.matches(&FactValue::Integer(42)));
        assert!(PropertyType::Number.matches(&FactValue::Real(42.5)));
        assert!(!PropertyType::Number.matches(&FactValue::String("42".into())));

        assert!(PropertyType::String.matches(&FactValue::String("test".into())));
        assert!(PropertyType::Boolean.matches(&FactValue::Boolean(true)));
        assert!(PropertyType::Date.matches(&FactValue::Date(1_700_000_000_000)));
        assert!(PropertyType::Object.matches(&FactValue::Object(HashMap::new())));

        let int_array_type = PropertyType::Array(Some(Box::new(PropertyType::Integer)));
        let valid_array = FactValue::Array(vec![FactValue::Integer(1), FactValue::Integer(2)]);
        let invalid_array =
            FactValue::Array(vec![FactValue::Integer(1), FactValue::String("bad".into())]);
        assert!(int_array_type.matches(&valid_array));
        assert!(!int_array_type.matches(&invalid_array));

        assert!(PropertyType::Any.matches(&FactValue::Integer(10)));
        assert!(!PropertyType::Any.matches(&FactValue::Null));
    }

    #[test]
    fn display_formatting() {
        assert_eq!(PropertyType::Integer.to_string(), "integer");
        assert_eq!(
            PropertyType::Array(Some(Box::new(PropertyType::String))).to_string(),
            "array<string>"
        );
        assert_eq!(PropertyType::Array(None).to_string(), "array");
    }
}
