// Copyright (c) 2026 the Sarita project authors

//! Fact validation, property contracts, and schema inference.

pub mod contract;
pub mod inference;
pub mod report;
pub mod types;
pub mod validator;

pub use contract::PropertyContract;
pub use inference::infer_contracts_from_rules;
pub use report::{PropertyMismatch, SchemaValidationReport};
pub use types::PropertyType;
pub use validator::SchemaValidator;

use crate::ast::rule::RuleEntry;
use crate::engine::rule_engine::KnowledgeBase;
use crate::error::Result;
use crate::model::data_context::DataContext;
use std::collections::HashMap;

/// A contract defining expected facts, property paths, and data types for rule execution.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FactSchema {
    /// Property contracts indexed by their canonical path string.
    pub properties: HashMap<String, PropertyContract>,
}

impl FactSchema {
    /// Creates an empty fact schema.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a schema from an iterator of property contracts.
    #[must_use]
    pub fn from_contracts(contracts: impl IntoIterator<Item = PropertyContract>) -> Self {
        let mut map = HashMap::new();
        for c in contracts {
            map.insert(c.path.clone(), c);
        }
        Self { properties: map }
    }

    /// Adds a required property contract using fluent builder syntax.
    pub fn require(
        &mut self,
        path: impl Into<String>,
        expected_type: PropertyType,
        documentation: Option<String>,
    ) -> &mut Self {
        let path = path.into();
        self.properties.insert(
            path.clone(),
            PropertyContract::new(path, expected_type, true, documentation),
        );
        self
    }

    /// Adds an optional property contract using fluent builder syntax.
    pub fn optional(
        &mut self,
        path: impl Into<String>,
        expected_type: PropertyType,
        documentation: Option<String>,
    ) -> &mut Self {
        let path = path.into();
        self.properties.insert(
            path.clone(),
            PropertyContract::new(path, expected_type, false, documentation),
        );
        self
    }

    /// Retrieves a property contract for a given path, if registered.
    #[must_use]
    pub fn get(&self, path: &str) -> Option<&PropertyContract> {
        self.properties.get(path)
    }

    /// Validates a [`DataContext`] against this schema, returning a structured report.
    #[must_use]
    pub fn validate(&self, context: &DataContext) -> SchemaValidationReport {
        SchemaValidator::validate(context, self)
    }

    /// Validates a [`DataContext`] against this schema, returning `Err` if invalid.
    ///
    /// # Errors
    ///
    /// Returns [`crate::error::StreamError::SchemaViolation`] if validation fails.
    pub fn validate_or_throw(&self, context: &DataContext) -> Result<()> {
        SchemaValidator::validate_or_throw(context, self)
    }

    /// Automatically infers a baseline [`FactSchema`] from a compiled [`KnowledgeBase`].
    #[must_use]
    pub fn infer_from_knowledge_base(kb: &KnowledgeBase) -> Self {
        Self::infer_from_rules(kb.rules())
    }

    /// Automatically infers a baseline [`FactSchema`] from a slice of rule entries.
    #[must_use]
    pub fn infer_from_rules(rules: &[RuleEntry]) -> Self {
        let properties = infer_contracts_from_rules(rules);
        Self { properties }
    }
}
