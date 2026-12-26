// Copyright (c) 2026 the Sarita project authors

//! Relative temporal interval bounds for correlating dual stream events.

#![allow(clippy::doc_markdown)]

use crate::cep::watermark::Watermark;
use std::time::{Duration, SystemTime};

/// Defines a relative temporal horizon $[-\Delta t_{\text{lower}}, +\Delta t_{\text{upper}}]$.
///
/// In stream processing, a temporal join between a Left event $e_L$ ($t_L$) and Right event $e_R$ ($t_R$)
/// requires:
///
/// $$t_R - t_L \in [\text{lower\_bound}, \text{upper\_bound}]$$
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TemporalInterval {
    /// Lower bound offset in seconds relative to the Left event's timestamp.
    lower_bound: f64,
    /// Upper bound offset in seconds relative to the Left event's timestamp.
    upper_bound: f64,
}

impl TemporalInterval {
    /// Creates a temporal interval with explicit lower and upper bounds in seconds.
    ///
    /// # Panics
    ///
    /// Panics if `lower_bound > upper_bound`.
    #[must_use]
    pub fn new(lower_bound: f64, upper_bound: f64) -> Self {
        assert!(
            lower_bound <= upper_bound,
            "lower_bound ({lower_bound}) must be <= upper_bound ({upper_bound})"
        );
        Self {
            lower_bound,
            upper_bound,
        }
    }

    /// Creates a forward interval: Right event occurs $[0, +\Delta t]$ after Left event:
    /// $$t_R \in [t_L, t_L + \Delta t]$$
    #[must_use]
    pub fn forward(duration: Duration) -> Self {
        Self::new(0.0, duration.as_secs_f64())
    }

    /// Creates a backward interval: Right event occurs $[-\Delta t, 0]$ before Left event:
    /// $$t_R \in [t_L - \Delta t, t_L]$$
    #[must_use]
    pub fn backward(duration: Duration) -> Self {
        Self::new(-duration.as_secs_f64(), 0.0)
    }

    /// Creates a symmetric interval: events occur within $\pm \Delta t$ of each other:
    /// $$|t_R - t_L| \le \Delta t$$
    #[must_use]
    pub fn symmetric(duration: Duration) -> Self {
        let secs = duration.as_secs_f64();
        Self::new(-secs, secs)
    }

    /// Creates an interval between arbitrary lower and upper second offsets.
    #[must_use]
    pub fn between(lower_bound: f64, upper_bound: f64) -> Self {
        Self::new(lower_bound, upper_bound)
    }

    /// Lower bound in seconds.
    #[must_use]
    pub const fn lower_bound(&self) -> f64 {
        self.lower_bound
    }

    /// Upper bound in seconds.
    #[must_use]
    pub const fn upper_bound(&self) -> f64 {
        self.upper_bound
    }

    /// Computes the signed time difference $(t_R - t_L)$ in seconds.
    fn time_diff_secs(left_time: SystemTime, right_time: SystemTime) -> f64 {
        if right_time >= left_time {
            right_time
                .duration_since(left_time)
                .unwrap_or_default()
                .as_secs_f64()
        } else {
            -left_time
                .duration_since(right_time)
                .unwrap_or_default()
                .as_secs_f64()
        }
    }

    /// Determines whether the event-time of a Right event falls within the temporal join window of a Left event.
    #[must_use]
    pub fn contains(&self, left_time: SystemTime, right_time: SystemTime) -> bool {
        let diff = Self::time_diff_secs(left_time, right_time);
        diff >= self.lower_bound && diff <= self.upper_bound
    }

    /// Evaluates whether a Left event can no longer match any future Right event given the Right watermark.
    #[must_use]
    pub fn is_left_expired(&self, left_time: SystemTime, right_watermark: Watermark) -> bool {
        if right_watermark == Watermark::DISTANT_PAST {
            return false;
        }
        let diff = Self::time_diff_secs(left_time, right_watermark.timestamp());
        diff > self.upper_bound
    }

    /// Evaluates whether a Right event can no longer match any future Left event given the Left watermark.
    #[must_use]
    pub fn is_right_expired(&self, right_time: SystemTime, left_watermark: Watermark) -> bool {
        if left_watermark == Watermark::DISTANT_PAST {
            return false;
        }
        let diff = Self::time_diff_secs(right_time, left_watermark.timestamp());
        diff > -self.lower_bound
    }
}
