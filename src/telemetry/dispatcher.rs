// Copyright (c) 2026 the Sarita project authors

//! Central telemetry and observer event dispatcher with reentrancy protection.

use crate::ast::rule::RuleEntry;
use crate::error::StreamError;
use crate::model::data_context::DataContext;
use crate::model::fact_value::FactValue;
use crate::telemetry::listener::RuleEventListener;
use crate::telemetry::token::SubscriptionToken;
use crate::telemetry::trace::RuleExecutionTrace;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

type ListenerEntry = (SubscriptionToken, Arc<dyn RuleEventListener>);

/// Central dispatcher managing observer subscriptions, execution traces, and reentrancy barriers.
#[derive(Default)]
pub struct TelemetryDispatcher {
    listeners: RwLock<Vec<ListenerEntry>>,
    reentrancy_depth: AtomicUsize,
    is_tracing_enabled: AtomicBool,
    traces: Mutex<Vec<RuleExecutionTrace>>,
}

impl TelemetryDispatcher {
    /// Creates a new dispatcher with default configuration.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn read_listeners(&self) -> Vec<ListenerEntry> {
        self.listeners
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Registers a rule event listener and returns its unique subscription token.
    pub fn add_listener(&self, listener: Arc<dyn RuleEventListener>) -> SubscriptionToken {
        let token = SubscriptionToken::next();
        self.listeners
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .push((token, listener));
        token
    }

    /// Unregisters a listener by subscription token.
    pub fn remove_listener(&self, token: SubscriptionToken) -> bool {
        let mut list = self
            .listeners
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        let initial_len = list.len();
        list.retain(|(t, _)| *t != token);
        list.len() < initial_len
    }

    /// Removes all registered listeners.
    pub fn clear_listeners(&self) {
        self.listeners
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
    }

    /// Returns true if at least one listener is registered.
    #[must_use]
    pub fn has_listeners(&self) -> bool {
        !self
            .listeners
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .is_empty()
    }

    /// Enables or disables execution tracing.
    pub fn set_tracing(&self, enabled: bool) {
        self.is_tracing_enabled.store(enabled, Ordering::SeqCst);
    }

    /// Returns true if execution tracing is enabled.
    #[must_use]
    pub fn is_tracing(&self) -> bool {
        self.is_tracing_enabled.load(Ordering::SeqCst)
    }

    /// Records an execution trace entry if tracing is active.
    pub fn record_trace(&self, trace: RuleExecutionTrace) {
        if self.is_tracing() {
            self.traces
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(trace);
        }
    }

    /// Takes and clears all collected execution traces.
    pub fn take_traces(&self) -> Vec<RuleExecutionTrace> {
        let mut guard = self.traces.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *guard)
    }

    /// Dispatches `before_engine_execute` to all registered listeners.
    pub fn dispatch_before_engine(&self, rules: &[RuleEntry], context: &DataContext) {
        for (_, l) in self.read_listeners() {
            l.before_engine_execute(rules, context);
        }
    }

    /// Dispatches `after_engine_execute` to all registered listeners.
    pub fn dispatch_after_engine(
        &self,
        rules: &[RuleEntry],
        context: &DataContext,
        total_cycles: u64,
    ) {
        for (_, l) in self.read_listeners() {
            l.after_engine_execute(rules, context, total_cycles);
        }
    }

    /// Dispatches `on_engine_error` to all registered listeners.
    ///
    /// Guarantees open telemetry spans are notified on abort.
    pub fn dispatch_engine_error(&self, err: &StreamError, context: &DataContext) {
        for (_, l) in self.read_listeners() {
            l.on_engine_error(err, context);
        }
    }

    /// Dispatches `before_rule_evaluate` to all registered listeners.
    pub fn dispatch_before_evaluate(&self, rule: &RuleEntry, context: &DataContext) {
        for (_, l) in self.read_listeners() {
            l.before_rule_evaluate(rule, context);
        }
    }

    /// Dispatches `after_rule_evaluate` to all registered listeners.
    pub fn dispatch_after_evaluate(&self, rule: &RuleEntry, matched: bool, context: &DataContext) {
        for (_, l) in self.read_listeners() {
            l.after_rule_evaluate(rule, matched, context);
        }
    }

    /// Dispatches `before_rule_fired` to all registered listeners.
    pub fn dispatch_before_fired(&self, rule: &RuleEntry, cycle: u64, context: &DataContext) {
        for (_, l) in self.read_listeners() {
            l.before_rule_fired(rule, cycle, context);
        }
    }

    /// Dispatches `after_rule_fired` to all registered listeners.
    pub fn dispatch_after_fired(&self, rule: &RuleEntry, cycle: u64, context: &DataContext) {
        for (_, l) in self.read_listeners() {
            l.after_rule_fired(rule, cycle, context);
        }
    }

    /// Dispatches fact insertion with reentrancy shielding.
    ///
    /// Suppresses recursive call loops.
    pub fn dispatch_fact_added(&self, key: &str, value: &FactValue) {
        if self.reentrancy_depth.fetch_add(1, Ordering::SeqCst) == 0 {
            for (_, l) in self.read_listeners() {
                l.on_fact_added(key, value);
            }
        }
        self.reentrancy_depth.fetch_sub(1, Ordering::SeqCst);
    }

    /// Dispatches fact modification with reentrancy shielding.
    ///
    /// Suppresses recursive call loops.
    pub fn dispatch_fact_modified(&self, key: &str, old_val: &FactValue, new_val: &FactValue) {
        if self.reentrancy_depth.fetch_add(1, Ordering::SeqCst) == 0 {
            for (_, l) in self.read_listeners() {
                l.on_fact_modified(key, old_val, new_val);
            }
        }
        self.reentrancy_depth.fetch_sub(1, Ordering::SeqCst);
    }

    /// Dispatches fact removal with reentrancy shielding.
    ///
    /// Suppresses recursive call loops.
    pub fn dispatch_fact_removed(&self, key: &str, value: &FactValue) {
        if self.reentrancy_depth.fetch_add(1, Ordering::SeqCst) == 0 {
            for (_, l) in self.read_listeners() {
                l.on_fact_removed(key, value);
            }
        }
        self.reentrancy_depth.fetch_sub(1, Ordering::SeqCst);
    }
}
