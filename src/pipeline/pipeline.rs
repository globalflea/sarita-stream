// Copyright (c) 2026 the Sarita project authors

//! Master pipeline orchestrator coordinating sources, in-flight topology DAG, and egress sinks.

use super::binding::{PipelineMetrics, PipelineSinkBinding, PipelineSourceBinding};
use super::schema::{DeadLetterPolicy, EventSchema};
use crate::cep::RuleEvent;
use crate::cep::topology::StreamTopology;
use crate::error::{Result, StreamError};
use crate::model::FactValue;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::SystemTime;
use tokio::task::JoinHandle;

/// Master orchestrator for In-Flight Streaming ETL pipelines.
pub struct StreamPipeline {
    topology: Arc<StreamTopology>,
    source_bindings: Vec<PipelineSourceBinding>,
    sink_bindings: Vec<PipelineSinkBinding>,
    metrics: Arc<Mutex<PipelineMetrics>>,
    is_running: Arc<AtomicBool>,
    has_failed: Arc<AtomicBool>,
    worker_handles: Vec<JoinHandle<()>>,
}

impl StreamPipeline {
    /// Creates a new [`StreamPipeline`] from validated components.
    #[must_use]
    pub fn new(
        topology: StreamTopology,
        source_bindings: Vec<PipelineSourceBinding>,
        sink_bindings: Vec<PipelineSinkBinding>,
    ) -> Self {
        Self {
            topology: Arc::new(topology),
            source_bindings,
            sink_bindings,
            metrics: Arc::new(Mutex::new(PipelineMetrics::default())),
            is_running: Arc::new(AtomicBool::new(false)),
            has_failed: Arc::new(AtomicBool::new(false)),
            worker_handles: Vec::new(),
        }
    }

