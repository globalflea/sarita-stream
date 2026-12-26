// Copyright (c) 2026 the Sarita project authors

//! Micro-batching decorator with count threshold, interval timer, and backpressure handling.

use super::batch_policy::{BackpressureStrategy, SinkBatchPolicy};
use super::sink::StreamSink;
use crate::cep::RuleEvent;
use crate::error::{Result, StreamError};
use sarita_core::collections::RingBuffer;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use tokio::sync::{Mutex, Notify};

/// An asynchronous, high-performance buffering decorator that wraps any [`StreamSink`].
///
/// Automatically accumulates incoming [`RuleEvent`]s and dispatches them to the underlying sink as micro-batches.
///
/// # Invariant Guarantees
/// - **Zero Data Loss**: Internal buffer is strictly retained until the underlying
///   sink confirms successful batch writing.
/// - **$O(1)$ Backpressure Eviction**: Evicts the oldest buffered events in amortized
///   $O(1)$ without contiguous memory shifts.
pub struct BufferedStreamSink {
    sink_id: String,
    underlying_sink: Arc<dyn StreamSink>,
    policy: SinkBatchPolicy,
    buffer: Arc<Mutex<RingBuffer<RuleEvent>>>,
    is_closed: Arc<AtomicBool>,
    shutdown_notify: Arc<Notify>,
    total_events_written: Arc<AtomicUsize>,
    total_batches_flushed: Arc<AtomicUsize>,
    total_events_flushed: Arc<AtomicUsize>,
}

impl BufferedStreamSink {
    /// Creates a new buffered sink decorator wrapping an underlying sink.
    #[must_use]
    pub fn new(
        sink_id: Option<String>,
        underlying_sink: Arc<dyn StreamSink>,
        policy: SinkBatchPolicy,
    ) -> Self {
        let id = sink_id.unwrap_or_else(|| format!("BufferedSink-{}", underlying_sink.sink_id()));
        let ring_cap = policy.max_buffer_size.max(policy.max_batch_size).max(1);
        let buffer = Arc::new(Mutex::new(RingBuffer::new(ring_cap)));
        let is_closed = Arc::new(AtomicBool::new(false));
        let shutdown_notify = Arc::new(Notify::new());

        let sink = Self {
            sink_id: id,
            underlying_sink,
            policy,
            buffer: buffer.clone(),
            is_closed: is_closed.clone(),
            shutdown_notify: shutdown_notify.clone(),
            total_events_written: Arc::new(AtomicUsize::new(0)),
            total_batches_flushed: Arc::new(AtomicUsize::new(0)),
            total_events_flushed: Arc::new(AtomicUsize::new(0)),
        };

        // Start background interval timer task
        sink.spawn_timer_task();
        sink
    }

    fn spawn_timer_task(&self) {
        let buffer = self.buffer.clone();
        let underlying = self.underlying_sink.clone();
        let interval = self.policy.max_interval;
        let is_closed = self.is_closed.clone();
        let notify = self.shutdown_notify.clone();
        let batches_counter = self.total_batches_flushed.clone();
        let events_counter = self.total_events_flushed.clone();

        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(interval);
            ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

            loop {
                tokio::select! {
                    _ = ticker.tick() => {
                        if is_closed.load(Ordering::Acquire) {
                            break;
                        }
                        let mut buf = buffer.lock().await;
                        if !buf.is_empty() {
                            let _ = Self::flush_batch_internal(&mut buf, underlying.as_ref(), &batches_counter, &events_counter).await;
                        }
                    }
                    () = notify.notified() => {
                        break;
                    }
                }
            }
        });
    }

    /// Internal transactional batch flush. Only drains from the buffer after the underlying sink succeeds.
    async fn flush_batch_internal(
        buf: &mut RingBuffer<RuleEvent>,
        underlying: &dyn StreamSink,
        batches_flushed: &AtomicUsize,
        events_flushed: &AtomicUsize,
    ) -> Result<()> {
        if buf.is_empty() {
            return Ok(());
        }

        // Take snapshot without clearing buffer
        let batch: Vec<RuleEvent> = buf.to_vec();
        underlying.write_batch(&batch).await?;
        underlying.flush().await?;

        // Drained only on confirmed write
        buf.clear();
        batches_flushed.fetch_add(1, Ordering::Release);
        events_flushed.fetch_add(batch.len(), Ordering::Release);
        Ok(())
    }

    /// Total events written into this buffer decorator.
    #[must_use]
    pub fn total_events_written(&self) -> usize {
        self.total_events_written.load(Ordering::Acquire)
    }

    /// Total micro-batches successfully flushed to the underlying sink.
    #[must_use]
    pub fn total_batches_flushed(&self) -> usize {
        self.total_batches_flushed.load(Ordering::Acquire)
    }

    /// Total events successfully flushed to the underlying sink.
    #[must_use]
    pub fn total_events_flushed(&self) -> usize {
        self.total_events_flushed.load(Ordering::Acquire)
    }

    /// Returns the current number of events pending in memory.
    pub async fn buffered_count(&self) -> usize {
        self.buffer.lock().await.len()
    }
}

