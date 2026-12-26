// Copyright (c) 2026 the Sarita project authors

//! Property contract specification for schema verification.

use crate::schema::types::PropertyType;
use std::fmt;

/// Declares an individual property contract for a fact path.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct PropertyContract {
    /// Canonical dot- or bracket-notated property path (e.g. `"User.Age"`).
    pub path: String,
    /// Expected data type for this property.
    pub expected_type: PropertyType,
    /// Whether this property must be present and non-nil in [`DataContext`](crate::model::data_context::DataContext).
    pub is_required: bool,
    /// Optional human-readable documentation explaining the purpose or constraints.
    pub documentation: Option<String>,
}

impl PropertyContract {
    /// Creates a new property contract with explicit parameters.
    #[must_use]
    pub fn new(
        path: impl Into<String>,
        expected_type: PropertyType,
        is_required: bool,
        documentation: Option<String>,
    ) -> Self {
        Self {
            path: path.into(),
            expected_type,
            is_required,
            documentation,
        }
    }

    /// Creates a required property contract.
    #[must_use]
    pub fn required(path: impl Into<String>, expected_type: PropertyType) -> Self {
        Self::new(path, expected_type, true, None)
    }

    /// Creates an optional property contract.
    #[must_use]
    pub fn optional(path: impl Into<String>, expected_type: PropertyType) -> Self {
        Self::new(path, expected_type, false, None)
    }

    /// Sets documentation text on the property contract.
    #[must_use]
    pub fn with_documentation(mut self, doc: impl Into<String>) -> Self {
        self.documentation = Some(doc.into());
        self
    }
}

impl fmt::Display for PropertyContract {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let status = if self.is_required {
            "required"
        } else {
            "optional"
        };
        write!(f, "{}: {} ({status})", self.path, self.expected_type)?;
        if let Some(doc) = &self.documentation {
            write!(f, " - {doc}")?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contract_construction_and_display() {
        let c = PropertyContract::required("User.Age", PropertyType::Number)
            .with_documentation("Customer age in years");
        assert_eq!(c.path, "User.Age");
        assert_eq!(c.expected_type, PropertyType::Number);
        assert!(c.is_required);
        assert_eq!(
            c.to_string(),
            "User.Age: number (required) - Customer age in years"
        );

        let opt = PropertyContract::optional("User.Bio", PropertyType::String);
        assert!(!opt.is_required);
        assert_eq!(opt.to_string(), "User.Bio: string (optional)");
    }
}
