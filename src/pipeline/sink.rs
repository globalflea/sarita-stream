// Copyright (c) 2026 the Sarita project authors

//! Destination sinks for streaming event egress in in-flight streaming ETL pipelines.

use crate::cep::RuleEvent;
use crate::error::{Result, StreamError};
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Boxed dynamic future for asynchronous sink operations.
pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Destination sink interface for streaming event egress.
pub trait StreamSink: Send + Sync {
    /// Unique identifier for this sink instance.
    fn sink_id(&self) -> &str;

    /// Writes a single event to the sink.
    fn write(&self, event: RuleEvent) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move { self.write_batch(&[event]).await })
    }

    /// Writes a batch of events to the sink in a single operation.
    fn write_batch<'a>(&'a self, events: &'a [RuleEvent]) -> BoxFuture<'a, Result<()>>;

    /// Explicitly flushes any pending buffered writes to durable storage or the wire.
    fn flush(&self) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move { Ok(()) })
    }

    /// Closes the sink, ensuring all resources and handles are released.
    fn close(&self) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move { self.flush().await })
    }
}

/// An in-memory sink that accumulates written events and batches for inspection, testing, and assertions.
#[derive(Debug, Clone)]
pub struct InMemoryEventSink {
    sink_id: String,
    events: Arc<Mutex<Vec<RuleEvent>>>,
    batches: Arc<Mutex<Vec<Vec<RuleEvent>>>>,
    flush_count: Arc<AtomicUsize>,
    is_closed: Arc<AtomicBool>,
}

impl InMemoryEventSink {
    /// Creates a new in-memory sink with a unique ID.
    #[must_use]
    pub fn new(sink_id: impl Into<String>) -> Self {
        Self {
            sink_id: sink_id.into(),
            events: Arc::new(Mutex::new(Vec::new())),
            batches: Arc::new(Mutex::new(Vec::new())),
            flush_count: Arc::new(AtomicUsize::new(0)),
            is_closed: Arc::new(AtomicBool::new(false)),
        }
    }

    /// Returns a snapshot of all accumulated individual and batched events.
    #[must_use]
    pub fn get_events(&self) -> Vec<RuleEvent> {
        self.events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Returns all batches recorded via [`StreamSink::write_batch`].
    #[must_use]
    pub fn get_batches(&self) -> Vec<Vec<RuleEvent>> {
        self.batches
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Total number of flush calls received.
    #[must_use]
    pub fn flush_count(&self) -> usize {
        self.flush_count.load(Ordering::Acquire)
    }

    /// Returns `true` if the sink has been closed.
    #[must_use]
    pub fn is_closed(&self) -> bool {
        self.is_closed.load(Ordering::Acquire)
    }

    /// Clears all accumulated events and batches.
    pub fn clear(&self) {
        self.events
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
        self.batches
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clear();
        self.flush_count.store(0, Ordering::Release);
    }
}

impl StreamSink for InMemoryEventSink {
    fn sink_id(&self) -> &str {
        &self.sink_id
    }

    fn write(&self, event: RuleEvent) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            if self.is_closed() {
                return Err(StreamError::EvaluationError(
                    "Sink is closed for writes".into(),
                ));
            }
            self.events
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .push(event);
            Ok(())
        })
    }

    fn write_batch<'a>(&'a self, events: &'a [RuleEvent]) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            if self.is_closed() {
                return Err(StreamError::EvaluationError(
                    "Sink is closed for writes".into(),
                ));
            }
            if events.is_empty() {
                return Ok(());
            }
            let mut all = self
                .events
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            all.extend(events.iter().cloned());
            let mut b = self
                .batches
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            b.push(events.to_vec());
            Ok(())
        })
    }

    fn flush(&self) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            self.flush_count.fetch_add(1, Ordering::Release);
            Ok(())
        })
    }

    fn close(&self) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            self.flush().await?;
            self.is_closed.store(true, Ordering::Release);
            Ok(())
        })
    }
}

/// A streaming sink that broadcasts events to subscribers via a Tokio broadcast channel.
pub struct BroadcastEventSink {
    sink_id: String,
    sender: tokio::sync::broadcast::Sender<RuleEvent>,
}

impl BroadcastEventSink {
    /// Creates a new broadcast sink wrapping the provided Tokio broadcast sender.
    #[must_use]
    pub fn new(
        sink_id: impl Into<String>,
        sender: tokio::sync::broadcast::Sender<RuleEvent>,
    ) -> Self {
        Self {
            sink_id: sink_id.into(),
            sender,
        }
    }
}

impl StreamSink for BroadcastEventSink {
    fn sink_id(&self) -> &str {
        &self.sink_id
    }

    fn write_batch<'a>(&'a self, events: &'a [RuleEvent]) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            for event in events {
                let _ = self.sender.send(event.clone());
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::time::SystemTime;

    #[tokio::test]
    async fn test_in_memory_sink() {
        let sink = InMemoryEventSink::new("test_mem");
        assert_eq!(sink.sink_id(), "test_mem");

        let event = RuleEvent::new("1", "s", "T", SystemTime::UNIX_EPOCH, HashMap::new());
        sink.write(event.clone()).await.expect("write succeeded");
        assert_eq!(sink.get_events().len(), 1);

        sink.write_batch(&[event.clone(), event.clone()])
            .await
            .expect("batch succeeded");
        assert_eq!(sink.get_events().len(), 3);
        assert_eq!(sink.get_batches().len(), 1);

        sink.flush().await.expect("flush succeeded");
        assert_eq!(sink.flush_count(), 1);

        sink.close().await.expect("close succeeded");
        assert!(sink.is_closed());
        assert!(sink.write(event).await.is_err());
    }
}
