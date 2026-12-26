// Copyright (c) 2026 the Sarita project authors

//! Session window dynamically grouping events by periods of activity separated by inactivity gaps.

use super::{EventWindow, WindowSnapshot};
use crate::cep::aggregator::WindowAggregator;
use crate::cep::event::RuleEvent;
use crate::cep::watermark::Watermark;
use std::collections::HashMap;
use std::time::{Duration, SystemTime};

/// A session window grouping events bounded by an inactivity gap threshold.
#[derive(Debug, Clone, PartialEq)]
pub struct SessionWindow {
    window_id: String,
    stream_id: String,
    inactivity_gap: Duration,
    buffer: Vec<RuleEvent>,
    aggregator: WindowAggregator,
    last_event_time: Option<SystemTime>,
}

impl SessionWindow {
    /// Creates a new session window with specified inactivity gap duration.
    #[must_use]
    pub fn new(
        window_id: impl Into<String>,
        stream_id: impl Into<String>,
        inactivity_gap: Duration,
    ) -> Self {
        Self {
            window_id: window_id.into(),
            stream_id: stream_id.into(),
            inactivity_gap,
            buffer: Vec::new(),
            aggregator: WindowAggregator::new(),
            last_event_time: None,
        }
    }
}

impl EventWindow for SessionWindow {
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

        if let Some(last) = self.last_event_time {
            if event.timestamp > last + self.inactivity_gap {
                // Gap exceeded: close current session and emit all events
                evicted = std::mem::take(&mut self.buffer);
                self.aggregator.reset();
            }
        }

        self.last_event_time = Some(match self.last_event_time {
            Some(last) => last.max(event.timestamp),
            None => event.timestamp,
        });

        self.aggregator.add(&event);
        self.buffer.push(event);
        evicted
    }

    fn evict_expired(&mut self, current_time: SystemTime) -> Vec<RuleEvent> {
        if let Some(last) = self.last_event_time {
            if current_time >= last + self.inactivity_gap && !self.buffer.is_empty() {
                let closed = std::mem::take(&mut self.buffer);
                self.aggregator.reset();
                self.last_event_time = None;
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
            timestamp: self.last_event_time.unwrap_or(SystemTime::UNIX_EPOCH),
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
        self.last_event_time = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::fact_value::FactValue;

    #[test]
    fn session_window_gap_expiration() {
        let mut window = SessionWindow::new("Sess1", "UserEvents", Duration::from_secs(5));
        let base = SystemTime::UNIX_EPOCH + Duration::from_secs(10);

        let mut p1 = HashMap::new();
        p1.insert("clicks".into(), FactValue::Integer(1));
        let e1 = RuleEvent::new("E1", "UserEvents", "click", base, p1);

        let mut p2 = HashMap::new();
        p2.insert("clicks".into(), FactValue::Integer(2));
        let e2 = RuleEvent::new(
            "E2",
            "UserEvents",
            "click",
            base + Duration::from_secs(3),
            p2,
        );

        assert!(window.ingest(e1).is_empty());
        assert_eq!(window.count(), 1);

        // Within 5s gap: session extends
        assert!(window.ingest(e2).is_empty());
        assert_eq!(window.count(), 2);
        assert!((window.sum("clicks") - 3.0).abs() < f64::EPSILON);

        // Advance past gap (base + 3s + 6s = base + 9s)
        let closed = window.evict_expired(base + Duration::from_secs(9));
        assert_eq!(closed.len(), 2);
        assert_eq!(window.count(), 0);
    }
}
