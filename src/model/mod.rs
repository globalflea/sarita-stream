// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Domain model and state container representations.

pub mod data_context;
pub mod fact_ops;
pub mod fact_value;

#[cfg(test)]
mod data_context_tests;

pub use data_context::{DataContext, FactListenerHandle};
pub use fact_ops::{fact_add, fact_div, fact_mul, fact_sub, safe_compare};
pub use fact_value::FactValue;
