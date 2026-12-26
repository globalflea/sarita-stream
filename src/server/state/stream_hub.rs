// Copyright (c) 2026 the Sarita project authors

//! Asynchronous real-time event broadcasting hub for Server-Sent Events (SSE).

use tokio::sync::broadcast::{self, Receiver, Sender};

/// Channel capacity for buffered broadcast events.
const BROADCAST_CAPACITY: usize = 2048;

/// Real-time event broadcasting coordinator distributing telemetry and stream egress.
pub struct StreamEventHub {
    sender: Sender<String>,
}

impl StreamEventHub {
    /// Creates a new broadcast hub with default capacity.
    #[must_use]
    pub fn new() -> Self {
        let (sender, _) = broadcast::channel(BROADCAST_CAPACITY);
        Self { sender }
    }

    /// Broadcasts an event payload to all active subscribers.
    pub fn publish(&self, event: &str) {
        // If there are no active subscribers, send will fail cleanly, which is normal
        let _ = self.sender.send(event.to_string());
    }

    /// Subscribes to the live event stream.
    #[must_use]
    pub fn subscribe(&self) -> Receiver<String> {
        self.sender.subscribe()
    }

    /// Returns the number of currently active live subscribers.
    #[must_use]
    pub fn subscriber_count(&self) -> usize {
        self.sender.receiver_count()
    }
}

impl Default for StreamEventHub {
    fn default() -> Self {
        Self::new()
    }
}
