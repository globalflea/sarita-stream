// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! The built-in function registry: one name → implementation map, the single source of truth for what
//! the engine can call and what the linter recognises.

use std::collections::HashMap;
use std::sync::LazyLock;

use crate::error::{Result, StreamError};
use crate::functions::args::{BuiltinEntry, BuiltinFn};
use crate::functions::{
    builtins, collections, date, json, logging, math, math_ext, math_float, math_special,
    regex_fns, spatial_table, string,
};
use crate::model::fact_value::FactValue;

/// Every module's table, in lookup order (names are unique across tables; a test checks it).
const TABLES: [&[BuiltinEntry]; 12] = [
    builtins::FUNCTIONS,
    logging::FUNCTIONS,
    string::FUNCTIONS,
    regex_fns::FUNCTIONS,
    collections::FUNCTIONS,
    json::FUNCTIONS,
    date::FUNCTIONS,
    math::FUNCTIONS,
    math_float::FUNCTIONS,
    math_special::FUNCTIONS,
    math_ext::FUNCTIONS,
    spatial_table::FUNCTIONS,
];

static REGISTRY: LazyLock<HashMap<&'static str, BuiltinFn>> =
    LazyLock::new(|| TABLES.iter().flat_map(|t| t.iter().copied()).collect());

/// Dispatches a built-in standard library function by name.
///
/// # Errors
///
/// Returns [`StreamError::EvaluationError`] if the function is unknown or its arguments are invalid.
pub fn call_builtin(name: &str, args: &[FactValue]) -> Result<FactValue> {
    let f = REGISTRY
        .get(name)
        .ok_or_else(|| StreamError::EvaluationError(format!("Undefined function '{name}'")))?;
    f(args)
}

/// Checks if a function identifier corresponds to a registered built-in function.
#[must_use]
pub fn is_builtin(name: &str) -> bool {
    REGISTRY.contains_key(name)
}

/// Names of every built-in function, sorted.
#[must_use]
pub fn builtin_names() -> Vec<&'static str> {
    let mut names: Vec<&'static str> = REGISTRY.keys().copied().collect();
    names.sort_unstable();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn table_names_are_unique() {
        let total: usize = TABLES.iter().map(|t| t.len()).sum();
        assert_eq!(REGISTRY.len(), total, "a name appears in two tables");
    }
}
