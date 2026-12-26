// Copyright (c) 2026 the Sarita project authors

//! Stream-to-stream temporal interval joins, dual watermarking, and outer join eviction.

pub mod coordinator;
pub mod interval;
pub mod joined_event;
pub(crate) mod state;
pub mod types;

pub use coordinator::TemporalJoinCoordinator;
pub use interval::TemporalInterval;
pub use joined_event::JoinedRuleEvent;
pub use types::TemporalJoinType;
