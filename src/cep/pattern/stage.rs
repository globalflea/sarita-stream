// Copyright (c) 2026 the Sarita project authors

//! Stage definitions, repetition quantifiers, and contiguity policies for CEP patterns.

use crate::cep::event::RuleEvent;
use std::collections::HashMap;
use std::sync::Arc;

/// Defines the contiguity semantics between consecutive stages in a sequence pattern.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PatternContiguity {
    /// Relaxed contiguity (`followedBy` / `A -> B`):
    /// Permits arbitrary irrelevant events between stages within the temporal window.
    #[default]
    Relaxed,
    /// Strict contiguity (`followedByStrict` / `A => B`):
    /// Requires that the next stage matches the immediate next event in the stream partition.
    Strict,
}

/// Defines repetition quantifiers for complex event pattern stages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum PatternQuantifier {
    /// Exactly one occurrence (default).
    #[default]
    Once,
    /// One or more occurrences (`+`).
    OneOrMore,
    /// Zero or more occurrences (`*`).
    ZeroOrMore,
    /// Exact count of occurrences (`{n}`).
    Exact(usize),
    /// Range of occurrences (`{min, max}`).
    Range(usize, usize),
}

impl PatternQuantifier {
    /// Minimum occurrences required to satisfy this stage.
    #[must_use]
    pub const fn min_occurrences(&self) -> usize {
        match self {
            Self::Once | Self::OneOrMore => 1,
            Self::ZeroOrMore => 0,
            Self::Exact(n) => *n,
            Self::Range(min, _) => *min,
        }
    }

    /// Maximum occurrences permitted for this stage.
    #[must_use]
    pub const fn max_occurrences(&self) -> usize {
        match self {
            Self::Once => 1,
            Self::OneOrMore | Self::ZeroOrMore => usize::MAX,
            Self::Exact(n) => *n,
            Self::Range(_, max) => *max,
        }
    }
}

/// Predicate evaluated on a candidate event with access to previously matched events.
pub type StagePredicate =
    Arc<dyn Fn(&RuleEvent, &HashMap<String, RuleEvent>) -> bool + Send + Sync>;

/// A stage within a sequential pattern representing an expected event condition.
#[derive(Clone)]
pub struct PatternStage {
    /// Unique identifier for this stage.
    name: String,
    /// Repetition quantifier.
    quantifier: PatternQuantifier,
    /// Stage matching predicate.
    predicate: StagePredicate,
}

impl PatternStage {
    /// Creates a new pattern stage.
    #[must_use]
    pub fn new<F>(name: impl Into<String>, quantifier: PatternQuantifier, predicate: F) -> Self
    where
        F: Fn(&RuleEvent, &HashMap<String, RuleEvent>) -> bool + Send + Sync + 'static,
    {
        Self {
            name: name.into(),
            quantifier,
            predicate: Arc::new(predicate),
        }
    }

    /// Returns the stage name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns the stage quantifier.
    #[must_use]
    pub const fn quantifier(&self) -> PatternQuantifier {
        self.quantifier
    }

    /// Evaluates the predicate on a candidate event given previously matched stage events.
    #[must_use]
    pub fn matches(&self, event: &RuleEvent, matched: &HashMap<String, RuleEvent>) -> bool {
        (self.predicate)(event, matched)
    }
}

impl std::fmt::Debug for PatternStage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PatternStage")
            .field("name", &self.name)
            .field("quantifier", &self.quantifier)
            .finish_non_exhaustive()
    }
}

/// A negative condition (inhibitor) that suppresses an active pattern run if matched.
#[derive(Clone)]
pub struct NegativeCondition {
    /// Identifier for this negative condition.
    name: String,
    /// Inhibitor predicate.
    predicate: StagePredicate,
}

impl NegativeCondition {
    /// Creates a new negative condition.
    #[must_use]
    pub fn new<F>(name: impl Into<String>, predicate: F) -> Self
    where
        F: Fn(&RuleEvent, &HashMap<String, RuleEvent>) -> bool + Send + Sync + 'static,
    {
        Self {
            name: name.into(),
            predicate: Arc::new(predicate),
        }
    }

    /// Returns the condition name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Evaluates whether the candidate event satisfies this inhibitor condition.
    #[must_use]
    pub fn matches(&self, event: &RuleEvent, matched: &HashMap<String, RuleEvent>) -> bool {
        (self.predicate)(event, matched)
    }
}

impl std::fmt::Debug for NegativeCondition {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NegativeCondition")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}
