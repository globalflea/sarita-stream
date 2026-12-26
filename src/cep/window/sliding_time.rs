// Copyright (c) 2026 the Sarita project authors

//! Time-based sliding window maintaining events within a moving duration $[T - \text{duration}, T]$.

use super::{EventWindow, WindowSnapshot};
use crate::cep::aggregator::WindowAggregator;
use crate::cep::event::RuleEvent;
use crate::cep::watermark::Watermark;
use std::collections::{HashMap, VecDeque};
use std::time::{Duration, SystemTime};

/// A time-based sliding window retaining events within a moving temporal horizon.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeSlidingWindow {
    window_id: String,
    stream_id: String,
    duration: Duration,
    allowed_lateness: Duration,
    max_timestamp: Option<SystemTime>,
    buffer: VecDeque<RuleEvent>,
    aggregator: WindowAggregator,
}

impl TimeSlidingWindow {
    /// Creates a new time-sliding window.
    #[must_use]
    pub fn new(
        window_id: impl Into<String>,
        stream_id: impl Into<String>,
        duration: Duration,
        allowed_lateness: Duration,
    ) -> Self {
        Self {
            window_id: window_id.into(),
            stream_id: stream_id.into(),
            duration,
            allowed_lateness,
            max_timestamp: None,
            buffer: VecDeque::new(),
            aggregator: WindowAggregator::new(),
        }
    }

    fn evict_before(&mut self, cutoff: SystemTime) -> Vec<RuleEvent> {
        let mut evicted = Vec::new();
        while let Some(front) = self.buffer.front() {
            if front.timestamp <= cutoff {
                if let Some(removed) = self.buffer.pop_front() {
                    self.aggregator.remove(&removed);
                    evicted.push(removed);
                }
            } else {
                break;
            }
        }
        evicted
    }

    fn insert_sorted(&mut self, event: RuleEvent) {
        if self.buffer.is_empty()
            || self
                .buffer
                .back()
                .is_some_and(|b| b.timestamp <= event.timestamp)
        {
            self.buffer.push_back(event);
            return;
        }

        let idx = match self
            .buffer
            .binary_search_by(|probe| probe.timestamp.cmp(&event.timestamp))
        {
            Ok(pos) | Err(pos) => pos,
        };
        self.buffer.insert(idx, event);
    }
}

impl EventWindow for TimeSlidingWindow {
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

        if let Some(max_ts) = self.max_timestamp {
            let total_cutoff_dur = self.duration + self.allowed_lateness;
            let cutoff = max_ts
                .checked_sub(total_cutoff_dur)
                .unwrap_or(SystemTime::UNIX_EPOCH);

            if event.timestamp < cutoff {
                return Vec::new(); // Late event past allowed threshold dropped
            }
        }

        let ref_time = self
            .max_timestamp
            .map_or(event.timestamp, |max_ts| max_ts.max(event.timestamp));
        self.max_timestamp = Some(ref_time);

        self.aggregator.add(&event);
        self.insert_sorted(event);

        let horizon_cutoff = ref_time
            .checked_sub(self.duration)
            .unwrap_or(SystemTime::UNIX_EPOCH);
        self.evict_before(horizon_cutoff)
    }

    fn evict_expired(&mut self, current_time: SystemTime) -> Vec<RuleEvent> {
        let ref_time = self
            .max_timestamp
            .map_or(current_time, |max_ts| max_ts.max(current_time));
        self.max_timestamp = Some(ref_time);
        let cutoff = current_time
            .checked_sub(self.duration)
            .unwrap_or(SystemTime::UNIX_EPOCH);
        self.evict_before(cutoff)
    }

    fn advance_watermark(&mut self, watermark: Watermark) -> Vec<RuleEvent> {
        let ref_time = self.max_timestamp.map_or(watermark.timestamp, |max_ts| {
            max_ts.max(watermark.timestamp)
        });
        self.max_timestamp = Some(ref_time);
        let cutoff = watermark
            .timestamp
            .checked_sub(self.duration)
            .unwrap_or(SystemTime::UNIX_EPOCH);
        self.evict_before(cutoff)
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
                .max_timestamp
                .or_else(|| self.buffer.back().map(|e| e.timestamp))
                .unwrap_or(SystemTime::UNIX_EPOCH),
            sums,
            averages,
            minimums,
            maximums,
        }
    }

    fn events(&self) -> Vec<RuleEvent> {
        self.buffer.iter().cloned().collect()
    }

    fn clear(&mut self) {
        self.buffer.clear();
        self.aggregator.reset();
        self.max_timestamp = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::fact_value::FactValue;

    #[test]
    fn sliding_time_window_retention_and_eviction() {
        let mut window = TimeSlidingWindow::new(
            "W1",
            "Metrics",
            Duration::from_secs(10),
            Duration::from_secs(2),
        );
        let base = SystemTime::UNIX_EPOCH + Duration::from_secs(100);

        let mut p1 = HashMap::new();
        p1.insert("val".into(), FactValue::Real(10.0));
        let e1 = RuleEvent::new("E1", "Metrics", "t", base, p1);

        let mut p2 = HashMap::new();
        p2.insert("val".into(), FactValue::Real(20.0));
        let e2 = RuleEvent::new("E2", "Metrics", "t", base + Duration::from_secs(5), p2);

        let mut p3 = HashMap::new();
        p3.insert("val".into(), FactValue::Real(30.0));
        let e3 = RuleEvent::new("E3", "Metrics", "t", base + Duration::from_secs(12), p3);

        assert!(window.ingest(e1).is_empty());
        assert_eq!(window.count(), 1);
        assert!((window.sum("val") - 10.0).abs() < f64::EPSILON);

        assert!(window.ingest(e2).is_empty());
        assert_eq!(window.count(), 2);
        assert!((window.sum("val") - 30.0).abs() < f64::EPSILON);

        // e3 at base + 12s causes e1 (base + 0s) to be evicted (12s - 10s = cutoff 2s > 0s)
        let evicted = window.ingest(e3);
        assert_eq!(evicted.len(), 1);
        assert_eq!(evicted[0].id, "E1");
        assert_eq!(window.count(), 2);
        assert!((window.sum("val") - 50.0).abs() < f64::EPSILON);
    }
}
