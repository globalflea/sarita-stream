// Copyright (c) 2026 the Sarita project authors

//! Memory window interfaces and snapshot representations for streaming events.

pub mod session;
pub mod sliding_count;
pub mod sliding_time;
pub mod tumbling;

pub use session::SessionWindow;
pub use sliding_count::CountSlidingWindow;
pub use sliding_time::TimeSlidingWindow;
pub use tumbling::TimeTumblingWindow;

use crate::cep::event::RuleEvent;
use crate::cep::watermark::Watermark;
use crate::model::fact_value::FactValue;
use std::collections::HashMap;
use std::time::SystemTime;

/// Immutable point-in-time snapshot of window metrics and state.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowSnapshot {
    /// Window identifier.
    pub window_id: String,
    /// Stream partition identifier.
    pub stream_id: String,
    /// Event count currently retained.
    pub count: usize,
    /// Reference evaluation timestamp.
    pub timestamp: SystemTime,
    /// Running sums.
    pub sums: HashMap<String, f64>,
    /// Running averages.
    pub averages: HashMap<String, f64>,
    /// Running minimums.
    pub minimums: HashMap<String, f64>,
    /// Running maximums.
    pub maximums: HashMap<String, f64>,
}

impl WindowSnapshot {
    /// Converts this window snapshot into a [`FactValue::Object`].
    #[must_use]
    pub fn to_fact_value(&self) -> FactValue {
        let mut map = HashMap::new();
        map.insert(
            "WindowId".to_string(),
            FactValue::String(self.window_id.clone()),
        );
        map.insert(
            "StreamId".to_string(),
            FactValue::String(self.stream_id.clone()),
        );
        map.insert(
            "Count".to_string(),
            FactValue::Integer(i64::try_from(self.count).unwrap_or(i64::MAX)),
        );

        let mut sums_map = HashMap::new();
        for (k, v) in &self.sums {
            sums_map.insert(k.clone(), FactValue::Real(*v));
        }
        map.insert("Sums".to_string(), FactValue::Object(sums_map));

        let mut avgs_map = HashMap::new();
        for (k, v) in &self.averages {
            avgs_map.insert(k.clone(), FactValue::Real(*v));
        }
        map.insert("Averages".to_string(), FactValue::Object(avgs_map));

        FactValue::Object(map)
    }
}

/// Generic trait implemented by all streaming CEP window varieties.
pub trait EventWindow: Send + Sync {
    /// Unique identifier for this window.
    fn window_id(&self) -> &str;

    /// Stream partition filter for this window.
    fn stream_id(&self) -> &str;

    /// Number of active events in the window.
    fn count(&self) -> usize;

    /// Ingests an event into the window, returning any evicted events.
    fn ingest(&mut self, event: RuleEvent) -> Vec<RuleEvent>;

    /// Evicts expired events as of the specified current timestamp.
    fn evict_expired(&mut self, current_time: SystemTime) -> Vec<RuleEvent>;

    /// Advances watermark and evicts expired events past the watermark horizon.
    fn advance_watermark(&mut self, watermark: Watermark) -> Vec<RuleEvent>;

    /// Running sum for the specified field.
    fn sum(&self, field: &str) -> f64;

    /// Running average for the specified field.
    fn avg(&self, field: &str) -> f64;

    /// Running minimum for the specified field.
    fn min(&self, field: &str) -> Option<f64>;

    /// Running maximum for the specified field.
    fn max(&self, field: &str) -> Option<f64>;

    /// Produces a point-in-time snapshot of window metrics.
    fn snapshot(&self) -> WindowSnapshot;

    /// Returns a cloned list of all events currently retained in the window.
    fn events(&self) -> Vec<RuleEvent> {
        Vec::new()
    }

    /// Clears and empties the window.
    fn clear(&mut self);
}
