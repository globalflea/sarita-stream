// Copyright (c) 2026 the Sarita project authors

//! Fluent builder for assembling, validating, and checking cycles in streaming DAG topologies.

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

use super::edge::{
    JoinTransformFn, QueuePolicy, RoutePolicy, RouteTransformFn, StageRuleContext,
    StreamTopologyEdge, StreamTopologyJoinEdge,
};
use super::topology::StreamTopology;
use crate::cep::RuleEvent;
use crate::cep::join::TemporalJoinCoordinator;
use crate::cep::stream::EventStream;
use crate::engine::{KnowledgeBase, RuleEngine};
use crate::error::StreamError;
use crate::model::data_context::DataContext;

/// Filter closure applied per target stage during a fan-out broadcast.
pub type FanOutFilterFn = Arc<dyn Fn(&RuleEvent, &str) -> bool + Send + Sync>;

/// Fluent builder for constructing and verifying directed streaming DAG topologies.
#[derive(Default)]
pub struct StreamTopologyBuilder {
    stages: HashMap<String, Arc<Mutex<EventStream>>>,
    stage_rules: HashMap<String, StageRuleContext>,
    edges: Vec<StreamTopologyEdge>,
    join_edges: Vec<StreamTopologyJoinEdge>,
    cycles_permitted: bool,
}

impl StreamTopologyBuilder {
    /// Creates a new, empty topology builder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a named [`EventStream`] stage into the topology.
    pub fn add_stage<S: Into<String>>(&mut self, name: S, stream: EventStream) -> &mut Self {
        self.stages
            .insert(name.into(), Arc::new(Mutex::new(stream)));
        self
    }

    /// Registers a named [`EventStream`] stage along with its [`RuleEngine`], [`KnowledgeBase`], and [`DataContext`].
    pub fn add_stage_with_rules<S: Into<String>>(
        &mut self,
        name: S,
        stream: EventStream,
        engine: RuleEngine,
        knowledge_base: KnowledgeBase,
        data_context: DataContext,
    ) -> &mut Self {
        let stage_name = name.into();
        self.stages
            .insert(stage_name.clone(), Arc::new(Mutex::new(stream)));
        self.stage_rules.insert(
            stage_name,
            StageRuleContext {
                engine,
                knowledge_base,
                data_context,
            },
        );
        self
    }

    /// Connects an upstream stage to a downstream stage with an optional routing policy.
    pub fn pipe<S: Into<String>>(
        &mut self,
        source_stage: S,
        target_stage: S,
        policy: RoutePolicy,
        queue_policy: QueuePolicy,
    ) -> &mut Self {
        self.edges.push(StreamTopologyEdge::new(
            source_stage,
            target_stage,
            policy,
            queue_policy,
        ));
        self
    }

    /// Connects an upstream stage to a downstream stage with a custom transformation closure.
    pub fn pipe_transform<S, F>(
        &mut self,
        source_stage: S,
        target_stage: S,
        queue_policy: QueuePolicy,
        transform: F,
    ) -> &mut Self
    where
        S: Into<String>,
        F: Fn(&RuleEvent) -> Option<RuleEvent> + Send + Sync + 'static,
    {
        let tx: RouteTransformFn = Arc::new(transform);
        self.pipe(
            source_stage,
            target_stage,
            RoutePolicy::Transform(tx),
            queue_policy,
        )
    }

    /// Broadcasts events from a single upstream stage to multiple downstream target stages.
    pub fn fan_out<S: AsRef<str>>(
        &mut self,
        source_stage: &str,
        target_stages: &[S],
        filter: Option<&FanOutFilterFn>,
    ) -> &mut Self {
        for target in target_stages {
            let p = if let Some(f) = filter {
                let f_clone = Arc::clone(f);
                let t_name = target.as_ref().to_string();
                RoutePolicy::Filter(Arc::new(move |evt| f_clone(evt, &t_name)))
            } else {
                RoutePolicy::Forward
            };
            self.pipe(source_stage, target.as_ref(), p, QueuePolicy::Unbounded);
        }
        self
    }

    /// Merges events from multiple upstream source stages into a single downstream target stage.
    pub fn fan_in<S: AsRef<str>>(&mut self, target_stage: &str, source_stages: &[S]) -> &mut Self {
        for source in source_stages {
            self.pipe(
                source.as_ref(),
                target_stage,
                RoutePolicy::Forward,
                QueuePolicy::Unbounded,
            );
        }
        self
    }

