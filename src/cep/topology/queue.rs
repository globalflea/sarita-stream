// Copyright (c) 2026 the Sarita project authors

//! Queue buffer implementations enforcing edge capacity and backpressure policies.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

use super::edge::QueuePolicy;
use crate::cep::RuleEvent;

/// Trait abstracting event queue ingestion and consumption across topology edges.
pub trait EdgeQueue: Send + Sync {
    /// Pushes an event into the edge queue according to the configured [`QueuePolicy`].
    fn push(&self, event: RuleEvent);
    /// Pops the next available event from the queue, returning `None` if empty.
    fn pop(&self) -> Option<RuleEvent>;
    /// Current number of events waiting in the queue.
    fn len(&self) -> usize;
    /// Returns true if the queue is currently empty.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Thread-safe in-memory edge queue enforcing bounded, unbounded, or lossy drop policies.
///
/// Actively enforces edge queue capacity limits.
pub struct MemoryEdgeQueue {
    policy: QueuePolicy,
    buffer: Arc<Mutex<VecDeque<RuleEvent>>>,
}

impl MemoryEdgeQueue {
    /// Creates a new edge queue with the given buffer policy.
    #[must_use]
    pub fn new(policy: QueuePolicy) -> Self {
        Self {
            policy,
            buffer: Arc::new(Mutex::new(VecDeque::new())),
        }
    }

    /// Returns the configured queue policy.
    #[must_use]
    pub const fn policy(&self) -> QueuePolicy {
        self.policy
    }
}

impl EdgeQueue for MemoryEdgeQueue {
    fn push(&self, event: RuleEvent) {
        let mut buf = self.buffer.lock().unwrap_or_else(PoisonError::into_inner);
        match self.policy {
            QueuePolicy::Unbounded => {
                buf.push_back(event);
            }
            QueuePolicy::Bounded(cap) | QueuePolicy::DropNewest(cap) => {
                if buf.len() < cap {
                    buf.push_back(event);
                }
            }
            QueuePolicy::DropOldest(cap) => {
                if buf.len() >= cap {
                    buf.pop_front();
                }
                buf.push_back(event);
            }
        }
    }

    fn pop(&self) -> Option<RuleEvent> {
        let mut buf = self.buffer.lock().unwrap_or_else(PoisonError::into_inner);
        buf.pop_front()
    }

    fn len(&self) -> usize {
        let buf = self.buffer.lock().unwrap_or_else(PoisonError::into_inner);
        buf.len()
    }
}
