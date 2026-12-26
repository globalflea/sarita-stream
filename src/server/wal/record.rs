// Copyright (c) 2026 the Sarita project authors

//! Record and snapshot representations for Session Write-Ahead Logging.

use std::collections::HashMap;

/// Enumeration of all transactional mutation records stored in the Session WAL.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SessionWALRecord {
    /// A new session was created and bound to a specific ruleset.
    SessionCreated {
        /// Unique session identifier.
        session_id: String,
        /// Name of the bound ruleset.
        ruleset_name: String,
        /// Unix timestamp in milliseconds when the session was created.
        timestamp_ms: i64,
    },
    /// One or more facts were inserted or updated in the session working memory.
    FactsUpserted {
        /// Monotonically increasing sequence number.
        seq: u64,
        /// Map of fact key names to serialized JSON fact values.
        facts: HashMap<String, serde_json::Value>,
        /// Unix timestamp in milliseconds of mutation.
        timestamp_ms: i64,
    },
    /// A fact key was removed from the session context.
    FactRemoved {
        /// Monotonically increasing sequence number.
        seq: u64,
        /// Key name that was removed.
        key: String,
        /// Unix timestamp in milliseconds.
        timestamp_ms: i64,
    },
    /// A fact key was marked as retracted.
    FactRetracted {
        /// Monotonically increasing sequence number.
        seq: u64,
        /// Key name that was retracted.
        key: String,
        /// Unix timestamp in milliseconds.
        timestamp_ms: i64,
    },
    /// An inference evaluation cycle was initiated.
    ExecutionStarted {
        /// Monotonically increasing sequence number.
        seq: u64,
        /// Unix timestamp in milliseconds.
        timestamp_ms: i64,
    },
    /// An inference evaluation completed successfully.
    ExecutionCompleted {
        /// Monotonically increasing sequence number.
        seq: u64,
        /// Resulting snapshot of facts in working memory after rule actions.
        resulting_facts: HashMap<String, serde_json::Value>,
        /// Number of rule firing cycles executed.
        total_cycles: u64,
        /// Duration of inference in seconds.
        duration_secs: f64,
        /// Unix timestamp in milliseconds.
        timestamp_ms: i64,
    },
    /// An in-flight evaluation run was cancelled.
    ExecutionCancelled {
        /// Monotonically increasing sequence number.
        seq: u64,
        /// Unix timestamp in milliseconds.
        timestamp_ms: i64,
    },
    /// The session was formally terminated and purged.
    SessionTerminated {
        /// Monotonically increasing sequence number.
        seq: u64,
        /// Unix timestamp in milliseconds.
        timestamp_ms: i64,
    },
}

impl SessionWALRecord {
    /// Returns the sequence number associated with this record, or 0 if it is the creation record.
    #[must_use]
    pub const fn sequence_number(&self) -> u64 {
        match self {
            Self::SessionCreated { .. } => 0,
            Self::FactsUpserted { seq, .. }
            | Self::FactRemoved { seq, .. }
            | Self::FactRetracted { seq, .. }
            | Self::ExecutionStarted { seq, .. }
            | Self::ExecutionCompleted { seq, .. }
            | Self::ExecutionCancelled { seq, .. }
            | Self::SessionTerminated { seq, .. } => *seq,
        }
    }

    /// Returns the timestamp in milliseconds of this record.
    #[must_use]
    pub const fn timestamp_ms(&self) -> i64 {
        match self {
            Self::SessionCreated { timestamp_ms, .. }
            | Self::FactsUpserted { timestamp_ms, .. }
            | Self::FactRemoved { timestamp_ms, .. }
            | Self::FactRetracted { timestamp_ms, .. }
            | Self::ExecutionStarted { timestamp_ms, .. }
            | Self::ExecutionCompleted { timestamp_ms, .. }
            | Self::ExecutionCancelled { timestamp_ms, .. }
            | Self::SessionTerminated { timestamp_ms, .. } => *timestamp_ms,
        }
    }
}

/// Point-in-time state snapshot used for WAL log compaction and fast restart recovery.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SessionSnapshot {
    /// Identifier of the snapshotted session.
    pub session_id: String,
    /// Name of the bound ruleset.
    pub ruleset_name: String,
    /// Latest mutation sequence number reflected in this snapshot.
    pub seq: u64,
    /// Execution status string ("idle", "running", "completed", "failed", "cancelled").
    pub status: String,
    /// Current map of facts in working memory.
    pub facts: HashMap<String, serde_json::Value>,
    /// List of fact keys currently retracted.
    pub retracted_keys: Vec<String>,
    /// Timestamp in milliseconds when the session was created.
    pub created_at_ms: i64,
    /// Timestamp in milliseconds of the last activity on the session.
    pub last_activity_at_ms: i64,
}
