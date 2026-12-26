// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Opt-in three-valued (Kleene) logic, the logic SQL uses for NULL.
//!
//! By default a comparison with a missing value (`Null`) is `false`, so `!(Item.pe > 20)` holds for a fact with no
//! `pe` at all, and a rule that didn't fire can't say whether its condition failed or had no data. With three-valued
//! logic switched on for a [`DataContext`], `Null` means *unknown*:
//! - a comparison or arithmetic with `Null` gives `Null`, except an explicit `x == nil` / `x != nil` test;
//! - `!unknown` is unknown; `false && unknown` is `false`, `true && unknown` unknown; `true || unknown` is `true`,
//!   `false || unknown` unknown;
//! - a rule fires only when its condition is `true`, and `Verdict.x = <condition>` stores `true`, `false` or `Null`.

use crate::model::data_context::DataContext;
use crate::model::fact_value::FactValue;

impl DataContext {
    /// Switches three-valued logic on or off for conditions evaluated against this context.
    pub fn set_three_valued_logic(&mut self, on: bool) {
        self.three_valued = on;
    }

    /// The context with three-valued logic switched on.
    #[must_use]
    pub fn with_three_valued_logic(mut self) -> Self {
        self.three_valued = true;
        self
    }

    /// Whether three-valued logic is on.
    #[must_use]
    pub const fn is_three_valued_logic(&self) -> bool {
        self.three_valued
    }
}

/// A value's truth: `None` for unknown (`Null`), otherwise its truthiness.
#[must_use]
pub fn truth(value: &FactValue) -> Option<bool> {
    match value {
        FactValue::Null => None,
        other => Some(other.is_truthy()),
    }
}

/// A truth as a fact: `Null` for unknown.
#[must_use]
pub fn fact(truth: Option<bool>) -> FactValue {
    truth.map_or(FactValue::Null, FactValue::Boolean)
}

/// Kleene negation.
#[must_use]
pub fn not(value: &FactValue) -> FactValue {
    fact(truth(value).map(|b| !b))
}

/// Kleene conjunction of two known-or-unknown truths (false wins over unknown).
#[must_use]
pub fn and(left: Option<bool>, right: Option<bool>) -> Option<bool> {
    match (left, right) {
        (Some(false), _) | (_, Some(false)) => Some(false),
        (Some(true), Some(true)) => Some(true),
        _ => None,
    }
}

/// Kleene disjunction (true wins over unknown).
#[must_use]
pub fn or(left: Option<bool>, right: Option<bool>) -> Option<bool> {
    match (left, right) {
        (Some(true), _) | (_, Some(true)) => Some(true),
        (Some(false), Some(false)) => Some(false),
        _ => None,
    }
}
