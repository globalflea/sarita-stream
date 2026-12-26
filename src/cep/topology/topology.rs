// Copyright (c) 2026 the Sarita project authors

//! Runtime execution coordinator, event dispatcher, and watermark alignment for streaming topologies.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

use super::edge::{RoutePolicy, StageRuleContext, StreamTopologyEdge, StreamTopologyJoinEdge};
use super::queue::{EdgeQueue, MemoryEdgeQueue};
use crate::cep::RuleEvent;
use crate::cep::stream::EventStream;
use crate::cep::watermark::Watermark;
use crate::engine::{KnowledgeBase, RuleEngine};
use crate::error::StreamError;
use crate::model::data_context::DataContext;

/// Actor and runtime coordinator managing event propagation along directed streaming topologies.
pub struct StreamTopology {
    stages: HashMap<String, Arc<Mutex<EventStream>>>,
    stage_rules: RwLock<HashMap<String, Arc<Mutex<StageRuleContext>>>>,
    edges: Vec<StreamTopologyEdge>,
    join_edges: Vec<StreamTopologyJoinEdge>,
    edge_queues: HashMap<String, Arc<dyn EdgeQueue>>,
    is_running: Arc<AtomicBool>,
    watermarks: Arc<RwLock<HashMap<String, Watermark>>>,
}

