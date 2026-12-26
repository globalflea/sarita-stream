// Copyright (c) 2026 the Sarita project authors

//! Tumbling time window partitioning streams into discrete non-overlapping intervals.

use super::{EventWindow, WindowSnapshot};
use crate::cep::aggregator::WindowAggregator;
use crate::cep::event::RuleEvent;
use crate::cep::watermark::Watermark;
use std::collections::HashMap;
use std::time::{Duration, SystemTime};

/// Callback signature invoked whenever an epoch closes and tumbles.
pub type EpochCloseHook = Box<dyn Fn(&WindowSnapshot, &[RuleEvent]) + Send + Sync>;

/// Non-overlapping epoch-based tumbling time window.
pub struct TimeTumblingWindow {
    window_id: String,
    stream_id: String,
    duration: Duration,
    allowed_lateness: Duration,
    buffer: Vec<RuleEvent>,
    aggregator: WindowAggregator,
    current_epoch_start: Option<SystemTime>,
    on_epoch_closed: Option<EpochCloseHook>,
}

impl TimeTumblingWindow {
    /// Creates a new tumbling time window.
    ///
    /// # Panics
    /// Panics if `duration` is 0.
    #[must_use]
    pub fn new(
        window_id: impl Into<String>,
        stream_id: impl Into<String>,
        duration: Duration,
        allowed_lateness: Duration,
    ) -> Self {
        assert!(
            duration > Duration::ZERO,
            "TimeTumblingWindow duration must be strictly positive"
        );
        Self {
            window_id: window_id.into(),
            stream_id: stream_id.into(),
            duration,
            allowed_lateness,
            buffer: Vec::new(),
            aggregator: WindowAggregator::new(),
            current_epoch_start: None,
            on_epoch_closed: None,
        }
    }

    /// Sets the callback invoked whenever an epoch boundary closes.
    pub fn set_on_epoch_closed<F>(&mut self, hook: F)
    where
        F: Fn(&WindowSnapshot, &[RuleEvent]) + Send + Sync + 'static,
    {
        self.on_epoch_closed = Some(Box::new(hook));
    }

    fn align_epoch(&self, timestamp: SystemTime) -> SystemTime {
        let dur = timestamp
            .duration_since(SystemTime::UNIX_EPOCH)
            .unwrap_or(Duration::ZERO);
        let epoch_nanos = self.duration.as_nanos();
        if epoch_nanos == 0 {
            return timestamp;
        }
        let aligned_nanos = (dur.as_nanos() / epoch_nanos) * epoch_nanos;
        let nanos = u64::try_from(aligned_nanos).unwrap_or(u64::MAX);
        SystemTime::UNIX_EPOCH + Duration::from_nanos(nanos)
    }

    fn close_current_epoch(&mut self) -> (WindowSnapshot, Vec<RuleEvent>) {
        let snapshot = self.snapshot();
        let closed_events = std::mem::take(&mut self.buffer);
        self.aggregator.reset();
        if let Some(hook) = &self.on_epoch_closed {
            hook(&snapshot, &closed_events);
        }
        (snapshot, closed_events)
    }
}

impl EventWindow for TimeTumblingWindow {
    fn window_id(&self) -> &str {
        &self.window_id
    }

    fn stream_id(&self) -> &str {
        &self.stream_id
    }

    fn count(&self) -> usize {
        self.buffer.len()
    }

    fn ingest(&mut self, event: RuleEvent) -> Vec<RuleEvent> {
        if !self.stream_id.is_empty() && event.stream_id != self.stream_id {
            return Vec::new();
        }

        let Some(epoch_start) = self.current_epoch_start else {
            self.current_epoch_start = Some(self.align_epoch(event.timestamp));
            self.aggregator.add(&event);
            self.buffer.push(event);
            return Vec::new();
        };

        // Reject late events that fall prior to the active epoch start
        let cutoff = epoch_start
            .checked_sub(self.allowed_lateness)
            .unwrap_or(SystemTime::UNIX_EPOCH);
        if event.timestamp < cutoff {
            // Event is from a past already-closed epoch; discard to prevent epoch corruption
            return Vec::new();
        }

        let epoch_end = epoch_start + self.duration;
        let mut evicted = Vec::new();

        // Check if event belongs to a future epoch
        if event.timestamp >= epoch_end {
            let (_, closed_events) = self.close_current_epoch();
            evicted = closed_events;
            self.current_epoch_start = Some(self.align_epoch(event.timestamp));
        }

        self.aggregator.add(&event);
        self.buffer.push(event);
        evicted
    }

