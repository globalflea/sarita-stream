// Copyright (c) 2026 the Sarita project authors

//! Fact change event representations for working memory telemetry and observers.

use crate::model::fact_value::FactValue;

/// Change event emitted when a fact is inserted, updated, or removed in working memory.
#[derive(Debug, Clone, PartialEq)]
pub enum FactChangeEvent {
    /// A new domain fact was inserted into the context.
    Added {
        /// Identifier key under which the fact was stored.
        key: String,
        /// Initial value assigned to the fact.
        value: FactValue,
    },
    /// An existing fact in working memory was updated.
    Modified {
        /// Identifier key of the modified fact.
        key: String,
        /// Prior value before mutation.
        old_value: FactValue,
        /// New value after mutation.
        new_value: FactValue,
    },
    /// A fact was retracted or removed from active working memory.
    Removed {
        /// Identifier key of the removed fact.
        key: String,
        /// Last known value of the removed fact.
        value: FactValue,
    },
}

impl FactChangeEvent {
    /// Returns the key of the fact affected by this event.
    #[must_use]
    pub fn key(&self) -> &str {
        match self {
            Self::Added { key, .. } | Self::Modified { key, .. } | Self::Removed { key, .. } => {
                key.as_str()
            }
        }
    }
}
