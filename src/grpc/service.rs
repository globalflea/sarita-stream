// Copyright (c) 2026 the Sarita project authors

//! Implementation of the `sarita.stream.RuleEngineService` gRPC service.

#![allow(
    clippy::unused_async,
    clippy::unused_async_trait_impl,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::missing_errors_doc,
    clippy::wildcard_imports
)]

use crate::cep::{EventStream, StreamTriggerPolicy};
use crate::engine::RuleEngine;
use crate::grpc::codec::{GrpcStatus, GrpcStatusCode};
use crate::grpc::stream_ops::{handle_ingest_stream, handle_subscribe_stream_events};
use crate::grpc::types::*;
use crate::linter::RuleLinter;
use crate::model::data_context::DataContext;
use crate::server::state::cep_manager::CEPStreamManager;
use crate::server::state::metrics::EngineMetricsCollector;
use crate::server::state::repository::RulesetRepository;
use crate::server::state::session_manager::SessionManager;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::{RwLock, mpsc};

/// Asynchronous gRPC service provider coordinating rule execution, sessions, and streams.
#[derive(Clone)]
pub struct RuleEngineGrpcService {
    pub(crate) repository: Arc<RulesetRepository>,
    pub(crate) session_manager: Arc<SessionManager>,
    pub(crate) cep_manager: Arc<CEPStreamManager>,
    pub(crate) event_stream: Arc<RwLock<EventStream>>,
    pub(crate) metrics: Arc<EngineMetricsCollector>,
    pub(crate) linter: Arc<RuleLinter>,
}

impl Default for RuleEngineGrpcService {
    fn default() -> Self {
        Self::new(
            Arc::new(RulesetRepository::new()),
            Arc::new(SessionManager::new()),
            Arc::new(RwLock::new(EventStream::new(
                StreamTriggerPolicy::OnEveryEvent,
            ))),
            Arc::new(EngineMetricsCollector::new()),
        )
    }
}

impl RuleEngineGrpcService {
    /// Creates a new service instance with shared subsystem components.
    #[must_use]
    pub fn new(
        repository: Arc<RulesetRepository>,
        session_manager: Arc<SessionManager>,
        event_stream: Arc<RwLock<EventStream>>,
        metrics: Arc<EngineMetricsCollector>,
    ) -> Self {
        Self {
            repository,
            session_manager,
            cep_manager: Arc::new(CEPStreamManager::new()),
            event_stream,
            metrics,
            linter: Arc::new(RuleLinter::new()),
        }
    }

    /// Attaches a custom [`CEPStreamManager`] to this gRPC service.
    #[must_use]
    pub fn with_cep_manager(mut self, cep_manager: Arc<CEPStreamManager>) -> Self {
        self.cep_manager = cep_manager;
        self
    }

    /// Health check RPC.
    pub async fn check_health(&self, _req: HealthRequest) -> Result<HealthResponse, GrpcStatus> {
        Ok(HealthResponse {
            status: "ok".to_string(),
            version: "1.0.0".to_string(),
            active_rulesets: self.repository.count() as i32,
            active_sessions: self.session_manager.count() as i32,
        })
    }

    /// Ruleset registration RPC.
    pub async fn register_ruleset(
        &self,
        req: RegisterRulesetRequest,
    ) -> Result<RulesetSummary, GrpcStatus> {
        let version = if req.version.is_empty() {
            "1.0.0".to_string()
        } else {
            req.version
        };

        match self
            .repository
            .register_grl(&req.name, &req.source, &version)
        {
            Ok(kb) => Ok(RulesetSummary {
                name: req.name,
                version,
                rule_count: kb.rules().len() as i32,
                rule_names: kb.rules().iter().map(|r| r.name.clone()).collect(),
            }),
            Err(e) => Err(GrpcStatus::error(
                GrpcStatusCode::InvalidArgument,
                format!("Failed to parse ruleset: {e}"),
            )),
        }
    }

    /// List all registered rulesets RPC.
    pub async fn list_rulesets(
        &self,
        _req: ListRulesetsRequest,
    ) -> Result<ListRulesetsResponse, GrpcStatus> {
        let items = self.repository.list();
        let summaries = items
            .into_iter()
            .map(|item| RulesetSummary {
                name: item.name,
                version: item.version,
                rule_count: item.rule_count as i32,
                rule_names: item.rules,
            })
            .collect();
        Ok(ListRulesetsResponse {
            rulesets: summaries,
        })
    }

