// Copyright (c) 2026 the Sarita project authors

//! Line-delimited JSON (`NDJSON` / RFC 8259) file sources and sinks.

use super::sink::{BoxFuture, StreamSink};
use super::source::StreamSource;
use crate::cep::RuleEvent;
use crate::error::{Result, StreamError};
use crate::server::state::fact_bridge;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::SystemTime;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};
use tokio::sync::mpsc;

/// A streaming source that reads line-delimited JSON (`NDJSON` / RFC 8259) records from a local file.
///
/// Streams records asynchronously line-by-line with $O(1)$ memory.
pub struct JsonLineFileSource {
    source_id: String,
    file_path: PathBuf,
    stream_id: String,
    event_type: String,
    is_running: Arc<AtomicBool>,
}

impl JsonLineFileSource {
    /// Creates a new NDJSON line streaming source.
    pub fn new(
        source_id: impl Into<String>,
        path: impl AsRef<Path>,
        stream_id: impl Into<String>,
        event_type: impl Into<String>,
    ) -> Self {
        Self {
            source_id: source_id.into(),
            file_path: path.as_ref().to_path_buf(),
            stream_id: stream_id.into(),
            event_type: event_type.into(),
            is_running: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl StreamSource for JsonLineFileSource {
    fn source_id(&self) -> &str {
        &self.source_id
    }

    fn start(&mut self) -> BoxFuture<'_, Result<mpsc::Receiver<RuleEvent>>> {
        Box::pin(async move {
            let file = tokio::fs::File::open(&self.file_path).await.map_err(|e| {
                StreamError::EvaluationError(format!("Failed to open NDJSON file: {e}"))
            })?;

            let (tx, rx) = mpsc::channel(1_000);
            let is_running = self.is_running.clone();
            is_running.store(true, Ordering::Release);

            let stream_id = self.stream_id.clone();
            let event_type = self.event_type.clone();

            tokio::spawn(async move {
                let reader = tokio::io::BufReader::new(file);
                let mut lines = reader.lines();
                let mut counter: usize = 0;

                while is_running.load(Ordering::Acquire) {
                    match lines.next_line().await {
                        Ok(Some(line)) => {
                            let trimmed = line.trim();
                            if trimmed.is_empty() {
                                continue;
                            }
                            if let Ok(serde_json::Value::Object(map)) =
                                serde_json::from_str::<serde_json::Value>(trimmed)
                            {
                                let mut payload = HashMap::with_capacity(map.len());
                                for (k, v) in map {
                                    payload.insert(k, fact_bridge::json_to_fact_value(&v));
                                }
                                counter += 1;
                                let ts = payload
                                    .get("timestamp")
                                    .or_else(|| payload.get("Timestamp"))
                                    .and_then(crate::model::FactValue::as_f64)
                                    .filter(|secs| *secs >= 0.0 && secs.is_finite())
                                    .map_or_else(
                                        || {
                                            SystemTime::UNIX_EPOCH
                                                + std::time::Duration::from_secs(counter as u64)
                                        },
                                        |secs| {
                                            SystemTime::UNIX_EPOCH
                                                + std::time::Duration::from_secs_f64(secs)
                                        },
                                    );
                                let event = RuleEvent::new(
                                    format!("{stream_id}-{counter}"),
                                    stream_id.clone(),
                                    event_type.clone(),
                                    ts,
                                    payload,
                                );
                                if tx.send(event).await.is_err() {
                                    break;
                                }
                            }
                        }
                        _ => break,
                    }
                }
            });

            Ok(rx)
        })
    }

    fn stop(&mut self) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            self.is_running.store(false, Ordering::Release);
            Ok(())
        })
    }
}

/// A streaming sink that serializes events into line-delimited JSON (`NDJSON` / RFC 8259) and appends to a local file.
pub struct JsonLineFileSink {
    sink_id: String,
    file_path: PathBuf,
    writer: Arc<tokio::sync::Mutex<Option<tokio::io::BufWriter<tokio::fs::File>>>>,
    written_count: Arc<AtomicUsize>,
}

impl JsonLineFileSink {
    /// Creates a new NDJSON file sink targeting the specified file path.
    pub fn new(sink_id: impl Into<String>, path: impl AsRef<Path>) -> Self {
        Self {
            sink_id: sink_id.into(),
            file_path: path.as_ref().to_path_buf(),
            writer: Arc::new(tokio::sync::Mutex::new(None)),
            written_count: Arc::new(AtomicUsize::new(0)),
        }
    }

    /// Number of lines successfully written to the file.
    #[must_use]
    pub fn written_count(&self) -> usize {
        self.written_count.load(Ordering::Acquire)
    }

    async fn get_or_open_writer(
        &self,
    ) -> Result<tokio::sync::MutexGuard<'_, Option<tokio::io::BufWriter<tokio::fs::File>>>> {
        let mut guard = self.writer.lock().await;
        if guard.is_none() {
            if let Some(parent) = self.file_path.parent() {
                tokio::fs::create_dir_all(parent).await.map_err(|e| {
                    StreamError::EvaluationError(format!("Failed to create parent dir: {e}"))
                })?;
            }
            let file = tokio::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(&self.file_path)
                .await
                .map_err(|e| {
                    StreamError::EvaluationError(format!("Failed to open sink file: {e}"))
                })?;
            *guard = Some(tokio::io::BufWriter::new(file));
        }
        Ok(guard)
    }
}

impl StreamSink for JsonLineFileSink {
    fn sink_id(&self) -> &str {
        &self.sink_id
    }

    fn write_batch<'a>(&'a self, events: &'a [RuleEvent]) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            if events.is_empty() {
                return Ok(());
            }
            let mut guard = self.get_or_open_writer().await?;
            let writer = guard
                .as_mut()
                .ok_or_else(|| StreamError::EvaluationError("Writer closed".into()))?;

            for event in events {
                let json_val = fact_bridge::fact_value_to_json(&event.to_fact_value());
                let json_str = serde_json::to_string(&json_val).map_err(|e| {
                    StreamError::EvaluationError(format!("JSON serialization failed: {e}"))
                })?;
                writer
                    .write_all(json_str.as_bytes())
                    .await
                    .map_err(|e| StreamError::EvaluationError(format!("Write failed: {e}")))?;
                writer.write_all(b"\n").await.map_err(|e| {
                    StreamError::EvaluationError(format!("Write newline failed: {e}"))
                })?;
                self.written_count.fetch_add(1, Ordering::Relaxed);
            }
            Ok(())
        })
    }

    fn flush(&self) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            let mut guard = self.writer.lock().await;
            if let Some(writer) = guard.as_mut() {
                writer
                    .flush()
                    .await
                    .map_err(|e| StreamError::EvaluationError(format!("Flush failed: {e}")))?;
            }
            Ok(())
        })
    }

    fn close(&self) -> BoxFuture<'_, Result<()>> {
        Box::pin(async move {
            self.flush().await?;
            let mut guard = self.writer.lock().await;
            *guard = None;
            Ok(())
        })
    }
}
