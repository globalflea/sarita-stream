// Copyright (c) 2026 the Sarita project authors

//! Fluent builder for assembling, validating, and instantiating an end-to-end [`StreamPipeline`].

use super::batch_policy::SinkBatchPolicy;
use super::binding::{PipelineSinkBinding, PipelineSourceBinding, SinkFilter};
use super::buffered_sink::BufferedStreamSink;
use super::pipeline::StreamPipeline;
use super::schema::{DeadLetterPolicy, EventSchema};
use super::sink::StreamSink;
use super::source::StreamSource;
use crate::cep::join::TemporalJoinCoordinator;
use crate::cep::topology::{QueuePolicy, RoutePolicy, StreamTopologyBuilder};
use crate::cep::{EventStream, JoinedRuleEvent, RuleEvent};
use crate::error::{Result, StreamError};
use std::collections::HashSet;
use std::sync::Arc;

/// Fluent builder for assembling and validating an in-flight [`StreamPipeline`].
#[derive(Default)]
pub struct StreamPipelineBuilder {
    topology_builder: StreamTopologyBuilder,
    stages: HashSet<String>,
    source_bindings: Vec<PipelineSourceBinding>,
    sink_bindings: Vec<PipelineSinkBinding>,
}

impl StreamPipelineBuilder {
    /// Creates a new, empty pipeline builder.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers a named [`EventStream`] stage into the underlying topology.
    #[must_use]
    pub fn add_stage(mut self, name: impl Into<String>, stream: EventStream) -> Self {
        let n = name.into();
        self.stages.insert(n.clone());
        self.topology_builder.add_stage(n, stream);
        self
    }

    /// Connects an upstream stage to a downstream stage forwarding events.
    #[must_use]
    pub fn pipe(mut self, from: &str, to: &str) -> Self {
        self.topology_builder
            .pipe(from, to, RoutePolicy::Forward, QueuePolicy::Unbounded);
        self
    }

    /// Connects an upstream stage to a downstream stage with custom routing and queuing policies.
    #[must_use]
    pub fn pipe_with_policy(
        mut self,
        from: &str,
        to: &str,
        route_policy: RoutePolicy,
        queue_policy: QueuePolicy,
    ) -> Self {
        self.topology_builder
            .pipe(from, to, route_policy, queue_policy);
        self
    }

    /// Connects an upstream stage to a downstream stage with a custom transformation closure.
    #[must_use]
    pub fn pipe_with_transform<F>(mut self, from: &str, to: &str, transform: F) -> Self
    where
        F: Fn(&RuleEvent) -> Option<RuleEvent> + Send + Sync + 'static,
    {
        self.topology_builder.pipe(
            from,
            to,
            RoutePolicy::Transform(Arc::new(transform)),
            QueuePolicy::Unbounded,
        );
        self
    }

    /// Broadcasts events from a source stage to multiple target stages.
    #[must_use]
    pub fn fan_out(mut self, from: &str, targets: &[&str]) -> Self {
        self.topology_builder.fan_out(from, targets, None);
        self
    }

    /// Merges events from multiple upstream stages into a single target stage.
    #[must_use]
    pub fn fan_in(mut self, from_stages: &[&str], to_stage: &str) -> Self {
        self.topology_builder.fan_in(to_stage, from_stages);
        self
    }

    /// Correlates events from two upstream stages using a [`TemporalJoinCoordinator`].
    #[must_use]
    pub fn join<F>(
        mut self,
        stage_a: &str,
        stage_b: &str,
        target_stage: &str,
        coordinator: Arc<TemporalJoinCoordinator>,
        transform: Option<F>,
    ) -> Self
    where
        F: Fn(&JoinedRuleEvent) -> RuleEvent + Send + Sync + 'static,
    {
        let t = transform
            .map(|f| Arc::new(f) as Arc<dyn Fn(&JoinedRuleEvent) -> RuleEvent + Send + Sync>);
        self.topology_builder
            .join(stage_a, stage_b, target_stage, coordinator, t);
        self
    }

    /// Registers an ingress [`StreamSource`] connected to a target topology stage.
    #[must_use]
    pub fn add_source(
        mut self,
        source: impl StreamSource + 'static,
        to_stage: impl Into<String>,
        schema: Option<EventSchema>,
        dead_letter_policy: DeadLetterPolicy,
    ) -> Self {
        self.source_bindings.push(PipelineSourceBinding {
            source: Box::new(source),
            target_stage: to_stage.into(),
            schema,
            dead_letter_policy,
        });
        self
    }

    /// Registers a destination [`StreamSink`] consuming from a designated stage.
    #[must_use]
    pub fn add_sink(
        mut self,
        sink: Arc<dyn StreamSink>,
        from_stage: impl Into<String>,
        filter: Option<SinkFilter>,
    ) -> Self {
        self.sink_bindings.push(PipelineSinkBinding {
            sink,
            source_stage: from_stage.into(),
            filter,
        });
        self
    }

    /// Registers a buffered destination sink with time- and count-based micro-batching.
    #[must_use]
    pub fn add_buffered_sink(
        self,
        sink: Arc<dyn StreamSink>,
        from_stage: impl Into<String>,
        policy: SinkBatchPolicy,
        filter: Option<SinkFilter>,
    ) -> Self {
        let buffered = Arc::new(BufferedStreamSink::new(None, sink, policy));
        self.add_sink(buffered, from_stage, filter)
    }

    /// Validates all stage, source, and sink connections and constructs the executable [`StreamPipeline`].
    ///
    /// # Errors
    ///
    /// Returns [`StreamError::EvaluationError`] if any source, sink, or DLQ binds to an unregistered stage.
    pub fn build(mut self) -> Result<StreamPipeline> {
        // 1. Verify sources target existing stages
        for binding in &self.source_bindings {
            if !self.stages.contains(&binding.target_stage) {
                return Err(StreamError::EvaluationError(format!(
                    "Source targets unregistered stage '{}'",
                    binding.target_stage
                )));
            }
            if let DeadLetterPolicy::RouteToDeadLetter { ref stage } = binding.dead_letter_policy {
                if !self.stages.contains(stage) {
                    return Err(StreamError::EvaluationError(format!(
                        "DLQ policy targets unregistered stage '{stage}'"
                    )));
                }
            }
        }

        // 2. Verify sinks consume from existing stages
        for binding in &self.sink_bindings {
            if !self.stages.contains(&binding.source_stage) {
                return Err(StreamError::EvaluationError(format!(
                    "Sink consumes from unregistered stage '{}'",
                    binding.source_stage
                )));
            }
        }

        // 3. Build underlying topology DAG
        let topology = self.topology_builder.build()?;

        Ok(StreamPipeline::new(
            topology,
            self.source_bindings,
            self.sink_bindings,
        ))
    }
}
