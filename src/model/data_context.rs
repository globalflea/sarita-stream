// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! State container storing active facts, managing lexical scope stacks, and tracking mutations.

use crate::error::{Result, StreamError};
use crate::model::fact_value::FactValue;
use crate::telemetry::FactChangeEvent;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

/// Callback handle invoked when facts in [`DataContext`] are added, modified, or removed.
#[derive(Clone)]
pub struct FactListenerHandle(pub Arc<dyn Fn(&FactChangeEvent) + Send + Sync>);

impl std::fmt::Debug for FactListenerHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FactListenerHandle")
    }
}

/// Signature for custom functions registered on a [`DataContext`].
pub type CustomFunctionFn = Arc<dyn Fn(&[FactValue]) -> Result<FactValue> + Send + Sync>;

/// Custom function closure registered on a [`DataContext`].
#[derive(Clone)]
pub struct CustomFunctionHandle(pub CustomFunctionFn);

impl std::fmt::Debug for CustomFunctionHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "CustomFunctionHandle")
    }
}

/// Working memory context holding domain facts and managing scoped execution frames.
///
/// Implements true lexical scoping (scanning nested frames in reverse order),
/// so outer local variables remain visible and mutations never leak
/// into the global fact store. Separates `retracted_facts` from `retracted_rules`.
#[derive(Debug, Clone, Default)]
pub struct DataContext {
    object_store: HashMap<String, FactValue>,
    local_scopes: Vec<HashMap<String, FactValue>>,
    retracted_facts: HashSet<String>,
    retracted_rules: HashSet<String>,
    modified_keys: HashSet<String>,
    variable_change_count: u64,
    is_complete: bool,
    change_listener: Option<FactListenerHandle>,
    custom_functions: HashMap<String, CustomFunctionHandle>,
    /// Kleene three-valued logic for conditions (`engine::expr_eval::kleene`); off by default.
    pub(crate) three_valued: bool,
}

impl DataContext {
    /// Creates a new, empty data context.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets an optional observer callback for fact lifecycle mutations.
    pub fn set_change_listener(&mut self, listener: Option<FactListenerHandle>) {
        self.change_listener = listener;
    }

    /// Builder method configuring an observer callback.
    #[must_use]
    pub fn with_change_listener(mut self, listener: FactListenerHandle) -> Self {
        self.change_listener = Some(listener);
        self
    }

    /// Registers a custom function callable from rule conditions and actions.
    pub fn register_function<N, F>(&mut self, name: N, func: F)
    where
        N: Into<String>,
        F: Fn(&[FactValue]) -> Result<FactValue> + Send + Sync + 'static,
    {
        self.custom_functions
            .insert(name.into(), CustomFunctionHandle(Arc::new(func)));
    }

    /// Returns `true` if a custom function with `name` is registered on this context.
    #[must_use]
    pub fn has_function(&self, name: &str) -> bool {
        self.custom_functions.contains_key(name)
    }

    /// Invokes a custom function registered on this context.
    ///
    /// # Errors
    ///
    /// Returns [`StreamError::EvaluationError`] if the function is not registered or fails.
    pub fn call_function(&self, name: &str, args: &[FactValue]) -> Result<FactValue> {
        let Some(handle) = self.custom_functions.get(name) else {
            return Err(StreamError::EvaluationError(format!(
                "Unknown custom function '{name}'"
            )));
        };
        (handle.0)(args)
    }

    fn upsert_global(&mut self, k: String, v: FactValue) {
        let old = self.object_store.insert(k.clone(), v.clone());
        self.retracted_facts.remove(&k);
        self.modified_keys.insert(k.clone());
        self.variable_change_count += 1;
        if let Some(cb) = &self.change_listener {
            let event = match old {
                Some(old_val) => FactChangeEvent::Modified {
                    key: k,
                    old_value: old_val,
                    new_value: v,
                },
                None => FactChangeEvent::Added { key: k, value: v },
            };
            (cb.0)(&event);
        }
    }

    /// Stores or replaces a top-level domain fact in working memory.
    pub fn insert<K: Into<String>, V: Into<FactValue>>(&mut self, key: K, value: V) {
        self.upsert_global(key.into(), value.into());
    }

    /// Retrieves a fact by key identifier, prioritizing lexical scopes over the global store.
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&FactValue> {
        for frame in self.local_scopes.iter().rev() {
            if let Some(val) = frame.get(key) {
                return Some(val);
            }
        }
        if self.retracted_facts.contains(key) {
            return None;
        }
        self.object_store.get(key)
    }

