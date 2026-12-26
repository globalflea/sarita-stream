// Copyright (c) 2026 the Sarita project authors

//! Observer trait protocol for intercepting rule engine execution lifecycle events.

use crate::ast::rule::RuleEntry;
use crate::error::StreamError;
use crate::model::data_context::DataContext;
use crate::model::fact_value::FactValue;

/// Observer trait for intercepting rule engine execution lifecycle, evaluations, and mutations.
///
/// All methods provide default no-op implementations, allowing conforming listeners to selectively
/// observe only the events of interest.
pub trait RuleEventListener: Send + Sync {
    /// Invoked immediately before the engine begins execution against working memory.
    fn before_engine_execute(&self, _rules: &[RuleEntry], _context: &DataContext) {}

    /// Invoked immediately after the engine completes execution successfully.
    fn after_engine_execute(
        &self,
        _rules: &[RuleEntry],
        _context: &DataContext,
        _total_cycles: u64,
    ) {
    }

    /// Invoked if the engine encounters a fatal error during inference (e.g. `MaxCycleExceeded`).
    ///
    /// Guarantees open telemetry spans and timers are closed.
    fn on_engine_error(&self, _err: &StreamError, _context: &DataContext) {}

    /// Invoked immediately before evaluating a candidate rule's condition expression.
    fn before_rule_evaluate(&self, _rule: &RuleEntry, _context: &DataContext) {}

    /// Invoked immediately after evaluating a candidate rule's condition expression.
    fn after_rule_evaluate(&self, _rule: &RuleEntry, _matched: bool, _context: &DataContext) {}

    /// Invoked immediately before executing the actions of a winning rule.
    fn before_rule_fired(&self, _rule: &RuleEntry, _cycle: u64, _context: &DataContext) {}

    /// Invoked immediately after all actions of the winning rule have finished executing.
    fn after_rule_fired(&self, _rule: &RuleEntry, _cycle: u64, _context: &DataContext) {}

    /// Invoked when a new top-level fact is inserted into working memory.
    fn on_fact_added(&self, _key: &str, _value: &FactValue) {}

    /// Invoked when an existing fact in working memory is updated.
    fn on_fact_modified(&self, _key: &str, _old_value: &FactValue, _new_value: &FactValue) {}

    /// Invoked when a fact is retracted or removed from working memory.
    fn on_fact_removed(&self, _key: &str, _value: &FactValue) {}
}
