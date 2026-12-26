// Copyright (c) 2026 the Sarita project authors

//! Structured diagnostic reports produced during schema validation.

use crate::schema::types::PropertyType;
use std::fmt;

/// Captures a type mismatch violation discovered during fact schema validation.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PropertyMismatch {
    /// Property path where violation occurred.
    pub path: String,
    /// Property type required by schema contract.
    pub expected_type: PropertyType,
    /// Actual type discovered in fact context.
    pub actual_type: String,
    /// Human-readable explanation of mismatch.
    pub description: String,
}

impl PropertyMismatch {
    /// Creates a new property mismatch violation record.
    #[must_use]
    pub fn new(
        path: impl Into<String>,
        expected_type: PropertyType,
        actual_type: impl Into<String>,
        description: Option<String>,
    ) -> Self {
        let path = path.into();
        let actual_type = actual_type.into();
        let desc = description.unwrap_or_else(|| {
            format!("Property '{path}' expected type '{expected_type}', got '{actual_type}'")
        });
        Self {
            path,
            expected_type,
            actual_type,
            description: desc,
        }
    }
}

impl fmt::Display for PropertyMismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.description)
    }
}

/// The structured result of validating a [`DataContext`](crate::model::data_context::DataContext)
/// against a [`FactSchema`](crate::schema::FactSchema).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SchemaValidationReport {
    /// Indicates whether all required properties were present and conforming to expected types.
    pub is_valid: bool,
    /// Canonical paths for required properties that were missing or nil.
    pub missing_properties: Vec<String>,
    /// Type mismatch violations discovered during validation.
    pub type_mismatches: Vec<PropertyMismatch>,
    /// Detailed diagnostic summary.
    pub summary: String,
}

impl SchemaValidationReport {
    /// Creates a new validation report from collections of missing properties and mismatches.
    #[must_use]
    pub fn new(missing_properties: Vec<String>, type_mismatches: Vec<PropertyMismatch>) -> Self {
        let is_valid = missing_properties.is_empty() && type_mismatches.is_empty();
        let summary = if is_valid {
            "Schema validation passed with 0 violations.".to_string()
        } else {
            let mut parts = Vec::new();
            if !missing_properties.is_empty() {
                parts.push(format!(
                    "Missing required properties: [{}]",
                    missing_properties.join(", ")
                ));
            }
            if !type_mismatches.is_empty() {
                let ms: Vec<String> = type_mismatches
                    .iter()
                    .map(|m| {
                        format!(
                            "{} (expected {}, got {})",
                            m.path, m.expected_type, m.actual_type
                        )
                    })
                    .collect();
                parts.push(format!("Type mismatches: [{}]", ms.join(", ")));
            }
            format!("Schema validation failed: {}", parts.join("; "))
        };

        Self {
            is_valid,
            missing_properties,
            type_mismatches,
            summary,
        }
    }
}

impl fmt::Display for SchemaValidationReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.summary)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_report_summary() {
        let report = SchemaValidationReport::new(vec![], vec![]);
        assert!(report.is_valid);
        assert_eq!(
            report.to_string(),
            "Schema validation passed with 0 violations."
        );
    }

    #[test]
    fn invalid_report_summary() {
        let mismatch = PropertyMismatch::new("User.Age", PropertyType::Number, "string", None);
        let report = SchemaValidationReport::new(vec!["Order.ID".into()], vec![mismatch]);
        assert!(!report.is_valid);
        assert!(
            report
                .summary
                .contains("Missing required properties: [Order.ID]")
        );
        assert!(
            report
                .summary
                .contains("User.Age (expected number, got string)")
        );
    }
}
