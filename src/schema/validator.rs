// Copyright (c) 2026 the Sarita project authors

//! Fact validation against schema contracts.

use crate::collections::path_trie::PathTrie;
use crate::error::{Result, StreamError};
use crate::model::data_context::DataContext;
use crate::model::fact_value::FactValue;
use crate::schema::FactSchema;
use crate::schema::contract::PropertyContract;
use crate::schema::report::{PropertyMismatch, SchemaValidationReport};
use crate::schema::types::PropertyType;

/// Evaluates a [`DataContext`] against a [`FactSchema`] to verify contract compliance.
pub struct SchemaValidator;

impl SchemaValidator {
    /// Validates a [`DataContext`] against a [`FactSchema`], returning a structured report.
    #[must_use]
    pub fn validate(context: &DataContext, schema: &FactSchema) -> SchemaValidationReport {
        let mut missing = Vec::new();
        let mut mismatches = Vec::new();

        let mut sorted_contracts: Vec<&PropertyContract> = schema.properties.values().collect();
        sorted_contracts.sort_by(|a, b| a.path.cmp(&b.path));

        for contract in sorted_contracts {
            Self::validate_contract(contract, context, &mut missing, &mut mismatches);
        }

        SchemaValidationReport::new(missing, mismatches)
    }

    /// Validates a [`DataContext`] against a [`FactSchema`], returning `Err` if invalid.
    ///
    /// # Errors
    ///
    /// Returns [`StreamError::SchemaViolation`] if any required property is missing or mismatched.
    pub fn validate_or_throw(context: &DataContext, schema: &FactSchema) -> Result<()> {
        let report = Self::validate(context, schema);
        if report.is_valid {
            Ok(())
        } else {
            Err(StreamError::SchemaViolation(report.summary))
        }
    }

    fn validate_contract(
        contract: &PropertyContract,
        context: &DataContext,
        missing: &mut Vec<String>,
        mismatches: &mut Vec<PropertyMismatch>,
    ) {
        // Direct key lookup in context (supports flat key representations)
        if let Some(direct_fact) = context.get(&contract.path) {
            if *direct_fact != FactValue::Null {
                Self::check_type_match(
                    &contract.path,
                    direct_fact,
                    &contract.expected_type,
                    mismatches,
                );
                return;
            }
        }

        let tokens = PathTrie::tokenize_path(&contract.path);
        if tokens.is_empty() {
            return;
        }

        let Some(root_fact) = Self::resolve_root(&tokens[0], context, contract, missing) else {
            return;
        };

        if tokens.len() == 1 {
            Self::check_type_match(
                &contract.path,
                root_fact,
                &contract.expected_type,
                mismatches,
            );
            return;
        }

        let mut current = root_fact;
        for token in &tokens[1..] {
            match Self::step_path(token, current, contract, missing, mismatches) {
                Some(next) => current = next,
                None => return,
            }
        }

        if *current == FactValue::Null {
            if contract.is_required {
                missing.push(contract.path.clone());
            }
            return;
        }

        Self::check_type_match(&contract.path, current, &contract.expected_type, mismatches);
    }

