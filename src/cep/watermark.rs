// Copyright (c) 2026 the Sarita project authors

//! Watermark tracking and out-of-order stream progress metrics.

use std::time::{Duration, SystemTime};

/// An event-time progress indicator asserting that all records with timestamps $\le W$ have been observed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Watermark {
    /// Timestamp watermark threshold.
    pub timestamp: SystemTime,
}

impl Watermark {
    /// Watermark at the beginning of Unix time.
    pub const DISTANT_PAST: Self = Self {
        timestamp: SystemTime::UNIX_EPOCH,
    };

    /// Constructs a watermark at a specific timestamp.
    #[must_use]
    pub const fn new(timestamp: SystemTime) -> Self {
        Self { timestamp }
    }

    /// Watermark timestamp threshold.
    #[must_use]
    pub const fn timestamp(&self) -> SystemTime {
        self.timestamp
    }
}

/// Strategy generating event-time watermarks from observed event streams.
pub trait WatermarkGenerator: Send + Sync {
    /// Evaluates watermark advancement upon each incoming event.
    fn on_event(&mut self, timestamp: SystemTime) -> Option<Watermark>;

    /// Evaluates watermark advancement on periodic time intervals.
    fn on_periodic(&mut self) -> Option<Watermark>;

    /// Returns the current authoritative watermark.
    fn current_watermark(&self) -> Watermark;
}

/// A watermark generator allowing a bounded amount of out-of-order event lateness.
#[derive(Debug, Clone)]
pub struct BoundedOutOfOrdernessGenerator {
    max_out_of_orderness: Duration,
    max_observed_timestamp: Option<SystemTime>,
    current_watermark: Watermark,
}

impl BoundedOutOfOrdernessGenerator {
    /// Creates a new generator allowing up to `max_out_of_orderness` event lateness.
    #[must_use]
    pub const fn new(max_out_of_orderness: Duration) -> Self {
        Self {
            max_out_of_orderness,
            max_observed_timestamp: None,
            current_watermark: Watermark::DISTANT_PAST,
        }
    }
}

impl WatermarkGenerator for BoundedOutOfOrdernessGenerator {
    fn on_event(&mut self, timestamp: SystemTime) -> Option<Watermark> {
        let update_max = match self.max_observed_timestamp {
            Some(max_ts) => timestamp > max_ts,
            None => true,
        };
        if update_max {
            self.max_observed_timestamp = Some(timestamp);
            let watermark_ts = timestamp
                .checked_sub(self.max_out_of_orderness)
                .unwrap_or(SystemTime::UNIX_EPOCH);
            if watermark_ts > self.current_watermark.timestamp {
                self.current_watermark = Watermark::new(watermark_ts);
                return Some(self.current_watermark);
            }
        }
        None
    }

    fn on_periodic(&mut self) -> Option<Watermark> {
        if let Some(max_ts) = self.max_observed_timestamp {
            let watermark_ts = max_ts
                .checked_sub(self.max_out_of_orderness)
                .unwrap_or(SystemTime::UNIX_EPOCH);
            if watermark_ts > self.current_watermark.timestamp {
                self.current_watermark = Watermark::new(watermark_ts);
                return Some(self.current_watermark);
            }
        }
        None
    }

    fn current_watermark(&self) -> Watermark {
        self.current_watermark
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_out_of_orderness_advances() {
        let mut generator = BoundedOutOfOrdernessGenerator::new(Duration::from_secs(5));
        let base = SystemTime::UNIX_EPOCH + Duration::from_secs(100);

        let wm1 = generator.on_event(base);
        assert_eq!(
            wm1,
            Some(Watermark::new(
                SystemTime::UNIX_EPOCH + Duration::from_secs(95)
            ))
        );

        // Out of order event within bounds: no new watermark
        let wm2 = generator.on_event(base - Duration::from_secs(2));
        assert_eq!(wm2, None);

        // Event advancing maximum
        let wm3 = generator.on_event(base + Duration::from_secs(10));
        assert_eq!(
            wm3,
            Some(Watermark::new(
                SystemTime::UNIX_EPOCH + Duration::from_secs(105)
            ))
        );
    }
}
