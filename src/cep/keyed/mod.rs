// Copyright (c) 2026 the Sarita project authors

//! Keyed streams, multi-core worker sharding, dynamic window templates, and partition routing.

pub mod policy;
pub mod query;
pub mod router;
pub mod stream;
pub mod template;
pub mod worker;

pub use policy::LateDataPolicy;
pub use router::{
    KeySelector, PartitionRouter, deterministic_shard_hash, key_by_payload, key_by_stream_id,
};
pub use stream::KeyedStream;

pub use template::{WindowTemplate, WindowTemplateKind};
pub use worker::{EvictionReport, KeyedIngestResult, KeyedPartitionWorker};