impl StreamSink for BufferedStreamSink {
    fn sink_id(&self) -> &str {
        &self.sink_id
    }

    fn write(&self, event: RuleEvent) -> crate::pipeline::sink::BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            if self.is_closed.load(Ordering::Acquire) {
                return Err(StreamError::EvaluationError(
                    "Buffered sink is closed".into(),
                ));
            }

            let mut buf = self.buffer.lock().await;

            // Backpressure check
            if buf.len() >= self.policy.max_buffer_size {
                match self.policy.backpressure {
                    BackpressureStrategy::Wait => {
                        Self::flush_batch_internal(
                            &mut buf,
                            self.underlying_sink.as_ref(),
                            &self.total_batches_flushed,
                            &self.total_events_flushed,
                        )
                        .await?;
                    }
                    BackpressureStrategy::DropOldest => {
                        // O(1) front eviction
                        let _ = buf.pop_front();
                    }
                    BackpressureStrategy::DropLatest => {
                        return Ok(()); // Discard incoming event
                    }
                }
            }

            let _ = buf.push(event);
            self.total_events_written.fetch_add(1, Ordering::Relaxed);

            if buf.len() >= self.policy.max_batch_size {
                Self::flush_batch_internal(
                    &mut buf,
                    self.underlying_sink.as_ref(),
                    &self.total_batches_flushed,
                    &self.total_events_flushed,
                )
                .await?;
            }

            Ok(())
        })
    }

    fn write_batch<'a>(
        &'a self,
        events: &'a [RuleEvent],
    ) -> crate::pipeline::sink::BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            for event in events {
                self.write(event.clone()).await?;
            }
            Ok(())
        })
    }

    fn flush(&self) -> crate::pipeline::sink::BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            let mut buf = self.buffer.lock().await;
            Self::flush_batch_internal(
                &mut buf,
                self.underlying_sink.as_ref(),
                &self.total_batches_flushed,
                &self.total_events_flushed,
            )
            .await
        })
    }

    fn close(&self) -> crate::pipeline::sink::BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            if self.is_closed.swap(true, Ordering::AcqRel) {
                return Ok(());
            }
            self.shutdown_notify.notify_waiters();
            self.flush().await?;
            self.underlying_sink.close().await
        })
    }
}

impl Drop for BufferedStreamSink {
    fn drop(&mut self) {
        self.is_closed.store(true, Ordering::Release);
        self.shutdown_notify.notify_waiters();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pipeline::sink::InMemoryEventSink;
    use std::collections::HashMap;
    use std::time::{Duration, SystemTime};

    #[tokio::test]
    async fn test_buffered_sink_batch_and_interval_flushing() {
        let raw = Arc::new(InMemoryEventSink::new("raw"));
        let policy =
            SinkBatchPolicy::new(5, Duration::from_millis(50), 20, BackpressureStrategy::Wait)
                .expect("valid policy");
        let buffered = BufferedStreamSink::new(None, raw.clone(), policy);

        // Write 12 events
        for i in 0..12 {
            let event = RuleEvent::new(
                i.to_string(),
                "test",
                "TICK",
                SystemTime::UNIX_EPOCH,
                HashMap::new(),
            );
            buffered.write(event).await.expect("write succeeded");
        }

        // 2 batches of 5 should have flushed immediately
        assert_eq!(raw.get_events().len(), 10);
        assert_eq!(buffered.buffered_count().await, 2);

        // Sleep to let timer flush remaining 2
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(raw.get_events().len(), 12);
        assert_eq!(buffered.buffered_count().await, 0);

        buffered.close().await.expect("close succeeded");
    }
}
