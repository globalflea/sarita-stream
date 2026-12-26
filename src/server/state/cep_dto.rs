// Copyright (c) 2026 the Sarita project authors

//! Data transfer objects for CEP stream state, window snapshots, and ingestion telemetry.

use std::collections::HashMap;
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::cep::event::RuleEvent;
use crate::server::state::fact_bridge::facts_to_json_map;

/// Declarative configuration for a CEP stream window.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CEPWindowConfig {
    /// Unique window name within the stream.
    pub name: String,
    /// Window type (`"time_sliding"`, `"count_sliding"`, `"tumbling"`, `"session"`).
    #[serde(default = "default_window_type")]
    pub window_type: String,
    /// Duration or session gap in seconds.
    #[serde(default)]
    pub duration_secs: Option<f64>,
    /// Maximum event capacity for count-based windows.
    #[serde(default)]
    pub max_count: Option<usize>,
    /// Allowed lateness in seconds for time-sliding windows.
    #[serde(default)]
    pub allowed_lateness_secs: Option<f64>,
}

fn default_window_type() -> String {
    "time_sliding".to_string()
}

/// Serialized representation of a [`RuleEvent`] inside a window snapshot.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CEPEventDto {
    /// Unique event identifier.
    pub id: String,
    /// Stream partition identifier.
    pub stream_id: String,
    /// Discriminator event type.
    pub event_type: String,
    /// Event-time in milliseconds since UNIX epoch.
    pub timestamp_ms: i64,
    /// JSON-converted event payload.
    pub payload: HashMap<String, Value>,
}

impl From<&RuleEvent> for CEPEventDto {
    fn from(event: &RuleEvent) -> Self {
        let timestamp_ms = event
            .timestamp
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
        Self {
            id: event.id.clone(),
            stream_id: event.stream_id.clone(),
            event_type: event.event_type.clone(),
            timestamp_ms,
            payload: facts_to_json_map(&event.payload),
        }
    }
}

/// Point-in-time state and metrics of a single CEP window.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CEPWindowSnapshot {
    /// Window identifier.
    pub window_name: String,
    /// Stream identifier.
    pub stream_id: String,
    /// Number of events retained in the window.
    pub event_count: usize,
    /// Running sums per numeric field.
    pub sums: HashMap<String, f64>,
    /// Running averages per numeric field.
    pub averages: HashMap<String, f64>,
    /// Events currently buffered in the window.
    pub events: Vec<CEPEventDto>,
}

/// Aggregate telemetry and window state for a managed CEP stream.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CEPStreamStats {
    /// Stream identifier.
    pub stream_id: String,
    /// Optional ruleset bound to this stream.
    pub ruleset_name: Option<String>,
    /// Total events ingested into this stream.
    pub events_ingested: u64,
    /// Total events evicted across windows on this stream.
    pub events_evicted: u64,
    /// Total rules fired during stream ingestion.
    pub rules_fired: u64,
    /// Number of registered windows on this stream.
    pub active_windows: usize,
    /// Authoritative watermark in milliseconds since UNIX epoch (`0` if uninitialized).
    pub current_watermark_ms: i64,
    /// Total dead-letter / late events recorded on this stream.
    pub late_event_count: u64,
    /// Snapshots of all windows registered on this stream.
    pub windows: HashMap<String, CEPWindowSnapshot>,
}

/// Summary of an event ingestion operation on a managed CEP stream.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CEPStreamIngestSummary {
    /// Stream identifier.
    pub stream_id: String,
    /// Ingested event ID.
    pub event_id: String,
    /// Number of windows that accepted or processed the event.
    pub windows_updated: usize,
    /// Number of events evicted during ingestion.
    pub total_evicted: usize,
    /// Number of rules fired if a ruleset was evaluated.
    pub rules_fired: usize,
    /// Current watermark in milliseconds since UNIX epoch.
    pub watermark_ms: i64,
}
