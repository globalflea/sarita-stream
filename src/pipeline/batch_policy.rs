// Copyright (c) 2026 the Sarita project authors

//! Configuration policies governing time- and count-based micro-batching and backpressure.

use crate::error::{Result, StreamError};
use std::time::Duration;

/// Defines how a buffered sink handles capacity exhaustion when downstream consumers lag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BackpressureStrategy {
    /// Suspends incoming writes until buffer capacity becomes available through flushing.
    #[default]
    Wait,
    /// Evicts the oldest buffered events in $O(1)$ to accommodate new incoming events.
    DropOldest,
    /// Discards incoming events when the internal buffer is full.
    DropLatest,
}

/// Configuration policy governing time- and count-based micro-batching for buffered sinks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SinkBatchPolicy {
    /// The maximum number of events to accumulate before automatically triggering a batch flush.
    pub max_batch_size: usize,
    /// The maximum duration an event may remain buffered before triggering a scheduled flush.
    pub max_interval: Duration,
    /// The maximum total capacity of the internal buffer before backpressure applies.
    pub max_buffer_size: usize,
    /// The backpressure strategy applied when `max_buffer_size` is reached.
    pub backpressure: BackpressureStrategy,
}

impl Default for SinkBatchPolicy {
    fn default() -> Self {
        Self::low_latency()
    }
}

impl SinkBatchPolicy {
    /// Creates a new micro-batching policy with explicit validation.
    ///
    /// # Errors
    ///
    /// Returns [`StreamError::EvaluationError`] if:
    /// - `max_batch_size == 0`
    /// - `max_interval == Duration::ZERO`
    /// - `max_buffer_size == 0`
    pub fn new(
        max_batch_size: usize,
        max_interval: Duration,
        max_buffer_size: usize,
        backpressure: BackpressureStrategy,
    ) -> Result<Self> {
        if max_batch_size == 0 {
            return Err(StreamError::EvaluationError(
                "max_batch_size must be greater than 0".into(),
            ));
        }
        if max_interval.is_zero() {
            return Err(StreamError::EvaluationError(
                "max_interval must be greater than Duration::ZERO".into(),
            ));
        }
        if max_buffer_size == 0 {
            return Err(StreamError::EvaluationError(
                "max_buffer_size must be greater than 0".into(),
            ));
        }

        Ok(Self {
            max_batch_size,
            max_interval,
            max_buffer_size,
            backpressure,
        })
    }

    /// Preset for low-latency interactive pipelines (flushes every 50ms or 50 events).
    #[must_use]
    pub const fn low_latency() -> Self {
        Self {
            max_batch_size: 50,
            max_interval: Duration::from_millis(50),
            max_buffer_size: 1_000,
            backpressure: BackpressureStrategy::Wait,
        }
    }

    /// Preset for high-throughput batch loading (flushes every 1s or 2,000 events).
    #[must_use]
    pub const fn high_throughput() -> Self {
        Self {
            max_batch_size: 2_000,
            max_interval: Duration::from_secs(1),
            max_buffer_size: 20_000,
            backpressure: BackpressureStrategy::Wait,
        }
    }

    /// Preset for durable medium-batch persistence (flushes every 250ms or 500 events).
    #[must_use]
    pub const fn durable() -> Self {
        Self {
            max_batch_size: 500,
            max_interval: Duration::from_millis(250),
            max_buffer_size: 5_000,
            backpressure: BackpressureStrategy::Wait,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_batch_policy_validation() {
        assert!(
            SinkBatchPolicy::new(
                0,
                Duration::from_millis(100),
                100,
                BackpressureStrategy::Wait
            )
            .is_err()
        );
        assert!(SinkBatchPolicy::new(10, Duration::ZERO, 100, BackpressureStrategy::Wait).is_err());
        assert!(
            SinkBatchPolicy::new(
                100,
                Duration::from_millis(100),
                0,
                BackpressureStrategy::Wait
            )
            .is_err()
        );

        let valid = SinkBatchPolicy::new(
            10,
            Duration::from_millis(100),
            50,
            BackpressureStrategy::DropOldest,
        );
        assert!(valid.is_ok());
        let policy = valid.expect("valid policy");
        assert_eq!(policy.max_batch_size, 10);
        assert_eq!(policy.max_interval, Duration::from_millis(100));
        assert_eq!(policy.max_buffer_size, 50);
        assert_eq!(policy.backpressure, BackpressureStrategy::DropOldest);
    }

    #[test]
    fn test_presets() {
        let low = SinkBatchPolicy::low_latency();
        assert_eq!(low.max_batch_size, 50);

        let high = SinkBatchPolicy::high_throughput();
        assert_eq!(high.max_batch_size, 2_000);

        let dur = SinkBatchPolicy::durable();
        assert_eq!(dur.max_batch_size, 500);
    }
}