    fn evict_expired(&mut self, current_time: SystemTime) -> Vec<RuleEvent> {
        if let Some(epoch_start) = self.current_epoch_start {
            let epoch_end = epoch_start + self.duration;
            if current_time >= epoch_end && !self.buffer.is_empty() {
                let (_, closed) = self.close_current_epoch();
                self.current_epoch_start = Some(self.align_epoch(current_time));
                return closed;
            }
        }
        Vec::new()
    }

    fn advance_watermark(&mut self, watermark: Watermark) -> Vec<RuleEvent> {
        self.evict_expired(watermark.timestamp)
    }

    fn sum(&self, field: &str) -> f64 {
        self.aggregator.sum(field)
    }

    fn avg(&self, field: &str) -> f64 {
        self.aggregator.avg(field)
    }

    fn min(&self, field: &str) -> Option<f64> {
        self.aggregator.min(field)
    }

    fn max(&self, field: &str) -> Option<f64> {
        self.aggregator.max(field)
    }

    fn snapshot(&self) -> WindowSnapshot {
        let mut sums = HashMap::new();
        let mut averages = HashMap::new();
        let mut minimums = HashMap::new();
        let mut maximums = HashMap::new();

        for field in self.aggregator.tracked_fields() {
            sums.insert(field.clone(), self.sum(&field));
            averages.insert(field.clone(), self.avg(&field));
            if let Some(m) = self.min(&field) {
                minimums.insert(field.clone(), m);
            }
            if let Some(m) = self.max(&field) {
                maximums.insert(field.clone(), m);
            }
        }

        WindowSnapshot {
            window_id: self.window_id.clone(),
            stream_id: self.stream_id.clone(),
            count: self.buffer.len(),
            timestamp: self
                .buffer
                .last()
                .map(|e| e.timestamp)
                .or(self.current_epoch_start)
                .unwrap_or(SystemTime::UNIX_EPOCH),
            sums,
            averages,
            minimums,
            maximums,
        }
    }

    fn events(&self) -> Vec<RuleEvent> {
        self.buffer.clone()
    }

    fn clear(&mut self) {
        self.buffer.clear();
        self.aggregator.reset();
        self.current_epoch_start = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::fact_value::FactValue;

    #[test]
    fn tumbling_window_epoch_tumble_and_ref_bug_018() {
        let mut window = TimeTumblingWindow::new(
            "TumbleW",
            "Stream1",
            Duration::from_secs(10),
            Duration::ZERO,
        );
        let base = SystemTime::UNIX_EPOCH + Duration::from_secs(100);

        let mut p1 = HashMap::new();
        p1.insert("v".into(), FactValue::Real(5.0));
        let e1 = RuleEvent::new("E1", "Stream1", "t", base + Duration::from_secs(2), p1);

        assert!(window.ingest(e1).is_empty());
        assert_eq!(window.count(), 1);
        assert!((window.sum("v") - 5.0).abs() < f64::EPSILON);

        // late event from past epoch (base - 5s < epoch_start 100s)
        // must be rejected, not corrupting current active epoch
        let mut p_old = HashMap::new();
        p_old.insert("v".into(), FactValue::Real(1000.0));
        let e_old = RuleEvent::new("Old", "Stream1", "t", base - Duration::from_secs(5), p_old);
        assert!(window.ingest(e_old).is_empty());
        assert_eq!(window.count(), 1);
        assert!((window.sum("v") - 5.0).abs() < f64::EPSILON); // Not corrupted by 1000.0!

        // Future event (base + 12s >= 110s) triggers tumble
        let mut p2 = HashMap::new();
        p2.insert("v".into(), FactValue::Real(7.0));
        let e2 = RuleEvent::new("E2", "Stream1", "t", base + Duration::from_secs(12), p2);

        let evicted = window.ingest(e2);
        assert_eq!(evicted.len(), 1);
        assert_eq!(evicted[0].id, "E1");
        assert_eq!(window.count(), 1);
        assert!((window.sum("v") - 7.0).abs() < f64::EPSILON);
    }
}
