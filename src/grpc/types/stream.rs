// Copyright (c) 2026 the Sarita project authors

//! gRPC wire message types for Complex Event Processing (CEP) ingress, egress, and unary streams.

#![allow(clippy::doc_markdown)]

use crate::grpc::types::fact::FactValueProto;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Rule event representation in gRPC wire format.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct RuleEventProto {
    /// Unique event identifier.
    pub id: String,
    /// Partition or stream identifier.
    pub stream_id: String,
    /// Event category/type name.
    pub event_type: String,
    /// Event occurrence timestamp in millis since UNIX epoch.
    pub timestamp_millis: i64,
    /// Ingestion timestamp in millis since UNIX epoch.
    pub ingested_at_millis: i64,
    /// Event payload properties map.
    #[serde(default)]
    pub payload: HashMap<String, FactValueProto>,
}

/// Watermark marker message.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WatermarkProto {
    /// Watermark timestamp in millis since UNIX epoch.
    pub timestamp_millis: i64,
}

/// Ingest request in client-streaming RPC.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum IngestEventRequestProto {
    /// New domain event.
    Event(RuleEventProto),
    /// Watermark advancement.
    Watermark(WatermarkProto),
}

/// Pattern match notification.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PatternMatchProto {
    /// Unique match instance identifier.
    pub match_id: String,
    /// ID of the matched pattern definition.
    pub pattern_id: String,
    /// Descriptive name of the pattern.
    pub pattern_name: String,
    /// Partition key string.
    pub partition_key: String,
    /// Duration of the matched sequence in seconds.
    pub duration_seconds: f64,
    /// Timestamp millis of the first event in the sequence.
    pub first_event_millis: i64,
    /// Timestamp millis of the last event in the sequence.
    pub last_event_millis: i64,
    /// Map of matched events keyed by quantifier stage name.
    #[serde(default)]
    pub events: HashMap<String, RuleEventProto>,
}

/// Notice emitted when an ingested event arrives behind the current watermark.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LateEventNoticeProto {
    /// Identifier of the late event.
    pub event_id: String,
    /// Timestamp millis of the event.
    pub event_timestamp_millis: i64,
    /// Active watermark timestamp millis when the event arrived.
    pub watermark_timestamp_millis: i64,
}

/// Response item emitted over the bidirectional ingress stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum IngestEventResponseProto {
    /// Detected sequence pattern match.
    PatternMatch(PatternMatchProto),
    /// Acknowledgement of watermark progression.
    WatermarkAck(WatermarkProto),
    /// Alert for dropped or side-routed late event.
    LateEvent(LateEventNoticeProto),
}

/// Server-streaming subscription request for a specific stream.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamSubscriptionRequest {
    /// Target stream identifier (empty for all streams).
    #[serde(default)]
    pub stream_id: String,
    /// Maximum number of messages to receive (0 for unlimited).
    #[serde(default)]
    pub limit: i32,
}

/// Snapshot of window aggregation metrics.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WindowSnapshotProto {
    /// Stream identifier.
    pub stream_id: String,
    /// Window name or tag.
    pub window_name: String,
    /// Total events retained in window.
    pub event_count: i32,
    /// Map of statistical aggregations (count, sum, avg, min, max).
    #[serde(default)]
    pub aggregates: HashMap<String, f64>,
    /// Snapshot timestamp in millis since epoch.
    pub timestamp_millis: i64,
}

/// Unified real-time egress message.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StreamEgressMessageProto {
    /// Message category (window_snapshot, pattern_match, etc.).
    pub message_type: String,
    /// Timestamp in millis.
    pub timestamp_millis: i64,
    /// Stream identifier.
    pub stream_id: String,
    /// Snapshot data if this message represents a window snapshot.
    pub window_snapshot: Option<WindowSnapshotProto>,
    /// Match data if this message represents a pattern match.
    pub pattern_match: Option<PatternMatchProto>,
    /// Additional textual details.
    pub details: String,
}

/// Unary event ingestion request.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EmitEventRequest {
    /// Target stream identifier.
    pub stream_id: String,
    /// Event category.
    pub event_type: String,
    /// Fact payload.
    #[serde(default)]
    pub payload: HashMap<String, FactValueProto>,
    /// Timestamp in millis.
    #[serde(default)]
    pub timestamp_millis: i64,
}

/// Alias for [`EmitEventRequest`].
pub type IngestCEPEventRequest = EmitEventRequest;

/// Unary event ingestion response.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EmitEventResponse {
    /// True if ingestion succeeded.
    pub success: bool,
    /// Identifier assigned to the event.
    pub event_id: String,
    /// Total events in the target stream.
    pub event_count: i32,
    /// Immediate pattern matches triggered by this event.
    #[serde(default)]
    pub triggered_matches: Vec<PatternMatchProto>,
}

/// Alias for [`EmitEventResponse`].
pub type IngestCEPEventResponse = EmitEventResponse;

/// Request for live stream statistics.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct StreamStatsRequest {
    /// Target stream identifier (empty for all).
    #[serde(default)]
    pub stream_id: String,
}

/// Alias for [`StreamStatsRequest`].
pub type GetCEPStreamStatsRequest = StreamStatsRequest;

/// Statistics for an individual window.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WindowStatItemProto {
    /// Window identifier.
    pub window_name: String,
    /// Window algorithm type (sliding_time, tumbling, session, etc.).
    pub window_type: String,
    /// Event count currently retained.
    pub event_count: i32,
    /// Running statistical aggregators.
    #[serde(default)]
    pub aggregates: HashMap<String, f64>,
}

/// Statistics for a stream.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StreamStatItemProto {
    /// Stream identifier.
    pub stream_id: String,
    /// Total ingested events count.
    pub total_events: i32,
    /// Active windows within this stream.
    #[serde(default)]
    pub windows: Vec<WindowStatItemProto>,
    /// Active pattern matchers listening to this stream.
    pub active_patterns: i32,
}

/// Response containing telemetry for all active streams.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct StreamStatsResponse {
    /// List of stream statistics items.
    pub streams: Vec<StreamStatItemProto>,
}

/// Request to clear all events and windows in a stream.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClearStreamRequest {
    /// Target stream identifier.
    pub stream_id: String,
}

/// Alias for [`ClearStreamRequest`].
pub type DestroyCEPStreamRequest = ClearStreamRequest;

/// Declarative window configuration for `CreateCEPStream`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CEPWindowConfigProto {
    /// Window identifier.
    pub name: String,
    /// Window type (`"time_sliding"`, `"count_sliding"`, `"tumbling"`, `"session"`).
    #[serde(default)]
    pub window_type: String,
    /// Window duration in seconds.
    #[serde(default)]
    pub duration_seconds: f64,
    /// Maximum event capacity for count windows.
    #[serde(default)]
    pub max_count: i32,
    /// Allowed lateness in seconds.
    #[serde(default)]
    pub allowed_lateness_seconds: f64,
}

/// Request to create or configure a CEP stream via gRPC.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct CreateCEPStreamRequest {
    /// Target stream identifier.
    pub stream_id: String,
    /// Optional ruleset name bound to the stream.
    #[serde(default)]
    pub ruleset: String,
    /// Windows to register on the stream.
    #[serde(default)]
    pub windows: Vec<CEPWindowConfigProto>,
}

/// Request to fetch the current snapshot of a specific CEP window.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetCEPWindowStateRequest {
    /// Target stream identifier.
    pub stream_id: String,
    /// Target window identifier.
    pub window_name: String,
}
