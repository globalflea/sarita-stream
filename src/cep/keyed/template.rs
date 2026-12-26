// Copyright (c) 2026 the Sarita project authors

//! Factory specifications for dynamically instantiating isolated event windows per partition key.

use std::time::Duration;

use crate::cep::window::{
    CountSlidingWindow, EventWindow, SessionWindow, TimeSlidingWindow, TimeTumblingWindow,
};

/// Configuration kind defining window type and temporal parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowTemplateKind {
    /// Time-sliding window of fixed duration.
    TimeSliding {
        /// Window duration in milliseconds.
        duration_ms: u64,
        /// Maximum allowed lateness in milliseconds.
        allowed_lateness_ms: u64,
    },
    /// Count-sliding window of fixed maximum event capacity.
    CountSliding {
        /// Maximum number of events retained.
        max_count: usize,
    },
    /// Fixed non-overlapping tumbling window.
    TimeTumbling {
        /// Window duration in milliseconds.
        duration_ms: u64,
        /// Maximum allowed lateness in milliseconds.
        allowed_lateness_ms: u64,
    },
    /// Dynamic session window demarcated by inactivity gaps.
    Session {
        /// Inactivity gap in milliseconds.
        inactivity_gap_ms: u64,
    },
}

/// Factory specification for instantiating dedicated [`EventWindow`]s per partition key.
#[derive(Debug, Clone)]
pub struct WindowTemplate {
    /// Unique identifier for this window specification.
    pub window_id: String,
    /// Logical stream identifier to which the generated windows will belong.
    pub stream_id: String,
    /// Configuration kind specifying the window parameters.
    pub kind: WindowTemplateKind,
}

impl WindowTemplate {
    /// Creates a new time-sliding window template.
    #[must_use]
    pub fn time_sliding<S: Into<String>>(
        window_id: S,
        stream_id: S,
        duration_ms: u64,
        allowed_lateness_ms: u64,
    ) -> Self {
        Self {
            window_id: window_id.into(),
            stream_id: stream_id.into(),
            kind: WindowTemplateKind::TimeSliding {
                duration_ms,
                allowed_lateness_ms,
            },
        }
    }

    /// Creates a new count-sliding window template.
    #[must_use]
    pub fn count_sliding<S: Into<String>>(window_id: S, stream_id: S, max_count: usize) -> Self {
        Self {
            window_id: window_id.into(),
            stream_id: stream_id.into(),
            kind: WindowTemplateKind::CountSliding { max_count },
        }
    }

    /// Creates a new time-tumbling window template.
    #[must_use]
    pub fn time_tumbling<S: Into<String>>(
        window_id: S,
        stream_id: S,
        duration_ms: u64,
        allowed_lateness_ms: u64,
    ) -> Self {
        Self {
            window_id: window_id.into(),
            stream_id: stream_id.into(),
            kind: WindowTemplateKind::TimeTumbling {
                duration_ms,
                allowed_lateness_ms,
            },
        }
    }

    /// Creates a new session window template.
    #[must_use]
    pub fn session<S: Into<String>>(window_id: S, stream_id: S, inactivity_gap_ms: u64) -> Self {
        Self {
            window_id: window_id.into(),
            stream_id: stream_id.into(),
            kind: WindowTemplateKind::Session { inactivity_gap_ms },
        }
    }

    /// Instantiates an isolated [`EventWindow`] dedicated to the given partition key.
    #[must_use]
    pub fn instantiate(&self, key: &str) -> Box<dyn EventWindow> {
        let instance_id = format!("{}:{}", self.window_id, key);
        match &self.kind {
            WindowTemplateKind::TimeSliding {
                duration_ms,
                allowed_lateness_ms,
            } => Box::new(TimeSlidingWindow::new(
                instance_id,
                self.stream_id.clone(),
                Duration::from_millis(*duration_ms),
                Duration::from_millis(*allowed_lateness_ms),
            )),
            WindowTemplateKind::CountSliding { max_count } => Box::new(CountSlidingWindow::new(
                instance_id,
                self.stream_id.clone(),
                *max_count,
            )),
            WindowTemplateKind::TimeTumbling {
                duration_ms,
                allowed_lateness_ms,
            } => Box::new(TimeTumblingWindow::new(
                instance_id,
                self.stream_id.clone(),
                Duration::from_millis(*duration_ms),
                Duration::from_millis(*allowed_lateness_ms),
            )),
            WindowTemplateKind::Session { inactivity_gap_ms } => Box::new(SessionWindow::new(
                instance_id,
                self.stream_id.clone(),
                Duration::from_millis(*inactivity_gap_ms),
            )),
        }
    }
}
