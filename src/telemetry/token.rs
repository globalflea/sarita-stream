// Copyright (c) 2026 the Sarita project authors

//! RAII subscription token for managing rule event listener lifetimes.

use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT_TOKEN_ID: AtomicUsize = AtomicUsize::new(1);

/// Unique identifier token for an actively registered [`RuleEventListener`](crate::telemetry::RuleEventListener).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct SubscriptionToken {
    id: usize,
}

impl SubscriptionToken {
    /// Generates a new globally unique subscription token.
    #[must_use]
    pub fn next() -> Self {
        Self {
            id: NEXT_TOKEN_ID.fetch_add(1, Ordering::Relaxed),
        }
    }

    /// Returns the raw integer identifier.
    #[must_use]
    pub const fn id(&self) -> usize {
        self.id
    }
}