    /// Mutates an existing local variable in the closest enclosing scope, or updates the global store.
    pub fn set<K: Into<String>, V: Into<FactValue>>(&mut self, key: K, value: V) {
        let k = key.into();
        let v = value.into();

        for frame in self.local_scopes.iter_mut().rev() {
            if let std::collections::hash_map::Entry::Occupied(mut e) = frame.entry(k.clone()) {
                e.insert(v);
                return;
            }
        }

        self.upsert_global(k, v);
    }

    /// Pushes a new ephemeral local scope frame onto the scope stack.
    pub fn push_local_scope(&mut self) {
        self.local_scopes.push(HashMap::new());
    }

    /// Pops the active local scope frame, discarding all inner ephemeral variables.
    pub fn pop_local_scope(&mut self) {
        self.local_scopes.pop();
    }

    /// Executes a closure wrapped within a local scope frame, ensuring clean unwinding.
    pub fn with_local_scope<F, R>(&mut self, f: F) -> R
    where
        F: FnOnce(&mut Self) -> R,
    {
        self.push_local_scope();
        let result = f(self);
        self.pop_local_scope();
        result
    }

    /// Declares or updates a local variable in the active (topmost) scope frame.
    pub fn set_local<K: Into<String>, V: Into<FactValue>>(&mut self, key: K, value: V) {
        if self.local_scopes.is_empty() {
            self.local_scopes.push(HashMap::new());
        }
        if let Some(top) = self.local_scopes.last_mut() {
            top.insert(key.into(), value.into());
        }
    }

    /// Checks whether an identifier exists in any active local scope frame.
    #[must_use]
    pub fn is_local_variable(&self, key: &str) -> bool {
        self.local_scopes.iter().rev().any(|f| f.contains_key(key))
    }

    /// Retracts a fact, making it invisible to rule evaluations without deleting underlying data.
    pub fn retract_fact(&mut self, key: &str) {
        let was_inserted = self.retracted_facts.insert(key.to_string());
        self.modified_keys.insert(key.to_string());
        self.variable_change_count += 1;
        if was_inserted {
            if let Some(cb) = &self.change_listener {
                if let Some(val) = self.object_store.get(key) {
                    let event = FactChangeEvent::Removed {
                        key: key.to_string(),
                        value: val.clone(),
                    };
                    (cb.0)(&event);
                }
            }
        }
    }

    /// Checks whether a fact key is currently retracted.
    #[must_use]
    pub fn is_retracted(&self, key: &str) -> bool {
        self.retracted_facts.contains(key)
    }

    /// Retracts a rule by name so it cannot fire in subsequent inference cycles.
    pub fn retract_rule(&mut self, name: &str) {
        self.retracted_rules.insert(name.to_string());
        self.variable_change_count += 1;
    }

    /// Checks whether a rule name is currently retracted.
    #[must_use]
    pub fn is_rule_retracted(&self, name: &str) -> bool {
        self.retracted_rules.contains(name)
    }

    /// Clears all retracted rules, allowing them to participate in future cycles.
    pub fn clear_retracted_rules(&mut self) {
        self.retracted_rules.clear();
    }

    /// Clears all active fact and rule retractions, restoring visibility.
    pub fn reset_retractions(&mut self) {
        self.retracted_facts.clear();
        self.retracted_rules.clear();
    }

    /// Returns the number of variable changes recorded in this context.
    #[must_use]
    pub const fn change_count(&self) -> u64 {
        self.variable_change_count
    }

    /// Resets the change counter and set of modified keys (called between inference cycles).
    pub fn reset_change_count(&mut self) {
        self.variable_change_count = 0;
        self.modified_keys.clear();
    }

    /// Returns a reference to the set of keys modified during the active cycle.
    #[must_use]
    pub const fn modified_keys(&self) -> &HashSet<String> {
        &self.modified_keys
    }

    /// Marks the context as complete, halting further rule evaluation cycles.
    pub fn complete(&mut self) {
        self.is_complete = true;
    }

    /// Returns true if rule execution was signaled to complete.
    #[must_use]
    pub const fn is_complete(&self) -> bool {
        self.is_complete
    }

    /// Returns a snapshot map of all active, non-retracted facts in the global store.
    #[must_use]
    pub fn all_facts(&self) -> HashMap<String, FactValue> {
        self.object_store
            .iter()
            .filter(|(k, _)| !self.retracted_facts.contains(*k))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    }

    /// Retracts a fact key, alias for [`DataContext::retract_fact`].
    pub fn retract(&mut self, key: &str) {
        self.retract_fact(key);
    }

    /// Returns a vector of all currently retracted fact keys.
    #[must_use]
    pub fn all_retracted_keys(&self) -> Vec<String> {
        self.retracted_facts.iter().cloned().collect()
    }

    /// Returns a vector of all currently retracted rule names.
    #[must_use]
    pub fn all_retracted_rules(&self) -> Vec<String> {
        self.retracted_rules.iter().cloned().collect()
    }
}