    /// Returns a copy of the current pipeline execution metrics.
    #[must_use]
    pub fn metrics(&self) -> PipelineMetrics {
        self.metrics
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Returns `true` if the pipeline is actively running.
    #[must_use]
    pub fn is_running(&self) -> bool {
        self.is_running.load(Ordering::Acquire)
    }

    /// Returns `true` if the pipeline halted due to [`DeadLetterPolicy::FailPipeline`].
    #[must_use]
    pub fn is_failed(&self) -> bool {
        self.has_failed.load(Ordering::Acquire)
    }

    /// Starts the underlying topology, all ingress sources, and all egress sink workers.
    ///
    /// # Errors
    /// Returns [`crate::error::StreamError`] if the topology or any source fails to start.
    pub async fn start(&mut self) -> Result<()> {
        if self.is_running.swap(true, Ordering::AcqRel) {
            return Ok(());
        }
        self.has_failed.store(false, Ordering::Release);
        self.metrics
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .started_at = Some(SystemTime::UNIX_EPOCH);
        self.topology.start()?;

        let mut stage_bcast = HashMap::new();
        for b in &self.sink_bindings {
            stage_bcast
                .entry(b.source_stage.clone())
                .or_insert_with(|| {
                    let (tx, _) = tokio::sync::broadcast::channel::<RuleEvent>(1_000);
                    if let Some(stage_arc) = self.topology.stage(&b.source_stage) {
                        let tx_c = tx.clone();
                        stage_arc
                            .lock()
                            .unwrap_or_else(PoisonError::into_inner)
                            .set_on_event_ingested(move |ev| {
                                let _ = tx_c.send(ev.clone());
                            });
                    }
                    tx
                });
        }

        for b in &self.sink_bindings {
            if let Some(tx) = stage_bcast.get(&b.source_stage) {
                let (mut rx, sink, filter) = (tx.subscribe(), b.sink.clone(), b.filter.clone());
                let (running, metrics) = (self.is_running.clone(), self.metrics.clone());
                self.worker_handles.push(tokio::spawn(async move {
                    while running.load(Ordering::Acquire) {
                        match rx.recv().await {
                            Ok(ev) => {
                                if filter.as_ref().is_some_and(|f| !f(&ev)) {
                                    continue;
                                }
                                if sink.write(ev).await.is_ok() {
                                    metrics
                                        .lock()
                                        .unwrap_or_else(PoisonError::into_inner)
                                        .events_loaded += 1;
                                }
                            }
                            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {}
                            Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                        }
                    }
                }));
            }
        }

        for b in &mut self.source_bindings {
            let mut rx = b.source.start().await?;
            let (running, failed) = (self.is_running.clone(), self.has_failed.clone());
            let (topo, metrics) = (self.topology.clone(), self.metrics.clone());
            let (stage, schema, dlq) = (
                b.target_stage.clone(),
                b.schema.clone(),
                b.dead_letter_policy.clone(),
            );
            self.worker_handles.push(tokio::spawn(async move {
                while running.load(Ordering::Acquire) && !failed.load(Ordering::Acquire) {
                    if let Some(ev) = rx.recv().await {
                        let _ = Self::process_ingress(
                            &ev,
                            &stage,
                            schema.as_ref(),
                            &dlq,
                            &topo,
                            &metrics,
                            &running,
                            &failed,
                        );
                    } else {
                        break;
                    }
                }
            }));
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn process_ingress(
        event: &RuleEvent,
        target_stage: &str,
        schema: Option<&EventSchema>,
        dlq_policy: &DeadLetterPolicy,
        topology: &StreamTopology,
        metrics: &Mutex<PipelineMetrics>,
        is_running: &AtomicBool,
        has_failed: &AtomicBool,
    ) -> Result<()> {
        if has_failed.load(Ordering::Acquire) {
            return Err(StreamError::EvaluationError(
                "Pipeline halted due to DeadLetterPolicy::FailPipeline".into(),
            ));
        }
        if let Some(s) = schema {
            let res = s.validate(event);
            if !res.is_valid() {
                metrics
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .dead_letter_events_count += 1;
                match dlq_policy {
                    DeadLetterPolicy::Drop => return Ok(()),
                    DeadLetterPolicy::FailPipeline => {
                        has_failed.store(true, Ordering::Release);
                        is_running.store(false, Ordering::Release);
                        topology.stop();
                        return Err(StreamError::EvaluationError(format!(
                            "Pipeline halted on invalid event '{}': {:?}",
                            event.id(),
                            res.reasons()
                        )));
                    }
                    DeadLetterPolicy::RouteToDeadLetter { stage } => {
                        let mut dlq_payload = event.payload().clone();
                        let errs = res
                            .reasons()
                            .iter()
                            .cloned()
                            .map(FactValue::String)
                            .collect();
                        dlq_payload.insert("_dlq_errors".into(), FactValue::Array(errs));
                        dlq_payload.insert(
                            "_original_stream_id".into(),
                            FactValue::String(event.stream_id().into()),
                        );
                        let dlq_ev = RuleEvent::new(
                            format!("dlq-{}", event.id()),
                            "DLQ",
                            "DEAD_LETTER_EVENT",
                            event.timestamp(),
                            dlq_payload,
                        );
                        let _ = topology.ingest(&dlq_ev, stage);
                        return Ok(());
                    }
                }
            }
        }
        match topology.ingest(event, target_stage) {
            Ok(()) => {
                metrics
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .events_ingested += 1;
                Ok(())
            }
            Err(err) => {
                if *dlq_policy == DeadLetterPolicy::FailPipeline {
                    metrics
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .dead_letter_events_count += 1;
                    has_failed.store(true, Ordering::Release);
                    is_running.store(false, Ordering::Release);
                    topology.stop();
                }
                Err(err)
            }
        }
    }

    /// Validates an event against the given schema and dead-letter policy before ingesting into `stage`.
    ///
    /// # Errors
    /// Returns [`crate::error::StreamError`] if [`DeadLetterPolicy::FailPipeline`] triggers or ingestion fails.
    pub fn process_checked(
        &self,
        event: &RuleEvent,
        stage: &str,
        schema: Option<&EventSchema>,
        dlq_policy: &DeadLetterPolicy,
    ) -> Result<()> {
        Self::process_ingress(
            event,
            stage,
            schema,
            dlq_policy,
            &self.topology,
            &self.metrics,
            &self.is_running,
            &self.has_failed,
        )
    }

    /// Ingests an event directly into a designated topology stage.
    ///
    /// # Errors
    /// Returns [`crate::error::StreamError`] if ingestion fails or if the pipeline has failed.
    pub fn ingest(&self, event: &RuleEvent, stage: &str) -> Result<()> {
        if let Some(b) = self
            .source_bindings
            .iter()
            .find(|b| b.target_stage == stage)
        {
            return self.process_checked(event, stage, b.schema.as_ref(), &b.dead_letter_policy);
        }
        self.process_checked(event, stage, None, &DeadLetterPolicy::Drop)
    }

    /// Flushes all registered egress sinks.
    ///
    /// # Errors
    /// Returns [`crate::error::StreamError`] if flushing any sink fails.
    pub async fn flush(&self) -> Result<()> {
        for b in &self.sink_bindings {
            b.sink.flush().await?;
        }
        Ok(())
    }

    /// Gracefully stops all sources, drains topology, flushes and closes sinks.
    ///
    /// # Errors
    /// Returns [`crate::error::StreamError`] if closing fails.
    pub async fn stop(&mut self) -> Result<()> {
        if !self.is_running.swap(false, Ordering::AcqRel) {
            return Ok(());
        }
        for b in &mut self.source_bindings {
            let _ = b.source.stop().await;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        for b in &self.sink_bindings {
            let _ = b.sink.flush().await;
            let _ = b.sink.close().await;
        }
        self.topology.stop();
        for handle in self.worker_handles.drain(..) {
            handle.abort();
        }
        Ok(())
    }
}
