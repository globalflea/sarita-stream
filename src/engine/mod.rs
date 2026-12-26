// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Execution engine, working memory, and conflict resolution subsystems.

pub mod action_exec;
pub mod conflict;
pub mod engine_eval;
#[cfg(feature = "runtime")]
pub mod engine_parallel;
pub mod expr_eval;
pub mod rule_engine;
pub mod working_memory;

pub use crate::telemetry::ExecutionReport;
pub use action_exec::execute_action;
pub use conflict::{ConflictResolver, SalienceResolver};
pub use engine_eval::run_inference_loop;
#[cfg(feature = "runtime")]
pub use engine_parallel::evaluate_candidates_parallel;
pub use expr_eval::evaluate_expr;
pub use rule_engine::{KnowledgeBase, RuleEngine};
pub use working_memory::WorkingMemory;
