// Copyright (c) 2026 the Sarita project authors

//! In-flight streaming ETL pipelines connecting sources, in-flight CEP DAGs, and sinks.
//!
//! Provides production-grade data pipeline primitives:
//! - **Extract (Ingress)**: Concurrent event sources yielding continuous streams of [`crate::cep::RuleEvent`].
//! - **Transform (In-Flight)**: Schema validation, Dead-Letter Queue (DLQ) quarantine routing, dynamic payload projection.
//! - **Load (Egress)**: Micro-batched sinks decorated with configurable time- and count-based flushing policies.

pub mod batch_policy;
pub mod binding;
pub mod buffered_sink;
pub mod builder;
pub mod file_io;
#[allow(clippy::module_inception)]
pub mod pipeline;
pub mod projection;
pub mod schema;
pub mod sink;
pub mod source;

pub use batch_policy::{BackpressureStrategy, SinkBatchPolicy};
pub use binding::{PipelineMetrics, PipelineSinkBinding, PipelineSourceBinding, SinkFilter};
pub use buffered_sink::BufferedStreamSink;
pub use builder::StreamPipelineBuilder;
pub use file_io::{JsonLineFileSink, JsonLineFileSource};
pub use pipeline::StreamPipeline;
pub use projection::EventProjectionExt;
pub use schema::{
    DeadLetterPolicy, EventSchema, EventValidationResult, ExpectedFactType, FactPredicate,
};
pub use sink::{BoxFuture, BroadcastEventSink, InMemoryEventSink, StreamSink};
pub use source::{ChannelSource, GeneratorSource, PollingSource, StreamSource};
