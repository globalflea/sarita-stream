// Copyright (c) 2026 the Sarita project authors

//! Count-based sliding window retaining at most $N$ events via a zero-copy circular ring buffer.

use super::{EventWindow, WindowSnapshot};
use crate::cep::aggregator::WindowAggregator;
use crate::cep::event::RuleEvent;
use crate::cep::watermark::Watermark;
use crate::collections::ring_buffer::RingBuffer;
use std::collections::HashMap;
use std::time::SystemTime;

/// A count-based sliding window retaining at most $N$ events.
#[derive(Debug, Clone, PartialEq)]
pub struct CountSlidingWindow {
    window_id: String,
    stream_id: String,
    capacity: usize,
    buffer: RingBuffer<RuleEvent>,
    aggregator: WindowAggregator,
}

impl CountSlidingWindow {
    /// Creates a new count-sliding window with capacity $N \ge 1$.
    ///
    /// # Panics
    /// Panics if `capacity` is 0.
    #[must_use]
    pub fn new(
        window_id: impl Into<String>,
        stream_id: impl Into<String>,
        capacity: usize,
    ) -> Self {
        Self {
            window_id: window_id.into(),
            stream_id: stream_id.into(),
            capacity,
            buffer: RingBuffer::new(capacity),
            aggregator: WindowAggregator::new(),
        }
    }
}

impl EventWindow for CountSlidingWindow {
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

        let mut evicted = Vec::new();
        if let Some(removed) = self.buffer.push(event.clone()) {
            self.aggregator.remove(&removed);
            evicted.push(removed);
        }
        self.aggregator.add(&event);
        evicted
    }

    fn evict_expired(&mut self, _current_time: SystemTime) -> Vec<RuleEvent> {
        Vec::new()
    }

    fn advance_watermark(&mut self, _watermark: Watermark) -> Vec<RuleEvent> {
        Vec::new()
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
                .back()
                .map_or(SystemTime::UNIX_EPOCH, |e| e.timestamp),
            sums,
            averages,
            minimums,
            maximums,
        }
    }

    fn events(&self) -> Vec<RuleEvent> {
        self.buffer.to_vec()
    }

    fn clear(&mut self) {
        self.buffer.clear();
        self.aggregator.reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::fact_value::FactValue;

    #[test]
    fn count_sliding_window_capacity_eviction() {
        let mut window = CountSlidingWindow::new("CountW", "Orders", 2);
        let now = SystemTime::UNIX_EPOCH;

        let mut p1 = HashMap::new();
        p1.insert("amount".into(), FactValue::Real(100.0));
        let e1 = RuleEvent::new("E1", "Orders", "t", now, p1);

        let mut p2 = HashMap::new();
        p2.insert("amount".into(), FactValue::Real(200.0));
        let e2 = RuleEvent::new("E2", "Orders", "t", now, p2);

        let mut p3 = HashMap::new();
        p3.insert("amount".into(), FactValue::Real(300.0));
        let e3 = RuleEvent::new("E3", "Orders", "t", now, p3);

        assert!(window.ingest(e1).is_empty());
        assert_eq!(window.count(), 1);
        assert!((window.sum("amount") - 100.0).abs() < f64::EPSILON);

        assert!(window.ingest(e2).is_empty());
        assert_eq!(window.count(), 2);
        assert!((window.sum("amount") - 300.0).abs() < f64::EPSILON);

        // e3 exceeds capacity 2, evicts e1
        let evicted = window.ingest(e3);
        assert_eq!(evicted.len(), 1);
        assert_eq!(evicted[0].id, "E1");
        assert_eq!(window.count(), 2);
        assert!((window.sum("amount") - 500.0).abs() < f64::EPSILON);
    }
}
