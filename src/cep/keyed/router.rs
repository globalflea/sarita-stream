// Copyright (c) 2026 the Sarita project authors

//! Deterministic partition routing and key selection across sharded stream workers.

use std::sync::Arc;

use crate::cep::RuleEvent;

/// Deterministic 64-bit Fowler–Noll–Vo (FNV-1a) hash function.
///
/// Not the randomly-seeded, process-specific host hashing,
/// but a 100% deterministic hash invariant across restarts, architectures, and WAL recovery.
#[must_use]
pub fn deterministic_shard_hash(key: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in key.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

/// Dynamic closure or function extracting a string partition key from an incoming event.
pub type KeySelector = Arc<dyn Fn(&RuleEvent) -> String + Send + Sync>;

/// Creates a [`KeySelector`] that extracts the partition key from a payload attribute name.
#[must_use]
pub fn key_by_payload<S: Into<String>>(field: S) -> KeySelector {
    let field_name = field.into();
    Arc::new(move |event: &RuleEvent| {
        event.payload.get(&field_name).map_or_else(
            || "default".to_string(),
            |v| match v {
                crate::model::FactValue::String(s) => s.clone(),
                other => other.to_string(),
            },
        )
    })
}

/// Creates a [`KeySelector`] that partitions events using their stream identifier.
#[must_use]
pub fn key_by_stream_id() -> KeySelector {
    Arc::new(|event: &RuleEvent| event.stream_id.clone())
}

/// Coordinates consistent hashing and partition shard routing across concurrent workers.
#[derive(Clone)]
pub struct PartitionRouter {
    shard_count: usize,
    key_selector: KeySelector,
}

impl PartitionRouter {
    /// Creates a new partition router with the specified number of worker shards.
    #[must_use]
    pub fn new(shard_count: usize, key_selector: KeySelector) -> Self {
        Self {
            shard_count: shard_count.max(1),
            key_selector,
        }
    }

    /// Number of concurrent worker partition shards.
    #[must_use]
    pub fn shard_count(&self) -> usize {
        self.shard_count
    }

    /// Extracts the partition key from the event using the configured key selector.
    #[must_use]
    pub fn extract_key(&self, event: &RuleEvent) -> String {
        (self.key_selector)(event)
    }

    /// Deterministically maps a string partition key to its designated worker shard index.
    #[must_use]
    #[allow(clippy::cast_possible_truncation)]
    pub fn shard_index(&self, key: &str) -> usize {
        (deterministic_shard_hash(key) as usize) % self.shard_count
    }
}
