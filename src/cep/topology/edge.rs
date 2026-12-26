// Copyright (c) 2026 the Sarita project authors

//! Directed communication edges and routing policies in streaming topologies.

use std::sync::Arc;

use crate::cep::RuleEvent;
use crate::cep::join::{JoinedRuleEvent, TemporalJoinCoordinator};
use crate::engine::{KnowledgeBase, RuleEngine};
use crate::model::data_context::DataContext;

/// Optional rule execution context bound to an individual topology stage.
pub struct StageRuleContext {
    /// Rule evaluation engine.
    pub engine: RuleEngine,
    /// Compiled knowledge base.
    pub knowledge_base: KnowledgeBase,
    /// Mutable working memory context.
    pub data_context: DataContext,
}

/// Predicate evaluating whether an event should cross a topology edge.
pub type RouteFilterFn = Arc<dyn Fn(&RuleEvent) -> bool + Send + Sync>;

/// Transformation closure converting an event along a topology edge.
pub type RouteTransformFn = Arc<dyn Fn(&RuleEvent) -> Option<RuleEvent> + Send + Sync>;

/// Content router determining one or more destination stage names.
pub type ContentRouterFn = Arc<dyn Fn(&RuleEvent) -> Vec<String> + Send + Sync>;

/// Transformation closure converting a joined event into a canonical rule event.
pub type JoinTransformFn = Arc<dyn Fn(&JoinedRuleEvent) -> RuleEvent + Send + Sync>;

/// Content-based routing or transformation policy executed along a topology edge.
#[derive(Clone)]
pub enum RoutePolicy {
    /// Unconditionally forwards events to the downstream stage.
    Forward,
    /// Forwards events only if they satisfy the boolean predicate.
    Filter(RouteFilterFn),
    /// Transforms an incoming event into a new event or suppresses it if `None`.
    Transform(RouteTransformFn),
    /// Routes a single event to multiple named target stages based on event attributes.
    ContentRouter(ContentRouterFn),
}

impl std::fmt::Debug for RoutePolicy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Forward => write!(f, "RoutePolicy::Forward"),
            Self::Filter(_) => write!(f, "RoutePolicy::Filter(<closure>)"),
            Self::Transform(_) => write!(f, "RoutePolicy::Transform(<closure>)"),
            Self::ContentRouter(_) => write!(f, "RoutePolicy::ContentRouter(<closure>)"),
        }
    }
}

/// Queue buffering and backpressure policy enforced on edge channels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueuePolicy {
    /// Unbounded FIFO queue.
    Unbounded,
    /// Bounded queue applying backpressure when capacity is reached.
    Bounded(usize),
    /// Bounded queue that drops the oldest queued event on overflow.
    DropOldest(usize),
    /// Bounded queue that drops the newest arriving event on overflow.
    DropNewest(usize),
}

/// A directed edge connecting an upstream source stage to a downstream target stage.
#[derive(Debug, Clone)]
pub struct StreamTopologyEdge {
    /// Name of the upstream source stage.
    pub source_stage: String,
    /// Name of the downstream target stage.
    pub target_stage: String,
    /// Routing policy applied to transferred events.
    pub policy: RoutePolicy,
    /// Queue buffering policy applied between stages.
    pub queue_policy: QueuePolicy,
}

impl StreamTopologyEdge {
    /// Creates a new directed topology edge.
    #[must_use]
    pub fn new<S: Into<String>>(
        source_stage: S,
        target_stage: S,
        policy: RoutePolicy,
        queue_policy: QueuePolicy,
    ) -> Self {
        Self {
            source_stage: source_stage.into(),
            target_stage: target_stage.into(),
            policy,
            queue_policy,
        }
    }
}

/// An edge correlating events from two upstream stages using a [`TemporalJoinCoordinator`].
#[derive(Clone)]
pub struct StreamTopologyJoinEdge {
    /// Left upstream stage name.
    pub left_stage: String,
    /// Right upstream stage name.
    pub right_stage: String,
    /// Target downstream stage receiving joined events.
    pub target_stage: String,
    /// Underlying temporal join coordinator.
    pub coordinator: Arc<TemporalJoinCoordinator>,
    /// Optional transformation mapping joined events to output events.
    pub transform: Option<JoinTransformFn>,
}

impl StreamTopologyJoinEdge {
    /// Maps a [`JoinedRuleEvent`] to a canonical [`RuleEvent`] using `self.transform` or a default merge.
    #[must_use]
    pub fn map_joined(&self, joined: &JoinedRuleEvent) -> RuleEvent {
        if let Some(tx) = &self.transform {
            return tx(joined);
        }
        let mut merged = std::collections::HashMap::new();
        if let Some(left) = joined.left_event() {
            for (k, v) in left.payload() {
                merged.insert(format!("left.{k}"), v.clone());
                merged.entry(k.clone()).or_insert_with(|| v.clone());
            }
        }
        if let Some(right) = joined.right_event() {
            for (k, v) in right.payload() {
                merged.insert(format!("right.{k}"), v.clone());
                merged.insert(k.clone(), v.clone());
            }
        }
        RuleEvent::new(
            joined.id(),
            joined.join_id(),
            "JOINED_EVENT",
            joined.timestamp(),
            merged,
        )
    }
}

impl std::fmt::Debug for StreamTopologyJoinEdge {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StreamTopologyJoinEdge")
            .field("left_stage", &self.left_stage)
            .field("right_stage", &self.right_stage)
            .field("target_stage", &self.target_stage)
            .field("coordinator", &"<TemporalJoinCoordinator>")
            .field("has_transform", &self.transform.is_some())
            .finish()
    }
}
