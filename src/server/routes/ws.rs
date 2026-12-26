// Copyright (c) 2026 the Sarita project authors

//! WebSocket streaming endpoint for real-time bidirectional event ingress and egress.

use std::collections::HashMap;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::State;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::response::Response;
use futures_util::{SinkExt, StreamExt};
use serde_json::Value;

use crate::server::app::AppState;
use crate::server::state::{CEPStreamManager, json_to_fact_value};

/// Maximum allowable payload keys per inbound frame to prevent resource exhaustion.
const MAX_PAYLOAD_KEYS: usize = 256;

/// Maximum allowable string length per fact string value.
const MAX_STRING_LENGTH: usize = 4096;

/// `GET /api/v1/cep/ws` and `GET /ws/cep`
///
/// Upgrades HTTP request to a bidirectional WebSocket session.
pub async fn ws_handler(ws: WebSocketUpgrade, State(state): State<AppState>) -> Response {
    ws.on_upgrade(move |socket| handle_websocket_session(socket, state))
}

async fn handle_websocket_session(socket: WebSocket, state: AppState) {
    let (mut sender, mut receiver) = socket.split();
    let mut rx = state.hub.subscribe();

    let sub_count = state.hub.subscriber_count();
    let welcome = serde_json::json!({
        "type": "connected",
        "status": "ready",
        "active_subscribers": sub_count
    })
    .to_string();

    if sender.send(Message::Text(welcome.into())).await.is_err() {
        return;
    }

    loop {
        tokio::select! {
            broadcast_msg = rx.recv() => {
                match broadcast_msg {
                    Ok(msg) => {
                        if sender.send(Message::Text(msg.into())).await.is_err() {
                            break;
                        }
                    }
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
            inbound_msg = receiver.next() => {
                match inbound_msg {
                    Some(Ok(Message::Text(text))) => {
                        let resp = process_inbound_frame(&text, &state);
                        if sender.send(Message::Text(resp.into())).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Ping(payload))) => {
                        if sender.send(Message::Pong(payload)).await.is_err() {
                            break;
                        }
                    }
                    Some(Ok(Message::Close(_))) | None => break,
                    _ => {}
                }
            }
        }
    }
}

/// Enforces bounds on dictionary size and payload string lengths.
fn validate_payload_bounds(payload: &Value) -> Result<(), String> {
    if let Some(payload_obj) = payload.as_object() {
        if payload_obj.len() > MAX_PAYLOAD_KEYS {
            return Err(format!(
                "Payload exceeds maximum allowed keys ({MAX_PAYLOAD_KEYS})"
            ));
        }

        for (k, v) in payload_obj {
            if let Some(s) = v.as_str() {
                if s.len() > MAX_STRING_LENGTH {
                    return Err(format!(
                        "String value for '{k}' exceeds {MAX_STRING_LENGTH} bytes"
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Validates and processes a raw inbound text frame, returning a JSON response.
fn process_inbound_frame(text: &str, state: &AppState) -> String {
    let parsed: Value = match serde_json::from_str(text) {
        Ok(v) => v,
        Err(_) => {
            return serde_json::json!({
                "type": "error",
                "message": "Invalid JSON frame"
            })
            .to_string();
        }
    };

    let action = parsed
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("ingest");

    match action {
        "ingest" => handle_ws_ingest(&parsed, state),
        "clear" => {
            let stream_id = parsed
                .get("stream_id")
                .or_else(|| parsed.get("streamId"))
                .and_then(Value::as_str)
                .unwrap_or("default");
            let cleared = state.cep_manager.clear_stream(stream_id);

            serde_json::json!({
                "type": "ack",
                "status": "cleared",
                "stream_id": stream_id,
                "cleared_count": cleared
            })
            .to_string()
        }
        "ping" => {
            let now_ms = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis();

            serde_json::json!({
                "type": "pong",
                "timestamp_ms": now_ms
            })
            .to_string()
        }
        other => serde_json::json!({
            "type": "error",
            "message": format!("Unknown action: {other}")
        })
        .to_string(),
    }
}

fn handle_ws_ingest(parsed: &Value, state: &AppState) -> String {
    let stream_id = parsed
        .get("stream_id")
        .or_else(|| parsed.get("streamId"))
        .and_then(Value::as_str)
        .unwrap_or("default");
    let event_type = parsed
        .get("event_type")
        .or_else(|| parsed.get("eventType"))
        .and_then(Value::as_str)
        .unwrap_or("EVENT");
    let payload = parsed.get("payload").unwrap_or(&Value::Null);

    if let Err(err_msg) = validate_payload_bounds(payload) {
        return serde_json::json!({
            "type": "error",
            "message": err_msg
        })
        .to_string();
    }

    let mut facts = HashMap::new();
    if let Some(obj) = payload.as_object() {
        for (k, v) in obj {
            facts.insert(k.clone(), json_to_fact_value(v));
        }
    }
    let ts_ms = parsed
        .get("timestamp_ms")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let event =
        CEPStreamManager::build_event(format!("ws-{ts_ms}"), stream_id, event_type, ts_ms, facts);
    let kb = state
        .cep_manager
        .stream_ruleset_name(stream_id)
        .and_then(|name| state.repository.get(&name));
    let _ = state
        .cep_manager
        .ingest_event(stream_id, &event, kb.as_deref());

    let broadcast_payload = serde_json::json!({
        "type": "event_ingested",
        "stream_id": stream_id,
        "event_type": event_type,
        "payload": payload
    })
    .to_string();
    state.hub.publish(&broadcast_payload);

    serde_json::json!({
        "type": "ack",
        "status": "ingested",
        "stream_id": stream_id,
        "event_type": event_type
    })
    .to_string()
}
