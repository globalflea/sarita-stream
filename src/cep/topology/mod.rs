// Copyright (c) 2026 the Sarita project authors

//! Directed acyclic graph (DAG) streaming topologies, stage routing, and multi-input watermark alignment.

pub mod builder;
pub mod edge;
pub mod queue;
#[allow(clippy::module_inception)]
pub mod topology;

pub use builder::{FanOutFilterFn, StreamTopologyBuilder};
pub use edge::{
    ContentRouterFn, JoinTransformFn, QueuePolicy, RouteFilterFn, RoutePolicy, RouteTransformFn,
    StageRuleContext, StreamTopologyEdge, StreamTopologyJoinEdge,
};
pub use queue::{EdgeQueue, MemoryEdgeQueue};
pub use topology::StreamTopology;
