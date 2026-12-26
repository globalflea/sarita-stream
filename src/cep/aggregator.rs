// Copyright (c) 2026 the Sarita project authors

//! Incremental $O(1)$ statistical aggregators across streaming CEP windows.

use crate::cep::event::RuleEvent;
use crate::collections::monotonic_deque::{MonotonicDeque, MonotonicOrder};
use std::collections::HashMap;

/// Maintains amortized $O(1)$ incremental statistical aggregators across a window.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowAggregator {
    count: usize,
    sums: HashMap<String, f64>,
    min_deques: HashMap<String, MonotonicDeque<f64, u64>>,
    max_deques: HashMap<String, MonotonicDeque<f64, u64>>,
    event_sequences: HashMap<String, u64>,
    next_seq: u64,
}

impl Default for WindowAggregator {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowAggregator {
    /// Creates a new window aggregator.
    #[must_use]
    pub fn new() -> Self {
        Self {
            count: 0,
            sums: HashMap::new(),
            min_deques: HashMap::new(),
            max_deques: HashMap::new(),
            event_sequences: HashMap::new(),
            next_seq: 0,
        }
    }

    /// Total count of events currently held in the window.
    #[must_use]
    pub const fn count(&self) -> usize {
        self.count
    }

    /// Ingests an event, incrementally updating sums and monotonic min/max deques in $O(1)$.
    pub fn add(&mut self, event: &RuleEvent) {
        self.count += 1;
        let seq = self.next_seq;
        self.next_seq += 1;
        self.event_sequences.insert(event.id.clone(), seq);

        for field in event.payload.keys() {
            if let Some(val) = event.double(field) {
                *self.sums.entry(field.clone()).or_insert(0.0) += val;

                // 1. Monotonic increasing deque for MIN
                let min_deque = self
                    .min_deques
                    .entry(field.clone())
                    .or_insert_with(|| MonotonicDeque::new(MonotonicOrder::Increasing));
                min_deque.push(val, seq);

                // 2. Monotonic decreasing deque for MAX
                let max_deque = self
                    .max_deques
                    .entry(field.clone())
                    .or_insert_with(|| MonotonicDeque::new(MonotonicOrder::Decreasing));
                max_deque.push(val, seq);
            }
        }
    }

    /// Evicts an event, incrementally updating sums and deques.
    pub fn remove(&mut self, event: &RuleEvent) {
        if self.count == 0 {
            return;
        }
        self.count -= 1;
        let Some(seq) = self.event_sequences.remove(&event.id) else {
            return;
        };

        for field in event.payload.keys() {
            if let Some(val) = event.double(field) {
                if let Some(current_sum) = self.sums.get_mut(field) {
                    let updated = *current_sum - val;
                    // Guard against small floating point drift
                    if self.count == 0 || updated.abs() < 1e-12 {
                        *current_sum = 0.0;
                    } else {
                        *current_sum = updated;
                    }
                }

                if let Some(min_deque) = self.min_deques.get_mut(field) {
                    min_deque.remove(&seq);
                }

                if let Some(max_deque) = self.max_deques.get_mut(field) {
                    max_deque.remove(&seq);
                }
            }
        }

        if self.count == 0 {
            self.reset();
        }
    }

    /// Resets all aggregators and counters.
    pub fn reset(&mut self) {
        self.count = 0;
        self.sums.clear();
        self.min_deques.clear();
        self.max_deques.clear();
        self.event_sequences.clear();
    }

    /// Running sum for the specified numeric attribute, or 0.0 if not present.
    #[must_use]
    pub fn sum(&self, field: &str) -> f64 {
        self.sums.get(field).copied().unwrap_or(0.0)
    }

    /// Running arithmetic mean for the specified numeric attribute, or 0.0 if empty.
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub fn avg(&self, field: &str) -> f64 {
        if self.count == 0 {
            0.0
        } else {
            self.sum(field) / (self.count as f64)
        }
    }

    /// Running minimum for the specified numeric attribute in $O(1)$ time.
    #[must_use]
    pub fn min(&self, field: &str) -> Option<f64> {
        if self.count == 0 {
            None
        } else {
            self.min_deques.get(field)?.extremum().copied()
        }
    }

    /// Running maximum for the specified numeric attribute in $O(1)$ time.
    #[must_use]
    pub fn max(&self, field: &str) -> Option<f64> {
        if self.count == 0 {
            None
        } else {
            self.max_deques.get(field)?.extremum().copied()
        }
    }

    /// All numeric fields currently tracked.
    #[must_use]
    pub fn tracked_fields(&self) -> Vec<String> {
        self.sums.keys().cloned().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::fact_value::FactValue;
    use std::time::SystemTime;

    #[test]
    fn window_aggregator_arithmetic_and_min_max() {
        let mut agg = WindowAggregator::new();
        let now = SystemTime::UNIX_EPOCH;

        let mut p1 = HashMap::new();
        p1.insert("Temp".into(), FactValue::Real(20.0));
        let e1 = RuleEvent::new("E1", "s", "t", now, p1);

        let mut p2 = HashMap::new();
        p2.insert("Temp".into(), FactValue::Real(30.0));
        let e2 = RuleEvent::new("E2", "s", "t", now, p2);

        let mut p3 = HashMap::new();
        p3.insert("Temp".into(), FactValue::Real(25.0));
        let e3 = RuleEvent::new("E3", "s", "t", now, p3);

        agg.add(&e1);
        agg.add(&e2);
        agg.add(&e3);

        assert_eq!(agg.count(), 3);
        assert!((agg.sum("Temp") - 75.0).abs() < f64::EPSILON);
        assert!((agg.avg("Temp") - 25.0).abs() < f64::EPSILON);
        assert_eq!(agg.min("Temp"), Some(20.0));
        assert_eq!(agg.max("Temp"), Some(30.0));

        agg.remove(&e1);
        assert_eq!(agg.count(), 2);
        assert!((agg.sum("Temp") - 55.0).abs() < f64::EPSILON);
        assert!((agg.avg("Temp") - 27.5).abs() < f64::EPSILON);
        assert_eq!(agg.min("Temp"), Some(25.0));
        assert_eq!(agg.max("Temp"), Some(30.0));
    }
}
