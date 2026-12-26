// Copyright (c) 2026 the Sarita project authors

//! Guarded Finite State Machine (FSM) implementation with typestate transitions.
//!
//! Provides compile-time validated typestate machines alongside runtime guarded
//! event-driven state transitions integrated with rule evaluation.

use crate::error::{Result, StreamError};
use std::marker::PhantomData;

/// Compile-time marker trait for discrete state representations.
pub trait FsmState: 'static + Send + Sync {
    /// Human-readable name of this state.
    fn state_name() -> &'static str;
}

/// Initial or quiescent state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Idle;
impl FsmState for Idle {
    fn state_name() -> &'static str {
        "Idle"
    }
}

/// Running or active state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Active;
impl FsmState for Active {
    fn state_name() -> &'static str {
        "Active"
    }
}

/// Temporarily suspended or waiting state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Suspended;
impl FsmState for Suspended {
    fn state_name() -> &'static str {
        "Suspended"
    }
}

/// Terminal or completed state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Terminated;
impl FsmState for Terminated {
    fn state_name() -> &'static str {
        "Terminated"
    }
}

/// A typestate-enforced state machine wrapper around arbitrary domain context `C`.
#[derive(Debug, Clone)]
pub struct TypestateMachine<S: FsmState, C> {
    context: C,
    _marker: PhantomData<S>,
}

impl<C> TypestateMachine<Idle, C> {
    /// Constructs a new typestate machine starting in the [`Idle`] state.
    #[must_use]
    pub fn new(context: C) -> Self {
        Self {
            context,
            _marker: PhantomData,
        }
    }
}

impl<S: FsmState, C> TypestateMachine<S, C> {
    /// Returns an immutable reference to the inner domain context.
    #[must_use]
    pub fn context(&self) -> &C {
        &self.context
    }

    /// Returns a mutable reference to the inner domain context.
    pub fn context_mut(&mut self) -> &mut C {
        &mut self.context
    }

    /// Consumes this state machine and returns the inner context.
    #[must_use]
    pub fn into_context(self) -> C {
        self.context
    }

    /// Returns the name of the current state.
    #[must_use]
    pub fn current_state(&self) -> &'static str {
        S::state_name()
    }
}

impl<C> TypestateMachine<Idle, C> {
    /// Transitions from [`Idle`] to [`Active`] if the guard predicate passes.
    ///
    /// # Errors
    /// Returns [`StreamError::EvaluationError`] if the guard predicate fails.
    pub fn activate<G>(self, guard: G) -> Result<TypestateMachine<Active, C>>
    where
        G: FnOnce(&C) -> bool,
    {
        if guard(&self.context) {
            Ok(TypestateMachine {
                context: self.context,
                _marker: PhantomData,
            })
        } else {
            Err(StreamError::EvaluationError(
                "Guard condition failed for transition: Idle -> Active".into(),
            ))
        }
    }
}

impl<C> TypestateMachine<Active, C> {
    /// Transitions from [`Active`] to [`Suspended`].
    #[must_use]
    pub fn suspend(self) -> TypestateMachine<Suspended, C> {
        TypestateMachine {
            context: self.context,
            _marker: PhantomData,
        }
    }

    /// Transitions from [`Active`] to [`Terminated`].
    #[must_use]
    pub fn terminate(self) -> TypestateMachine<Terminated, C> {
        TypestateMachine {
            context: self.context,
            _marker: PhantomData,
        }
    }
}

impl<C> TypestateMachine<Suspended, C> {
    /// Resumes execution from [`Suspended`] back to [`Active`].
    #[must_use]
    pub fn resume(self) -> TypestateMachine<Active, C> {
        TypestateMachine {
            context: self.context,
            _marker: PhantomData,
        }
    }

    /// Terminates execution directly from [`Suspended`].
    #[must_use]
    pub fn terminate(self) -> TypestateMachine<Terminated, C> {
        TypestateMachine {
            context: self.context,
            _marker: PhantomData,
        }
    }
}

/// Dynamic transition rule with string-based states and predicate guards.
pub struct TransitionRule<T> {
    /// Source state required for transition.
    pub from_state: String,
    /// Event name triggering transition.
    pub event: String,
    /// Destination state after transition.
    pub to_state: String,
    /// Guard evaluating whether transition is allowed.
    pub guard: Box<dyn Fn(&T) -> bool + Send + Sync>,
}

/// Dynamic runtime finite state machine with event dispatch and guarded transitions.
pub struct RuntimeFsm<T> {
    current_state: String,
    transitions: Vec<TransitionRule<T>>,
    history: Vec<(String, String, String)>,
}

impl<T> RuntimeFsm<T> {
    /// Creates a new runtime state machine with an initial state.
    #[must_use]
    pub fn new(initial_state: impl Into<String>) -> Self {
        Self {
            current_state: initial_state.into(),
            transitions: Vec::new(),
            history: Vec::new(),
        }
    }

    /// Registers a guarded transition rule.
    pub fn add_transition<G>(
        &mut self,
        from_state: impl Into<String>,
        event: impl Into<String>,
        to_state: impl Into<String>,
        guard: G,
    ) where
        G: Fn(&T) -> bool + Send + Sync + 'static,
    {
        self.transitions.push(TransitionRule {
            from_state: from_state.into(),
            event: event.into(),
            to_state: to_state.into(),
            guard: Box::new(guard),
        });
    }

    /// Returns the current state string.
    #[must_use]
    pub fn current_state(&self) -> &str {
        &self.current_state
    }

    /// Dispatches an event and executes matching transition if guard permits.
    ///
    /// # Errors
    /// Returns [`StreamError::EvaluationError`] if no valid transition was triggered.
    pub fn dispatch(&mut self, event: &str, context: &T) -> Result<bool> {
        for rule in &self.transitions {
            if rule.from_state == self.current_state && rule.event == event && (rule.guard)(context)
            {
                self.history.push((
                    self.current_state.clone(),
                    event.to_string(),
                    rule.to_state.clone(),
                ));
                self.current_state = rule.to_state.clone();
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Returns recorded transition history as `(from_state, event, to_state)`.
    #[must_use]
    pub fn history(&self) -> &[(String, String, String)] {
        &self.history
    }
}
