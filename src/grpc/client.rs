// Copyright (c) 2026 the Sarita project authors

//! Asynchronous gRPC client for interacting with the `RuleEngineService`.

#![allow(
    clippy::wildcard_imports,
    clippy::missing_errors_doc,
    clippy::doc_markdown
)]

use crate::grpc::codec::GrpcStatus;
use crate::grpc::service::RuleEngineGrpcService;
use crate::grpc::types::*;
use std::sync::Arc;
use tokio::sync::mpsc;

/// Embedded asynchronous gRPC client invoking the `RuleEngineService`.
#[derive(Clone)]
pub struct RuleEngineGrpcClient {
    service: Arc<RuleEngineGrpcService>,
}

impl RuleEngineGrpcClient {
    /// Creates a new client wrapping a service provider.
    #[must_use]
    pub fn new(service: Arc<RuleEngineGrpcService>) -> Self {
        Self { service }
    }

    /// Health check RPC call.
    pub async fn check_health(&self) -> Result<HealthResponse, GrpcStatus> {
        self.service.check_health(HealthRequest {}).await
    }

    /// Registers a new ruleset from GRL script.
    pub async fn register_ruleset(
        &self,
        name: impl Into<String>,
        source: impl Into<String>,
        version: impl Into<String>,
    ) -> Result<RulesetSummary, GrpcStatus> {
        self.service
            .register_ruleset(RegisterRulesetRequest {
                name: name.into(),
                source: source.into(),
                version: version.into(),
            })
            .await
    }

    /// Lists all registered rulesets.
    pub async fn list_rulesets(&self) -> Result<ListRulesetsResponse, GrpcStatus> {
        self.service.list_rulesets(ListRulesetsRequest {}).await
    }

    /// Deletes a ruleset by identifier.
    pub async fn delete_ruleset(
        &self,
        name: impl Into<String>,
    ) -> Result<ActionResponse, GrpcStatus> {
        self.service
            .delete_ruleset(DeleteRulesetRequest { name: name.into() })
            .await
    }

    /// Executes ruleset inference statelessly.
    pub async fn execute(&self, req: ExecuteRequest) -> Result<ExecuteResponse, GrpcStatus> {
        self.service.execute(req).await
    }

    /// Concurrently evaluates multiple fact items.
    pub async fn execute_batch(
        &self,
        req: BatchExecuteRequest,
    ) -> Result<BatchExecuteResponse, GrpcStatus> {
        self.service.execute_batch(req).await
    }

    /// Creates a new stateful session.
    pub async fn create_session(
        &self,
        req: CreateSessionRequest,
    ) -> Result<SessionInfoProto, GrpcStatus> {
        self.service.create_session(req).await
    }

    /// Fetches an existing session status.
    pub async fn get_session(
        &self,
        session_id: impl Into<String>,
    ) -> Result<SessionInfoProto, GrpcStatus> {
        self.service
            .get_session(GetSessionRequest {
                session_id: session_id.into(),
            })
            .await
    }

    /// Fetches all active facts in a session.
    pub async fn get_facts(
        &self,
        session_id: impl Into<String>,
    ) -> Result<SessionFactsProto, GrpcStatus> {
        self.service
            .get_facts(GetFactsRequest {
                session_id: session_id.into(),
            })
            .await
    }

    /// Upserts facts into an active session.
    pub async fn add_facts(&self, req: AddFactsRequest) -> Result<SessionFactsProto, GrpcStatus> {
        self.service.add_facts(req).await
    }

    /// Retracts fact keys from an active session.
    pub async fn retract_facts(
        &self,
        req: RetractFactsRequest,
    ) -> Result<SessionFactsProto, GrpcStatus> {
        self.service.retract_facts(req).await
    }

    /// Executes ruleset inference against an active session.
    pub async fn execute_session(
        &self,
        req: ExecuteSessionRequest,
    ) -> Result<ExecuteSessionResponse, GrpcStatus> {
        self.service.execute_session(req).await
    }

    /// Cancels an active session.
    pub async fn cancel_session(
        &self,
        session_id: impl Into<String>,
    ) -> Result<ActionResponse, GrpcStatus> {
        self.service
            .cancel_session(CancelSessionRequest {
                session_id: session_id.into(),
            })
            .await
    }