    /// Correlates events from two upstream stages using a [`TemporalJoinCoordinator`].
    pub fn join<S: Into<String>>(
        &mut self,
        left_stage: S,
        right_stage: S,
        target_stage: S,
        coordinator: Arc<TemporalJoinCoordinator>,
        transform: Option<JoinTransformFn>,
    ) -> &mut Self {
        self.join_edges.push(StreamTopologyJoinEdge {
            left_stage: left_stage.into(),
            right_stage: right_stage.into(),
            target_stage: target_stage.into(),
            coordinator,
            transform,
        });
        self
    }

    /// Configures whether feedback cycles are permitted in this topology.
    pub fn allow_cycles(&mut self, allow: bool) -> &mut Self {
        self.cycles_permitted = allow;
        self
    }

    /// Validates stage references, performs cycle detection, and instantiates the [`StreamTopology`].
    ///
    /// # Errors
    /// Returns [`StreamError::EvaluationError`] if a referenced stage is missing or if an illegal cycle is detected.
    pub fn build(&mut self) -> Result<StreamTopology, StreamError> {
        // 1. Verify all referenced stages exist
        for edge in &self.edges {
            if !self.stages.contains_key(&edge.source_stage) {
                return Err(StreamError::EvaluationError(format!(
                    "Source stage '{}' not found in topology",
                    edge.source_stage
                )));
            }
            if !self.stages.contains_key(&edge.target_stage) {
                return Err(StreamError::EvaluationError(format!(
                    "Target stage '{}' not found in topology",
                    edge.target_stage
                )));
            }
        }
        for join_edge in &self.join_edges {
            if !self.stages.contains_key(&join_edge.left_stage) {
                return Err(StreamError::EvaluationError(format!(
                    "Join left stage '{}' not found",
                    join_edge.left_stage
                )));
            }
            if !self.stages.contains_key(&join_edge.right_stage) {
                return Err(StreamError::EvaluationError(format!(
                    "Join right stage '{}' not found",
                    join_edge.right_stage
                )));
            }
            if !self.stages.contains_key(&join_edge.target_stage) {
                return Err(StreamError::EvaluationError(format!(
                    "Join target stage '{}' not found",
                    join_edge.target_stage
                )));
            }
        }

        // 2. Cycle detection unless explicitly permitted
        if !self.cycles_permitted {
            self.detect_cycles()?;
        }

        let topology = StreamTopology::new(
            std::mem::take(&mut self.stages),
            std::mem::take(&mut self.edges),
            std::mem::take(&mut self.join_edges),
        );
        for (stage_name, ctx) in std::mem::take(&mut self.stage_rules) {
            topology.set_stage_rules(stage_name, ctx.engine, ctx.knowledge_base, ctx.data_context);
        }
        Ok(topology)
    }

    fn detect_cycles(&self) -> Result<(), StreamError> {
        let mut adj: HashMap<&str, Vec<&str>> = HashMap::new();
        for name in self.stages.keys() {
            adj.insert(name.as_str(), Vec::new());
        }
        for edge in &self.edges {
            adj.entry(edge.source_stage.as_str())
                .or_default()
                .push(edge.target_stage.as_str());
        }
        for join in &self.join_edges {
            adj.entry(join.left_stage.as_str())
                .or_default()
                .push(join.target_stage.as_str());
            adj.entry(join.right_stage.as_str())
                .or_default()
                .push(join.target_stage.as_str());
        }

        let mut visited: HashSet<&str> = HashSet::new();
        let mut in_stack: HashSet<&str> = HashSet::new();
        let mut cycle_path: Vec<&str> = Vec::new();

        for &node in adj.keys() {
            if !visited.contains(node)
                && Self::dfs_cycle(node, &adj, &mut visited, &mut in_stack, &mut cycle_path)
            {
                return Err(StreamError::EvaluationError(format!(
                    "Cycle detected in streaming topology: {cycle_path:?}"
                )));
            }
        }

        Ok(())
    }

    fn dfs_cycle<'a>(
        u: &'a str,
        adj: &HashMap<&'a str, Vec<&'a str>>,
        visited: &mut HashSet<&'a str>,
        in_stack: &mut HashSet<&'a str>,
        cycle_path: &mut Vec<&'a str>,
    ) -> bool {
        visited.insert(u);
        in_stack.insert(u);
        cycle_path.push(u);

        if let Some(neighbors) = adj.get(u) {
            for &v in neighbors {
                if in_stack.contains(v) {
                    cycle_path.push(v);
                    return true;
                }
                if !visited.contains(v) && Self::dfs_cycle(v, adj, visited, in_stack, cycle_path) {
                    return true;
                }
            }
        }

        in_stack.remove(u);
        cycle_path.pop();
        false
    }
}
