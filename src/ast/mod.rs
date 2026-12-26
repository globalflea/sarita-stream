// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Abstract syntax tree (AST) components for rules, condition expressions, and actions.

pub mod action;
pub mod expr;
pub mod path;
pub mod rule;

pub use action::ActionNode;
pub use expr::{BinaryOp, ExpressionNode, UnaryOp};
pub use path::PathStep;
pub use rule::RuleEntry;
