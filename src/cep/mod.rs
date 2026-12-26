// Copyright (c) 2026 the Sarita project authors

//! Complex Event Processing (CEP) engine: streams, windows, and aggregators.

pub mod aggregator;
pub mod event;
pub mod grl_bindings;
pub mod join;
#[cfg(feature = "runtime")]
pub mod keyed;
pub mod pattern;
pub mod stream;
pub mod topology;
pub mod watermark;
pub mod window;

pub use aggregator::WindowAggregator;
pub use event::RuleEvent;
pub use join::{JoinedRuleEvent, TemporalInterval, TemporalJoinCoordinator, TemporalJoinType};
#[cfg(feature = "runtime")]
pub use keyed::{
    EvictionReport, KeyedIngestResult, KeyedPartitionWorker, KeyedStream, LateDataPolicy,
    PartitionRouter, WindowTemplate, WindowTemplateKind, deterministic_shard_hash, key_by_payload,
    key_by_stream_id,
};
pub use pattern::{
    CEPPatternParser, NegativeCondition, Pattern, PatternContiguity, PatternMatch, PatternMatcher,
    PatternQuantifier, PatternRun, PatternStage,
};
pub use stream::{EventStream, IngestResult, StreamTriggerPolicy};
pub use topology::{
    EdgeQueue, MemoryEdgeQueue, QueuePolicy, RoutePolicy, StreamTopology, StreamTopologyBuilder,
    StreamTopologyEdge, StreamTopologyJoinEdge,
};
pub use watermark::{BoundedOutOfOrdernessGenerator, Watermark, WatermarkGenerator};
pub use window::{
    CountSlidingWindow, EventWindow, SessionWindow, TimeSlidingWindow, TimeTumblingWindow,
    WindowSnapshot,
};