    fn resolve_root<'a>(
        root_key: &str,
        context: &'a DataContext,
        contract: &PropertyContract,
        missing: &mut Vec<String>,
    ) -> Option<&'a FactValue> {
        match context.get(root_key) {
            Some(f) if *f != FactValue::Null => Some(f),
            _ => {
                if contract.is_required {
                    missing.push(contract.path.clone());
                }
                None
            }
        }
    }

    fn check_type_match(
        path: &str,
        value: &FactValue,
        expected: &PropertyType,
        mismatches: &mut Vec<PropertyMismatch>,
    ) {
        if !expected.matches(value) {
            mismatches.push(PropertyMismatch::new(
                path,
                expected.clone(),
                Self::type_name(value),
                Some(format!(
                    "Property '{path}' expected type '{expected}', but found '{}'",
                    Self::type_name(value)
                )),
            ));
        }
    }

    fn step_path<'a>(
        token: &str,
        current: &'a FactValue,
        contract: &PropertyContract,
        missing: &mut Vec<String>,
        mismatches: &mut Vec<PropertyMismatch>,
    ) -> Option<&'a FactValue> {
        if token.starts_with('[') && token.ends_with(']') {
            let inner = token[1..token.len() - 1].trim();
            if let Ok(index) = inner.parse::<usize>() {
                Self::step_array_index(token, index, current, contract, missing, mismatches)
            } else {
                let clean_key = inner.trim_matches(|c| c == '\'' || c == '"');
                Self::step_object_key(token, clean_key, current, contract, missing, mismatches)
            }
        } else {
            Self::step_object_key(token, token, current, contract, missing, mismatches)
        }
    }

    fn step_array_index<'a>(
        token: &str,
        index: usize,
        current: &'a FactValue,
        contract: &PropertyContract,
        missing: &mut Vec<String>,
        mismatches: &mut Vec<PropertyMismatch>,
    ) -> Option<&'a FactValue> {
        if let FactValue::Array(list) = current {
            if index < list.len() {
                Some(&list[index])
            } else {
                if contract.is_required {
                    missing.push(contract.path.clone());
                }
                None
            }
        } else {
            mismatches.push(PropertyMismatch::new(
                &contract.path,
                PropertyType::Array(None),
                Self::type_name(current),
                Some(format!(
                    "Property path '{}' expected an array at segment '{token}', but found '{}'",
                    contract.path,
                    Self::type_name(current)
                )),
            ));
            None
        }
    }

    fn step_object_key<'a>(
        token: &str,
        key: &str,
        current: &'a FactValue,
        contract: &PropertyContract,
        missing: &mut Vec<String>,
        mismatches: &mut Vec<PropertyMismatch>,
    ) -> Option<&'a FactValue> {
        if let FactValue::Object(map) = current {
            match map.get(key) {
                Some(val) if *val != FactValue::Null => Some(val),
                _ => {
                    if contract.is_required {
                        missing.push(contract.path.clone());
                    }
                    None
                }
            }
        } else {
            mismatches.push(PropertyMismatch::new(
                &contract.path,
                PropertyType::Object,
                Self::type_name(current),
                Some(format!(
                    "Property path '{}' expected an object at segment '{token}', but found '{}'",
                    contract.path,
                    Self::type_name(current)
                )),
            ));
            None
        }
    }

    fn type_name(val: &FactValue) -> &'static str {
        match val {
            FactValue::Integer(_) => "integer",
            FactValue::Real(_) => "real",
            FactValue::String(_) => "string",
            FactValue::Boolean(_) => "boolean",
            FactValue::Date(_) => "date",
            FactValue::Array(_) => "array",
            FactValue::Object(_) => "object",
            FactValue::Null => "null",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn validate_valid_context() {
        let mut ctx = DataContext::new();
        ctx.set("User.Age", FactValue::Integer(25));
        ctx.set("User.Name", FactValue::String("Alice".into()));

        let mut schema = FactSchema::new();
        schema.require("User.Age", PropertyType::Number, None);
        schema.require("User.Name", PropertyType::String, None);
        schema.optional("User.Bio", PropertyType::String, None);

        let report = SchemaValidator::validate(&ctx, &schema);
        assert!(report.is_valid);
    }

    #[test]
    fn validate_missing_and_mismatch() {
        let mut ctx = DataContext::new();
        let mut user = HashMap::new();
        user.insert("Age".to_string(), FactValue::String("not_a_number".into()));
        ctx.set("User", FactValue::Object(user));

        let mut schema = FactSchema::new();
        schema.require("User.Age", PropertyType::Number, None);
        schema.require("User.Tier", PropertyType::String, None);

        let report = SchemaValidator::validate(&ctx, &schema);
        assert!(!report.is_valid);
        assert_eq!(report.missing_properties, vec!["User.Tier"]);
        assert_eq!(report.type_mismatches.len(), 1);
        assert_eq!(report.type_mismatches[0].path, "User.Age");
    }
}
