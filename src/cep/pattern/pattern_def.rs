// Copyright (c) 2026 the Sarita project authors

//! Declarative complex event sequence pattern definition and builder.

use super::stage::{NegativeCondition, PatternContiguity, PatternQuantifier, PatternStage};
use crate::cep::event::RuleEvent;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

/// Key extractor function mapping an event to an isolated partition key.
pub type KeyExtractor = Arc<dyn Fn(&RuleEvent) -> String + Send + Sync>;

/// Declarative specification for a complex event sequence pattern.
#[derive(Clone)]
pub struct Pattern {
    /// Unique pattern identifier.
    id: String,
    /// Human-readable pattern name.
    name: String,
    /// Maximum time interval from the first event to the final match.
    window: Duration,
    /// Contiguity policy between stages.
    contiguity: PatternContiguity,
    /// Ordered sequence of stages.
    stages: Vec<PatternStage>,
    /// Inhibitor conditions suppressing active runs.
    negative_conditions: Vec<NegativeCondition>,
    /// Partition key extractor.
    partition_key_extractor: Option<KeyExtractor>,
}

impl Pattern {
    /// Creates a new pattern with default 60s relaxed contiguity window.
    #[must_use]
    pub fn new(id: impl Into<String>) -> Self {
        let id_str = id.into();
        Self {
            name: id_str.clone(),
            id: id_str,
            window: Duration::from_secs(60),
            contiguity: PatternContiguity::Relaxed,
            stages: Vec::new(),
            negative_conditions: Vec::new(),
            partition_key_extractor: None,
        }
    }

    /// Sets human-readable name.
    #[must_use]
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = name.into();
        self
    }

    /// Sets maximum duration window.
    #[must_use]
    pub const fn within(mut self, window: Duration) -> Self {
        self.window = window;
        self
    }

    /// Sets pattern contiguity.
    #[must_use]
    pub const fn with_contiguity(mut self, contiguity: PatternContiguity) -> Self {
        self.contiguity = contiguity;
        self
    }

    /// Sets partition key extractor.
    #[must_use]
    pub fn partition_by<F>(mut self, extractor: F) -> Self
    where
        F: Fn(&RuleEvent) -> String + Send + Sync + 'static,
    {
        self.partition_key_extractor = Some(Arc::new(extractor));
        self
    }

    /// Adds the initial stage of the pattern.
    #[must_use]
    pub fn where_stage<F>(
        mut self,
        name: impl Into<String>,
        quantifier: PatternQuantifier,
        predicate: F,
    ) -> Self
    where
        F: Fn(&RuleEvent, &HashMap<String, RuleEvent>) -> bool + Send + Sync + 'static,
    {
        self.stages
            .push(PatternStage::new(name, quantifier, predicate));
        self
    }

    /// Adds a subsequent stage under relaxed contiguity.
    #[must_use]
    pub fn followed_by<F>(
        mut self,
        name: impl Into<String>,
        quantifier: PatternQuantifier,
        predicate: F,
    ) -> Self
    where
        F: Fn(&RuleEvent, &HashMap<String, RuleEvent>) -> bool + Send + Sync + 'static,
    {
        self.stages
            .push(PatternStage::new(name, quantifier, predicate));
        self
    }

    /// Adds a subsequent stage enforcing strict contiguity.
    #[must_use]
    pub fn followed_by_strict<F>(
        mut self,
        name: impl Into<String>,
        quantifier: PatternQuantifier,
        predicate: F,
    ) -> Self
    where
        F: Fn(&RuleEvent, &HashMap<String, RuleEvent>) -> bool + Send + Sync + 'static,
    {
        self.contiguity = PatternContiguity::Strict;
        self.stages
            .push(PatternStage::new(name, quantifier, predicate));
        self
    }

    /// Adds a negative inhibitor condition (`notFollowedBy`).
    #[must_use]
    pub fn not_followed_by<F>(mut self, name: impl Into<String>, predicate: F) -> Self
    where
        F: Fn(&RuleEvent, &HashMap<String, RuleEvent>) -> bool + Send + Sync + 'static,
    {
        self.negative_conditions
            .push(NegativeCondition::new(name, predicate));
        self
    }

    /// Unique pattern ID.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Pattern display name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Temporal duration window.
    #[must_use]
    pub const fn window(&self) -> Duration {
        self.window
    }

    /// Contiguity mode.
    #[must_use]
    pub const fn contiguity(&self) -> PatternContiguity {
        self.contiguity
    }

    /// Stages sequence.
    #[must_use]
    pub fn stages(&self) -> &[PatternStage] {
        &self.stages
    }

    /// Negative conditions.
    #[must_use]
    pub fn negative_conditions(&self) -> &[NegativeCondition] {
        &self.negative_conditions
    }

    /// Extracts partition key for an event if configured.
    #[must_use]
    pub fn partition_key_for(&self, event: &RuleEvent) -> String {
        self.partition_key_extractor
            .as_ref()
            .map_or_else(String::new, |f| f(event))
    }
}

impl std::fmt::Debug for Pattern {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Pattern")
            .field("id", &self.id)
            .field("name", &self.name)
            .field("window", &self.window)
            .field("contiguity", &self.contiguity)
            .field("stages", &self.stages)
            .field("negative_conditions", &self.negative_conditions)
            .finish_non_exhaustive()
    }
}