impl StreamTopology {
    /// Constructs a new streaming topology.
    #[must_use]
    pub fn new(
        stages: HashMap<String, Arc<Mutex<EventStream>>>,
        edges: Vec<StreamTopologyEdge>,
        join_edges: Vec<StreamTopologyJoinEdge>,
    ) -> Self {
        let edge_queues = edges
            .iter()
            .map(|e| {
                let key = format!("{}:{}", e.source_stage, e.target_stage);
                (
                    key,
                    Arc::new(MemoryEdgeQueue::new(e.queue_policy)) as Arc<dyn EdgeQueue>,
                )
            })
            .collect();
        Self {
            stages,
            stage_rules: RwLock::new(HashMap::new()),
            edges,
            join_edges,
            edge_queues,
            is_running: Arc::new(AtomicBool::new(false)),
            watermarks: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Attaches a [`RuleEngine`], [`KnowledgeBase`], and [`DataContext`] to a named stage.
    pub fn set_stage_rules(
        &self,
        stage_name: impl Into<String>,
        engine: RuleEngine,
        knowledge_base: KnowledgeBase,
        data_context: DataContext,
    ) {
        let ctx = StageRuleContext {
            engine,
            knowledge_base,
            data_context,
        };
        self.stage_rules
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(stage_name.into(), Arc::new(Mutex::new(ctx)));
    }

    /// Returns a cloned snapshot of the [`DataContext`] for a stage, if configured.
    #[must_use]
    pub fn stage_context(&self, stage_name: &str) -> Option<DataContext> {
        let guard = self
            .stage_rules
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        Some(
            guard
                .get(stage_name)?
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .data_context
                .clone(),
        )
    }

    /// Starts event routing and activates pipeline execution across topology stages.
    ///
    /// # Errors
    /// Returns [`StreamError::EvaluationError`] if the topology is already running.
    pub fn start(&self) -> Result<(), StreamError> {
        if self.is_running.swap(true, Ordering::SeqCst) {
            return Err(StreamError::EvaluationError(
                "Topology is already running".into(),
            ));
        }
        Ok(())
    }

    /// Halts event propagation and stops all active topology workers.
    pub fn stop(&self) {
        self.is_running.store(false, Ordering::SeqCst);
    }

    /// Whether the topology is actively routing events.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.is_running.load(Ordering::Relaxed)
    }

    fn ingest_stage(&self, stage_name: &str, stage: &Arc<Mutex<EventStream>>, event: &RuleEvent) {
        let maybe_rules = self
            .stage_rules
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(stage_name)
            .cloned();
        let mut s = stage.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(rules_arc) = maybe_rules {
            let mut r = rules_arc.lock().unwrap_or_else(PoisonError::into_inner);
            let StageRuleContext {
                ref engine,
                ref knowledge_base,
                ref mut data_context,
            } = *r;
            let _ = s.ingest(
                event,
                Some(engine),
                Some(knowledge_base),
                Some(data_context),
            );
        } else {
            let _ = s.ingest(event, None, None, None);
        }
    }

    fn deliver_and_recurse(
        &self,
        stage_name: &str,
        event: &RuleEvent,
        visited: &mut HashSet<String>,
    ) {
        if !visited.contains(stage_name) {
            if let Some(dest) = self.stages.get(stage_name) {
                self.ingest_stage(stage_name, dest, event);
                visited.insert(stage_name.to_string());
                self.dispatch_recursive(event, stage_name, visited);
                visited.remove(stage_name);
            }
        }
    }

    /// Ingests a new event directly into a named entrypoint stage in the topology.
    ///
    /// # Errors
    /// Returns [`StreamError::EvaluationError`] if the topology is not running or if `stage_name` is not found.
    pub fn ingest(&self, event: &RuleEvent, stage_name: &str) -> Result<(), StreamError> {
        if !self.is_running() {
            return Err(StreamError::EvaluationError(
                "Topology is not running".into(),
            ));
        }
        let stage = self.stages.get(stage_name).ok_or_else(|| {
            StreamError::EvaluationError(format!("Stage '{stage_name}' not found"))
        })?;
        self.ingest_stage(stage_name, stage, event);
        self.dispatch_recursive(event, stage_name, &mut HashSet::from([stage_name.into()]));
        Ok(())
    }

    fn dispatch_joins(&self, event: &RuleEvent, src: &str, visited: &mut HashSet<String>) {
        for j in &self.join_edges {
            if visited.contains(&j.target_stage) {
                continue;
            }
            let mut emitted = Vec::new();
            if j.left_stage == src {
                emitted.extend(j.coordinator.ingest_left(event));
            }
            if j.right_stage == src {
                emitted.extend(j.coordinator.ingest_right(event));
            }
            for joined in &emitted {
                self.deliver_and_recurse(&j.target_stage, &j.map_joined(joined), visited);
            }
        }
    }

    fn dispatch_recursive(&self, event: &RuleEvent, src: &str, visited: &mut HashSet<String>) {
        for edge in &self.edges {
            if edge.source_stage != src || visited.contains(&edge.target_stage) {
                continue;
            }
            let queue_key = format!("{}:{}", edge.source_stage, edge.target_stage);
            let queued = if let Some(q) = self.edge_queues.get(&queue_key) {
                q.push(event.clone());
                std::iter::from_fn(|| q.pop()).collect::<Vec<_>>()
            } else {
                vec![event.clone()]
            };
            for q_ev in &queued {
                match &edge.policy {
                    RoutePolicy::Forward => {
                        self.deliver_and_recurse(&edge.target_stage, q_ev, visited);
                    }
                    RoutePolicy::Filter(pred) if pred(q_ev) => {
                        self.deliver_and_recurse(&edge.target_stage, q_ev, visited);
                    }
                    RoutePolicy::Filter(_) => {}
                    RoutePolicy::Transform(tx) => {
                        if let Some(t) = tx(q_ev) {
                            self.deliver_and_recurse(&edge.target_stage, &t, visited);
                        }
                    }
                    RoutePolicy::ContentRouter(router) => {
                        for t in router(q_ev) {
                            self.deliver_and_recurse(&t, q_ev, visited);
                        }
                    }
                }
            }
        }
        self.dispatch_joins(event, src, visited);
    }

    /// Records an event-time watermark for a specific stage and advances dependent joins.
    pub fn advance_watermark(&self, stage_name: &str, watermark: &Watermark) {
        self.watermarks
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(stage_name.to_string(), *watermark);
        for j in &self.join_edges {
            let mut unmatches = Vec::new();
            if j.left_stage == stage_name {
                unmatches.extend(j.coordinator.advance_left_watermark(*watermark));
            }
            if j.right_stage == stage_name {
                unmatches.extend(j.coordinator.advance_right_watermark(*watermark));
            }
            for joined in &unmatches {
                self.deliver_and_recurse(
                    &j.target_stage,
                    &j.map_joined(joined),
                    &mut HashSet::new(),
                );
            }
        }
    }

    /// Computes the synchronized input watermark for a target stage across all upstream producers.
    #[must_use]
    pub fn aligned_watermark(&self, target_stage: &str) -> Option<Watermark> {
        let mut up = HashSet::new();
        for e in &self.edges {
            if e.target_stage == target_stage {
                up.insert(e.source_stage.as_str());
            }
        }
        for j in &self.join_edges {
            if j.target_stage == target_stage {
                up.insert(j.left_stage.as_str());
                up.insert(j.right_stage.as_str());
            }
        }
        let wm_map = self
            .watermarks
            .read()
            .unwrap_or_else(PoisonError::into_inner);
        if up.is_empty() {
            return wm_map.get(target_stage).copied();
        }
        let mut min_wm = None;
        for stage in up {
            let wm = wm_map.get(stage)?;
            min_wm = Some(min_wm.map_or(*wm, |prev: Watermark| prev.min(*wm)));
        }
        min_wm
    }

    /// Accesses a registered [`EventStream`] stage by name.
    #[must_use]
    pub fn stage(&self, name: &str) -> Option<&Arc<Mutex<EventStream>>> {
        self.stages.get(name)
    }

    /// Returns the edge queue for a directed pair of stages.
    #[must_use]
    pub fn edge_queue(&self, src: &str, dst: &str) -> Option<&Arc<dyn EdgeQueue>> {
        self.edge_queues.get(&format!("{src}:{dst}"))
    }
}
