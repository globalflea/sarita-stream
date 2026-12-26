// Copyright (c) 2026 the Sarita project authors

//! Asynchronous CEP streaming operations, bi-directional ingress, and server egress.

#![allow(
    clippy::wildcard_imports,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

use crate::cep::{EventStream, RuleEvent};
use crate::grpc::types::*;
use crate::model::fact_value::FactValue;
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::mpsc;

/// Handles bi-directional streaming ingestion.
pub async fn handle_ingest_stream(
    event_stream: Arc<tokio::sync::RwLock<EventStream>>,
    mut rx_req: mpsc::Receiver<IngestEventRequestProto>,
    tx_resp: mpsc::Sender<IngestEventResponseProto>,
) {
    while let Some(req) = rx_req.recv().await {
        match req {
            IngestEventRequestProto::Event(evt_proto) => {
                let payload: HashMap<String, FactValue> = proto_to_fact_map(&evt_proto.payload);
                let timestamp = std::time::UNIX_EPOCH
                    + std::time::Duration::from_millis(evt_proto.timestamp_millis.max(0) as u64);

                let event = RuleEvent::new(
                    evt_proto.id,
                    evt_proto.stream_id.clone(),
                    evt_proto.event_type,
                    timestamp,
                    payload,
                );

                let mut stream_guard = event_stream.write().await;
                let _ = stream_guard.ingest(&event, None, None, None);
            }
            IngestEventRequestProto::Watermark(wm_proto) => {
                let wm_time = std::time::UNIX_EPOCH
                    + std::time::Duration::from_millis(wm_proto.timestamp_millis.max(0) as u64);
                let mut stream_guard = event_stream.write().await;
                stream_guard.advance_watermark(wm_time);

                let _ = tx_resp
                    .send(IngestEventResponseProto::WatermarkAck(wm_proto))
                    .await;
            }
        }
    }
}

/// Handles server-streaming egress for a designated stream.
pub async fn handle_subscribe_stream_events(
    stream_id: String,
    limit: i32,
    tx_resp: mpsc::Sender<StreamEgressMessageProto>,
) {
    let _ = limit;
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;

    let heartbeat = StreamEgressMessageProto {
        message_type: "heartbeat".to_string(),
        timestamp_millis: now_ms,
        stream_id,
        window_snapshot: None,
        pattern_match: None,
        details: "Subscribed to stream".to_string(),
    };

    let _ = tx_resp.send(heartbeat).await;
}
