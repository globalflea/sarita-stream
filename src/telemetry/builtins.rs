// Copyright (c) 2026 the Sarita project authors

//! Built-in rule event listeners for audit logging, metrics aggregation, and fact watching.

use crate::ast::rule::RuleEntry;
use crate::error::StreamError;
use crate::model::data_context::DataContext;
use crate::model::fact_value::FactValue;
use crate::telemetry::listener::RuleEventListener;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

type FactWatcherCallback = Box<dyn Fn(&FactValue) + Send + Sync>;

/// In-memory audit logger recording rule firings, fact mutations, and engine events.
#[derive(Default)]
pub struct AuditLoggerListener {
    events: Mutex<Vec<String>>,
}

impl AuditLoggerListener {
    /// Creates a new audit logger.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes all recorded audit log strings.
    pub fn take_events(&self) -> Vec<String> {
        let mut guard = self.events.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *guard)
    }

    /// Returns a copy of the current audit events.
    pub fn events(&self) -> Vec<String> {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn push_event(&self, event: String) {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event);
    }
}

impl RuleEventListener for AuditLoggerListener {
    fn before_engine_execute(&self, rules: &[RuleEntry], _context: &DataContext) {
        self.push_event(format!(
            "before_engine_execute: {} rules loaded",
            rules.len()
        ));
    }

    fn after_engine_execute(
        &self,
        _rules: &[RuleEntry],
        _context: &DataContext,
        total_cycles: u64,
    ) {
        self.push_event(format!("after_engine_execute: {total_cycles} cycles"));
    }

    fn before_rule_evaluate(&self, rule: &RuleEntry, _context: &DataContext) {
        self.push_event(format!("before_rule_evaluate: '{}'", rule.name));
    }

    fn after_rule_evaluate(&self, rule: &RuleEntry, matched: bool, _context: &DataContext) {
        self.push_event(format!(
            "after_rule_evaluate: '{}' matched={matched}",
            rule.name
        ));
    }

    fn before_rule_fired(&self, rule: &RuleEntry, cycle: u64, _context: &DataContext) {
        self.push_event(format!("before_rule_fired: '{}' cycle={cycle}", rule.name));
    }

    fn after_rule_fired(&self, rule: &RuleEntry, cycle: u64, _context: &DataContext) {
        self.push_event(format!("after_rule_fired: '{}' cycle={cycle}", rule.name));
    }

    fn on_fact_added(&self, key: &str, value: &FactValue) {
        self.push_event(format!("on_fact_added: key='{key}' val={value}"));
    }

    fn on_fact_modified(&self, key: &str, old_val: &FactValue, new_val: &FactValue) {
        self.push_event(format!(
            "on_fact_modified: key='{key}' old={old_val} new={new_val}"
        ));
    }

    fn on_fact_removed(&self, key: &str, value: &FactValue) {
        self.push_event(format!("on_fact_removed: key='{key}' val={value}"));
    }

    fn on_engine_error(&self, err: &StreamError, _context: &DataContext) {
        self.push_event(format!("on_engine_error: {err}"));
    }
}

/// Aggregates quantitative execution counters and latency metrics.
#[derive(Default)]
pub struct MetricsEventListener {
    engine_starts: AtomicU64,
    engine_completions: AtomicU64,
    evaluations: AtomicU64,
    matches: AtomicU64,
    firings: AtomicU64,
    fact_changes: AtomicU64,
    errors: AtomicU64,
}

impl MetricsEventListener {
    /// Creates a new metrics listener with all counters set to 0.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of engine executions initiated.
    #[must_use]
    pub fn engine_starts(&self) -> u64 {
        self.engine_starts.load(Ordering::Relaxed)
    }

    /// Number of engine executions successfully completed.
    #[must_use]
    pub fn engine_completions(&self) -> u64 {
        self.engine_completions.load(Ordering::Relaxed)
    }

    /// Number of rule condition evaluations.
    #[must_use]
    pub fn evaluations(&self) -> u64 {
        self.evaluations.load(Ordering::Relaxed)
    }

    /// Number of rule condition matches.
    #[must_use]
    pub fn matches(&self) -> u64 {
        self.matches.load(Ordering::Relaxed)
    }

    /// Number of times rule action blocks were fired.
    #[must_use]
    pub fn firings(&self) -> u64 {
        self.firings.load(Ordering::Relaxed)
    }

    /// Total count of fact additions, modifications, and removals.
    #[must_use]
    pub fn fact_changes(&self) -> u64 {
        self.fact_changes.load(Ordering::Relaxed)
    }

    /// Total errors recorded during inference runs.
    #[must_use]
    pub fn errors(&self) -> u64 {
        self.errors.load(Ordering::Relaxed)
    }
}

impl RuleEventListener for MetricsEventListener {
    fn before_engine_execute(&self, _rules: &[RuleEntry], _context: &DataContext) {
        self.engine_starts.fetch_add(1, Ordering::Relaxed);
    }

    fn after_engine_execute(
        &self,
        _rules: &[RuleEntry],
        _context: &DataContext,
        _total_cycles: u64,
    ) {
        self.engine_completions.fetch_add(1, Ordering::Relaxed);
    }

    fn after_rule_evaluate(&self, _rule: &RuleEntry, matched: bool, _context: &DataContext) {
        self.evaluations.fetch_add(1, Ordering::Relaxed);
        if matched {
            self.matches.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn after_rule_fired(&self, _rule: &RuleEntry, _cycle: u64, _context: &DataContext) {
        self.firings.fetch_add(1, Ordering::Relaxed);
    }

    fn on_fact_added(&self, _key: &str, _value: &FactValue) {
        self.fact_changes.fetch_add(1, Ordering::Relaxed);
    }

    fn on_fact_modified(&self, _key: &str, _old_val: &FactValue, _new_val: &FactValue) {
        self.fact_changes.fetch_add(1, Ordering::Relaxed);
    }

    fn on_fact_removed(&self, _key: &str, _value: &FactValue) {
        self.fact_changes.fetch_add(1, Ordering::Relaxed);
    }

    fn on_engine_error(&self, _err: &StreamError, _context: &DataContext) {
        self.errors.fetch_add(1, Ordering::Relaxed);
    }
}

/// Fact watcher listener that invokes callbacks when a watched fact key changes.
pub struct FactWatcherListener {
    watched_keys: Mutex<HashMap<String, Vec<FactWatcherCallback>>>,
}

impl Default for FactWatcherListener {
    fn default() -> Self {
        Self {
            watched_keys: Mutex::new(HashMap::new()),
        }
    }
}

impl FactWatcherListener {
    /// Creates a new fact watcher.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a callback for changes on `key`.
    pub fn watch<F>(&self, key: &str, callback: F)
    where
        F: Fn(&FactValue) + Send + Sync + 'static,
    {
        self.watched_keys
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .entry(key.to_string())
            .or_default()
            .push(Box::new(callback));
    }
}

impl RuleEventListener for FactWatcherListener {
    fn on_fact_added(&self, key: &str, value: &FactValue) {
        let guard = self
            .watched_keys
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(cbs) = guard.get(key) {
            for cb in cbs {
                cb(value);
            }
        }
    }

    fn on_fact_modified(&self, key: &str, _old_val: &FactValue, new_val: &FactValue) {
        let guard = self
            .watched_keys
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(cbs) = guard.get(key) {
            for cb in cbs {
                cb(new_val);
            }
        }
    }
}
