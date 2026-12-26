// Copyright (c) 2026 the Sarita project authors

//! Structural bindings and telemetry metrics for in-flight streaming ETL pipelines.

use super::schema::{DeadLetterPolicy, EventSchema};
use super::sink::StreamSink;
use super::source::StreamSource;
use crate::cep::RuleEvent;
use std::sync::Arc;
use std::time::SystemTime;

/// Real-time throughput metrics captured during pipeline execution.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct PipelineMetrics {
    /// Total events received from ingress sources and successfully ingested.
    pub events_ingested: usize,
    /// Total events successfully written to egress sinks.
    pub events_loaded: usize,
    /// Total events failing schema validation that were routed to DLQ or dropped.
    pub dead_letter_events_count: usize,
    /// Total micro-batches flushed to buffered sinks.
    pub batches_flushed: usize,
    /// Timestamp at which the pipeline was started.
    pub started_at: Option<SystemTime>,
}

/// Binding connecting an ingress [`StreamSource`] to a designated topology stage.
pub struct PipelineSourceBinding {
    /// Ingress event producer.
    pub source: Box<dyn StreamSource>,
    /// Target stage within the underlying streaming topology.
    pub target_stage: String,
    /// Optional schema validating events at ingress.
    pub schema: Option<EventSchema>,
    /// Dead letter policy applied to invalid events.
    pub dead_letter_policy: DeadLetterPolicy,
}

/// Filter predicate for egress sink bindings.
pub type SinkFilter = Arc<dyn Fn(&RuleEvent) -> bool + Send + Sync>;

/// Binding connecting a designated topology stage to an egress [`StreamSink`].
#[derive(Clone)]
pub struct PipelineSinkBinding {
    /// Egress event sink.
    pub sink: Arc<dyn StreamSink>,
    /// Source stage producing events.
    pub source_stage: String,
    /// Optional filter predicate.
    pub filter: Option<SinkFilter>,
}