    /// Deletes/destroys an active session.
    pub async fn delete_session(
        &self,
        session_id: impl Into<String>,
    ) -> Result<ActionResponse, GrpcStatus> {
        self.service
            .delete_session(DeleteSessionRequest {
                session_id: session_id.into(),
            })
            .await
    }

    /// Creates or configures a named CEP stream.
    pub async fn create_cep_stream(
        &self,
        req: CreateCEPStreamRequest,
    ) -> Result<StreamStatItemProto, GrpcStatus> {
        self.service.create_cep_stream(req).await
    }

    /// Destroys a named CEP stream.
    pub async fn destroy_cep_stream(
        &self,
        stream_id: impl Into<String>,
    ) -> Result<ActionResponse, GrpcStatus> {
        self.service
            .destroy_cep_stream(DestroyCEPStreamRequest {
                stream_id: stream_id.into(),
            })
            .await
    }

    /// Clears a named CEP stream.
    pub async fn clear_stream(
        &self,
        stream_id: impl Into<String>,
    ) -> Result<ActionResponse, GrpcStatus> {
        self.service
            .clear_stream(ClearStreamRequest {
                stream_id: stream_id.into(),
            })
            .await
    }

    /// Emits/ingests a unary CEP event.
    pub async fn emit_event(&self, req: EmitEventRequest) -> Result<EmitEventResponse, GrpcStatus> {
        self.service.emit_event(req).await
    }

    /// Queries the snapshot state of a specific CEP window.
    pub async fn get_cep_window_state(
        &self,
        stream_id: impl Into<String>,
        window_name: impl Into<String>,
    ) -> Result<WindowSnapshotProto, GrpcStatus> {
        self.service
            .get_cep_window_state(GetCEPWindowStateRequest {
                stream_id: stream_id.into(),
                window_name: window_name.into(),
            })
            .await
    }

    /// Queries telemetry statistics for CEP streams.
    pub async fn get_stream_stats(
        &self,
        stream_id: impl Into<String>,
    ) -> Result<StreamStatsResponse, GrpcStatus> {
        self.service
            .get_stream_stats(StreamStatsRequest {
                stream_id: stream_id.into(),
            })
            .await
    }

    /// Evaluates a spatial predicate or geodesic query.
    pub async fn evaluate_spatial_predicate(
        &self,
        req: EvaluateSpatialPredicateRequest,
    ) -> Result<EvaluateSpatialPredicateResponse, GrpcStatus> {
        self.service.evaluate_spatial_predicate(req).await
    }

    /// Static rule AST analysis and linting.
    pub async fn lint_ruleset(
        &self,
        source: impl Into<String>,
    ) -> Result<LintRulesetResponse, GrpcStatus> {
        self.service
            .lint_ruleset(LintRulesetRequest {
                source: source.into(),
            })
            .await
    }

    /// Compiles a CSV decision table into a registered ruleset.
    pub async fn compile_decision_table(
        &self,
        name: impl Into<String>,
        csv_content: impl Into<String>,
        version: impl Into<String>,
    ) -> Result<RulesetSummary, GrpcStatus> {
        self.service
            .compile_decision_table(CompileDecisionTableRequest {
                name: name.into(),
                csv_content: csv_content.into(),
                version: version.into(),
            })
            .await
    }

    /// Bi-directional CEP event ingestion streaming.
    pub async fn ingest_event_stream(
        &self,
        rx_req: mpsc::Receiver<IngestEventRequestProto>,
        tx_resp: mpsc::Sender<IngestEventResponseProto>,
    ) {
        self.service.ingest_event_stream(rx_req, tx_resp).await;
    }

    /// Server-streaming subscription to stream egress events.
    pub async fn subscribe_stream_events(
        &self,
        stream_id: impl Into<String>,
        limit: i32,
        tx_resp: mpsc::Sender<StreamEgressMessageProto>,
    ) {
        self.service
            .subscribe_stream_events(
                StreamSubscriptionRequest {
                    stream_id: stream_id.into(),
                    limit,
                },
                tx_resp,
            )
            .await;
    }
}