    /// Delete ruleset RPC.
    pub async fn delete_ruleset(
        &self,
        req: DeleteRulesetRequest,
    ) -> Result<ActionResponse, GrpcStatus> {
        let removed = self.repository.remove(&req.name);
        Ok(ActionResponse {
            success: removed,
            message: if removed {
                format!("Ruleset '{}' deleted", req.name)
            } else {
                format!("Ruleset '{}' not found", req.name)
            },
        })
    }

    /// Stateless rule execution RPC.
    pub async fn execute(&self, req: ExecuteRequest) -> Result<ExecuteResponse, GrpcStatus> {
        let kb = self.repository.get(&req.ruleset).ok_or_else(|| {
            GrpcStatus::error(
                GrpcStatusCode::NotFound,
                format!("Ruleset '{}' not found", req.ruleset),
            )
        })?;

        let mut context = DataContext::new();
        for (k, v) in proto_to_fact_map(&req.facts) {
            context.insert(k, v);
        }

        let max_cycles = if req.max_cycle > 0 {
            req.max_cycle as usize
        } else {
            5000
        };
        let engine = RuleEngine::new()
            .with_max_cycles(max_cycles)
            .with_tracing(req.tracing);

        let start = Instant::now();
        let report = if req.agenda_sequence.is_empty() {
            engine.execute(&kb, &mut context)
        } else {
            let seq: Vec<&str> = req.agenda_sequence.iter().map(String::as_str).collect();
            engine.execute_agenda(&kb, &mut context, &seq)
        };

        let duration_seconds = start.elapsed().as_secs_f64();
        self.metrics.record_execution(
            &req.ruleset,
            "stateless",
            if report.is_ok() { "success" } else { "failed" },
            report.as_ref().map_or(0, |r| r.total_cycles),
            duration_seconds,
        );
        match report {
            Ok(rep) => {
                let traces = rep
                    .traces
                    .into_iter()
                    .map(|t| RuleTraceProto {
                        cycle: t.cycle,
                        rule_name: t.rule_name,
                        rule_description: t.rule_description,
                    })
                    .collect();

                Ok(ExecuteResponse {
                    ruleset: req.ruleset,
                    facts: fact_map_to_proto(&context.all_facts()),
                    total_cycles: rep.total_cycles,
                    duration_seconds,
                    traces,
                })
            }
            Err(e) => Err(GrpcStatus::error(
                GrpcStatusCode::Internal,
                format!("Execution failed: {e}"),
            )),
        }
    }

    /// Batch execution RPC over multiple fact maps.
    pub async fn execute_batch(
        &self,
        req: BatchExecuteRequest,
    ) -> Result<BatchExecuteResponse, GrpcStatus> {
        let kb = self.repository.get(&req.ruleset).ok_or_else(|| {
            GrpcStatus::error(
                GrpcStatusCode::NotFound,
                format!("Ruleset '{}' not found", req.ruleset),
            )
        })?;

        let start = Instant::now();
        let mut results = Vec::with_capacity(req.items.len());

        for item_proto in req.items {
            let mut context = DataContext::new();
            for (k, v) in proto_to_fact_map(&item_proto) {
                context.insert(k, v);
            }
            let max_cycles = if req.max_cycle > 0 {
                req.max_cycle as usize
            } else {
                5000
            };
            let engine = RuleEngine::new().with_max_cycles(max_cycles);

            if req.agenda_sequence.is_empty() {
                let _ = engine.execute(&kb, &mut context);
            } else {
                let seq: Vec<&str> = req.agenda_sequence.iter().map(String::as_str).collect();
                let _ = engine.execute_agenda(&kb, &mut context, &seq);
            }
            results.push(fact_map_to_proto(&context.all_facts()));
        }

        let duration_seconds = start.elapsed().as_secs_f64();
        self.metrics
            .record_execution(&req.ruleset, "batch", "success", 0, duration_seconds);
        Ok(BatchExecuteResponse {
            ruleset: req.ruleset,
            total_items: results.len() as i32,
            duration_seconds,
            results,
        })
    }

    /// Ingest event stream bi-directional streaming initiator.
    pub async fn ingest_event_stream(
        &self,
        rx_req: mpsc::Receiver<IngestEventRequestProto>,
        tx_resp: mpsc::Sender<IngestEventResponseProto>,
    ) {
        handle_ingest_stream(Arc::clone(&self.event_stream), rx_req, tx_resp).await;
    }

    /// Server-streaming subscription to stream events.
    pub async fn subscribe_stream_events(
        &self,
        req: StreamSubscriptionRequest,
        tx_resp: mpsc::Sender<StreamEgressMessageProto>,
    ) {
        handle_subscribe_stream_events(req.stream_id, req.limit, tx_resp).await;
    }
}
