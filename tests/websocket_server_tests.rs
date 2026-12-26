// Copyright (c) 2026 the Sarita project authors

//! Integration tests for WebSocket bidirectional event streaming and frame processing.

use std::net::SocketAddr;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use sarita_stream::server::app::{AppState, create_app};
use tokio_tungstenite::tungstenite::Message;

async fn spawn_test_server() -> (SocketAddr, tokio::task::JoinHandle<()>) {
    let app_state = AppState::new();
    let app = create_app(app_state);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind should succeed");
    let addr = listener.local_addr().expect("local addr should succeed");

    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    // Brief wait for listener to be active
    tokio::time::sleep(Duration::from_millis(50)).await;
    (addr, handle)
}

#[tokio::test]
async fn test_websocket_handshake_and_welcome() {
    let (addr, server_handle) = spawn_test_server().await;
    let ws_url = format!("ws://{addr}/ws/cep");

    let (mut ws_stream, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("handshake should succeed");

    // Expect initial welcome frame
    let msg = ws_stream
        .next()
        .await
        .expect("stream item")
        .expect("valid frame");

    if let Message::Text(text) = msg {
        let parsed: serde_json::Value = serde_json::from_str(&text).expect("valid json");
        assert_eq!(parsed["type"], "connected");
        assert_eq!(parsed["status"], "ready");
    } else {
        panic!("expected text frame, got {msg:?}");
    }

    let _ = ws_stream.close(None).await;
    server_handle.abort();
}

#[tokio::test]
async fn test_websocket_ping_pong_and_ingest() {
    let (addr, server_handle) = spawn_test_server().await;
    let ws_url = format!("ws://{addr}/api/v1/cep/ws");

    let (mut ws_stream, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("handshake should succeed");

    // Consume welcome frame
    let _ = ws_stream.next().await;

    // Send ping frame
    let ping_req = serde_json::json!({
        "action": "ping"
    })
    .to_string();
    ws_stream
        .send(Message::Text(ping_req.into()))
        .await
        .expect("send ping");

    let pong_resp = ws_stream
        .next()
        .await
        .expect("stream item")
        .expect("valid frame");
    if let Message::Text(text) = pong_resp {
        let parsed: serde_json::Value = serde_json::from_str(&text).expect("valid json");
        assert_eq!(parsed["type"], "pong");
        assert!(parsed["timestamp_ms"].is_number());
    } else {
        panic!("expected text frame, got {pong_resp:?}");
    }

    // Send ingest frame
    let ingest_req = serde_json::json!({
        "action": "ingest",
        "stream_id": "sensor-alpha",
        "event_type": "TEMPERATURE_SPIKE",
        "payload": {
            "temp_c": 88.5
        }
    })
    .to_string();

    ws_stream
        .send(Message::Text(ingest_req.into()))
        .await
        .expect("send ingest");

    // Receives broadcast event AND ack frame
    let mut got_ack = false;
    for _ in 0..2 {
        if let Some(Ok(Message::Text(text))) = ws_stream.next().await {
            let parsed: serde_json::Value = serde_json::from_str(&text).expect("valid json");
            if parsed["type"] == "ack" && parsed["status"] == "ingested" {
                assert_eq!(parsed["stream_id"], "sensor-alpha");
                assert_eq!(parsed["event_type"], "TEMPERATURE_SPIKE");
                got_ack = true;
                break;
            }
        }
    }
    assert!(got_ack, "expected ingest ACK frame");

    let _ = ws_stream.close(None).await;
    server_handle.abort();
}

#[tokio::test]
async fn test_websocket_payload_bounds_eliminates_ref_bug_052() {
    let (addr, server_handle) = spawn_test_server().await;
    let ws_url = format!("ws://{addr}/ws/cep");

    let (mut ws_stream, _) = tokio_tungstenite::connect_async(&ws_url)
        .await
        .expect("handshake should succeed");

    // Consume welcome frame
    let _ = ws_stream.next().await;

    // Send frame with excessively large string (> 4096 bytes)
    let giant_string = "A".repeat(5000);
    let malicious_req = serde_json::json!({
        "action": "ingest",
        "stream_id": "malicious-stream",
        "event_type": "OVERSIZED_EVENT",
        "payload": {
            "blob": giant_string
        }
    })
    .to_string();

    ws_stream
        .send(Message::Text(malicious_req.into()))
        .await
        .expect("send frame");

    let resp = ws_stream
        .next()
        .await
        .expect("stream item")
        .expect("valid frame");

    if let Message::Text(text) = resp {
        let parsed: serde_json::Value = serde_json::from_str(&text).expect("valid json");
        assert_eq!(parsed["type"], "error");
        let msg = parsed["message"].as_str().unwrap_or("");
        assert!(
            msg.contains("exceeds 4096 bytes"),
            "expected bounds rejection error, got: {msg}"
        );
    } else {
        panic!("expected error text frame, got {resp:?}");
    }

    let _ = ws_stream.close(None).await;
    server_handle.abort();
}
