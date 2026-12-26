// Copyright (c) 2026 the Sarita project authors

//! REST route handlers for Complex Event Processing (CEP) stream management and ingestion.

#![allow(clippy::missing_errors_doc)]

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::server::app::AppState;
use crate::server::dto::ErrorResponse;
use crate::server::state::{
    CEPStreamIngestSummary, CEPStreamManager, CEPStreamStats, CEPWindowConfig, CEPWindowSnapshot,
    json_map_to_facts,
};

/// Request payload for `POST /api/v1/streams`.
#[derive(Debug, Clone, Deserialize)]
pub struct CreateStreamRequest {
    /// Stream identifier.
    pub stream_id: String,
    /// Optional ruleset name to bind for evaluation on ingestion.
    #[serde(default)]
    pub ruleset_name: Option<String>,
    /// Optional window definitions to register on the stream.
    #[serde(default)]
    pub windows: Vec<CEPWindowConfig>,
}

/// Request payload for `POST /api/v1/streams/{id}/ingest`.
#[derive(Debug, Clone, Deserialize)]
pub struct IngestStreamEventRequest {
    /// Optional event ID (auto-generated if omitted).
    #[serde(default)]
    pub id: Option<String>,
    /// Discriminator event type.
    #[serde(default = "default_event_type")]
    pub event_type: String,
    /// Optional event-time in milliseconds since UNIX epoch.
    #[serde(default)]
    pub timestamp_ms: Option<i64>,
    /// Event payload attributes.
    #[serde(default)]
    pub payload: HashMap<String, Value>,
}

fn default_event_type() -> String {
    "EVENT".to_string()
}

/// Response wrapper for `GET /api/v1/streams`.
#[derive(Debug, Clone, Serialize)]
pub struct ListStreamsResponse {
    /// Active CEP streams.
    pub streams: Vec<CEPStreamStats>,
    /// Total stream count.
    pub count: usize,
}

/// `GET /api/v1/streams`
pub async fn list_streams(State(state): State<AppState>) -> Json<ListStreamsResponse> {
    let streams = state.cep_manager.list_streams();
    let count = streams.len();
    Json(ListStreamsResponse { streams, count })
}

/// `POST /api/v1/streams`
pub async fn create_stream(
    State(state): State<AppState>,
    Json(req): Json<CreateStreamRequest>,
) -> Result<(StatusCode, Json<CEPStreamStats>), (StatusCode, Json<ErrorResponse>)> {
    let stream_id = req.stream_id.trim();
    if stream_id.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: "stream_id cannot be empty".to_string(),
                reason: None,
            }),
        ));
    }
    let stream_stats = state
        .cep_manager
        .create_stream(stream_id, &req.windows, req.ruleset_name);
    Ok((StatusCode::CREATED, Json(stream_stats)))
}

/// `GET /api/v1/streams/{id}` and `GET /api/v1/streams/{id}/stats`
pub async fn get_stream_stats(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<CEPStreamStats>, (StatusCode, Json<ErrorResponse>)> {
    state
        .cep_manager
        .get_stream_stats(&id)
        .map(Json)
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                Json(ErrorResponse {
                    error: format!("CEP stream '{id}' not found"),
                    reason: None,
                }),
            )
        })
}

/// `DELETE /api/v1/streams/{id}`
pub async fn destroy_stream(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<StatusCode, (StatusCode, Json<ErrorResponse>)> {
    if state.cep_manager.destroy_stream(&id) {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err((
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("CEP stream '{id}' not found"),
                reason: None,
            }),
        ))
    }
}

/// `POST /api/v1/streams/{id}/ingest`
pub async fn ingest_stream_event(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<IngestStreamEventRequest>,
) -> (StatusCode, Json<CEPStreamIngestSummary>) {
    let ts_ms = req.timestamp_ms.unwrap_or_else(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
    });
    let event_id = req.id.unwrap_or_else(|| format!("evt-{ts_ms}"));
    let facts = json_map_to_facts(&req.payload);
    let event = CEPStreamManager::build_event(event_id, &id, &req.event_type, ts_ms, facts);

    let kb = state
        .cep_manager
        .stream_ruleset_name(&id)
        .and_then(|name| state.repository.get(&name));

    let summary = state.cep_manager.ingest_event(&id, &event, kb.as_deref());

    let broadcast_payload = serde_json::json!({
        "type": "event_ingested",
        "stream_id": id,
        "event_id": summary.event_id,
        "event_type": req.event_type,
        "payload": req.payload,
        "rules_fired": summary.rules_fired
    })
    .to_string();
    state.hub.publish(&broadcast_payload);

    (StatusCode::OK, Json(summary))
}

/// `GET /api/v1/streams/{id}/windows/{win}`
pub async fn get_stream_window(
    State(state): State<AppState>,
    Path((id, win)): Path<(String, String)>,
) -> Result<Json<CEPWindowSnapshot>, (StatusCode, Json<ErrorResponse>)> {
    state
        .cep_manager
        .get_window_snapshot(&id, &win)
        .map(Json)
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                Json(ErrorResponse {
                    error: format!("Window '{win}' on stream '{id}' not found"),
                    reason: None,
                }),
            )
        })
}
