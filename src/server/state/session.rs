// Copyright (c) 2026 the Sarita project authors

//! Stateful rule session representation with atomic sequence numbering and thread-safe context.

#![allow(
    clippy::missing_panics_doc,
    clippy::cast_possible_truncation,
    clippy::map_unwrap_or
)]

use std::collections::HashMap;
use std::sync::{PoisonError, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::model::{DataContext, FactValue};

/// Execution lifecycle state of an active rule session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionStatus {
    /// Session is created or awaiting new mutations/executions.
    Idle,
    /// An inference cycle is currently evaluating in this session.
    Running,
    /// The last evaluation cycle completed successfully.
    Completed,
    /// The last evaluation encountered an error.
    Failed,
    /// In-flight execution was explicitly cancelled.
    Cancelled,
}

impl std::fmt::Display for SessionStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Idle => write!(f, "idle"),
            Self::Running => write!(f, "running"),
            Self::Completed => write!(f, "completed"),
            Self::Failed => write!(f, "failed"),
            Self::Cancelled => write!(f, "cancelled"),
        }
    }
}

struct SessionInner {
    context: DataContext,
    status: SessionStatus,
    seq: u64,
    last_activity_at_ms: i64,
}

/// Thread-safe, stateful rule evaluation session.
pub struct RuleSession {
    id: String,
    ruleset_name: String,
    created_at_ms: i64,
    inner: RwLock<SessionInner>,
}

impl RuleSession {
    /// Creates a new rule session instance.
    #[must_use]
    pub fn new(
        id: String,
        ruleset_name: String,
        initial_facts: Option<HashMap<String, FactValue>>,
    ) -> Self {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);

        let mut context = DataContext::new();
        if let Some(facts) = initial_facts {
            for (k, v) in facts {
                context.insert(&k, v);
            }
        }

        Self {
            id,
            ruleset_name,
            created_at_ms: now,
            inner: RwLock::new(SessionInner {
                context,
                status: SessionStatus::Idle,
                seq: 0,
                last_activity_at_ms: now,
            }),
        }
    }

    /// Reconstructs a session from a recovered state snapshot.
    #[must_use]
    #[allow(clippy::too_many_arguments)]
    pub fn from_snapshot(
        id: String,
        ruleset_name: String,
        seq: u64,
        status: SessionStatus,
        facts: HashMap<String, FactValue>,
        retracted_keys: &[String],
        created_at_ms: i64,
        last_activity_at_ms: i64,
    ) -> Self {
        let mut context = DataContext::new();
        for (k, v) in facts {
            context.insert(&k, v);
        }
        for key in retracted_keys {
            context.retract(key);
        }

        Self {
            id,
            ruleset_name,
            created_at_ms,
            inner: RwLock::new(SessionInner {
                context,
                status,
                seq,
                last_activity_at_ms,
            }),
        }
    }

    /// Unique session identifier.
    #[must_use]
    pub fn id(&self) -> &str {
        &self.id
    }

    /// Name of the bound ruleset.
    #[must_use]
    pub fn ruleset_name(&self) -> &str {
        &self.ruleset_name
    }

    /// Creation timestamp in milliseconds.
    #[must_use]
    pub fn created_at_ms(&self) -> i64 {
        self.created_at_ms
    }

    /// Current execution status of the session.
    #[must_use]
    pub fn status(&self) -> SessionStatus {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .status
    }

    /// Updates the session execution status.
    pub fn set_status(&self, status: SessionStatus) {
        let mut inner = self.inner.write().unwrap_or_else(PoisonError::into_inner);
        inner.status = status;
        inner.last_activity_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
    }

    /// Increments and returns the next mutation sequence number.
    pub fn next_seq(&self) -> u64 {
        let mut inner = self.inner.write().unwrap_or_else(PoisonError::into_inner);
        inner.seq += 1;
        inner.last_activity_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
        inner.seq
    }

    /// Returns the current sequence number.
    #[must_use]
    pub fn seq(&self) -> u64 {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .seq
    }

    /// Sets the sequence number explicitly (e.g. during recovery replay).
    pub fn set_seq(&self, seq: u64) {
        self.inner
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .seq = seq;
    }

    /// Inserts or updates facts in the session working memory.
    pub fn insert_facts(&self, facts: HashMap<String, FactValue>) {
        let mut inner = self.inner.write().unwrap_or_else(PoisonError::into_inner);
        for (k, v) in facts {
            inner.context.insert(&k, v);
        }
        inner.last_activity_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
    }

    /// Retracts a specific fact key from working memory.
    pub fn retract_fact(&self, key: &str) {
        let mut inner = self.inner.write().unwrap_or_else(PoisonError::into_inner);
        inner.context.retract(key);
        inner.last_activity_at_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as i64)
            .unwrap_or(0);
    }

    /// Clones and returns all current working memory facts.
    #[must_use]
    pub fn snapshot_facts(&self) -> HashMap<String, FactValue> {
        let inner = self.inner.read().unwrap_or_else(PoisonError::into_inner);
        inner.context.all_facts()
    }

    /// Clones and returns all currently retracted keys.
    #[must_use]
    pub fn all_retracted_keys(&self) -> Vec<String> {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .context
            .all_retracted_keys()
    }

    /// Executes an operation with mutable access to the session's `DataContext`.
    pub fn with_context_mut<F, R>(&self, f: F) -> R
    where
        F: FnOnce(&mut DataContext) -> R,
    {
        let mut inner = self.inner.write().unwrap_or_else(PoisonError::into_inner);
        f(&mut inner.context)
    }

    /// Returns the last activity timestamp in milliseconds.
    #[must_use]
    pub fn last_activity_at_ms(&self) -> i64 {
        self.inner
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .last_activity_at_ms
    }
}
