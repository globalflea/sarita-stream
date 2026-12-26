// Copyright (c) 2026 the Sarita project authors

//! Stateful session lifecycle and tooling RPC extensions for [`RuleEngineGrpcService`].

#![allow(
    clippy::unused_async,
    clippy::unused_async_trait_impl,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::missing_errors_doc,
    clippy::wildcard_imports
)]

use crate::decision_table::{DecisionTableCompiler, DecisionTableConfiguration};
use crate::engine::RuleEngine;
use crate::grpc::codec::{GrpcStatus, GrpcStatusCode};
use crate::grpc::service::RuleEngineGrpcService;
use crate::grpc::types::*;
use crate::server::state::SessionStatus;
use std::time::Instant;

impl RuleEngineGrpcService {
    /// Session lifecycle: create session.
    pub async fn create_session(
        &self,
        req: CreateSessionRequest,
    ) -> Result<SessionInfoProto, GrpcStatus> {
        let facts = proto_to_fact_map(&req.initial_facts);
        let session = self
            .session_manager
            .create_session(&req.ruleset, Some(facts));
        Ok(SessionInfoProto {
            session_id: session.id().to_string(),
            ruleset: session.ruleset_name().to_string(),
            status: session.status().to_string(),
            fact_count: session.snapshot_facts().len() as i32,
        })
    }

    /// Session lifecycle: get session.
    pub async fn get_session(
        &self,
        req: GetSessionRequest,
    ) -> Result<SessionInfoProto, GrpcStatus> {
        let session = self
            .session_manager
            .get_session(&req.session_id)
            .ok_or_else(|| {
                GrpcStatus::error(
                    GrpcStatusCode::NotFound,
                    format!("Session '{}' not found", req.session_id),
                )
            })?;

        Ok(SessionInfoProto {
            session_id: session.id().to_string(),
            ruleset: session.ruleset_name().to_string(),
            status: session.status().to_string(),
            fact_count: session.snapshot_facts().len() as i32,
        })
    }

    /// Session lifecycle: get session facts (`GetFacts` / `GetSessionFacts`).
    pub async fn get_facts(&self, req: GetFactsRequest) -> Result<SessionFactsProto, GrpcStatus> {
        let session = self
            .session_manager
            .get_session(&req.session_id)
            .ok_or_else(|| {
                GrpcStatus::error(
                    GrpcStatusCode::NotFound,
                    format!("Session '{}' not found", req.session_id),
                )
            })?;

        Ok(SessionFactsProto {
            session_id: session.id().to_string(),
            facts: fact_map_to_proto(&session.snapshot_facts()),
            retracted_keys: session.all_retracted_keys(),
        })
    }

    /// Alias for [`Self::get_facts`].
    pub async fn get_session_facts(
        &self,
        req: GetSessionFactsRequest,
    ) -> Result<SessionFactsProto, GrpcStatus> {
        self.get_facts(req).await
    }

    /// Session lifecycle: add/upsert session facts (`AddFacts` / `SetSessionFacts`).
    pub async fn add_facts(&self, req: AddFactsRequest) -> Result<SessionFactsProto, GrpcStatus> {
        let facts = proto_to_fact_map(&req.facts);
        self.session_manager
            .add_facts(&req.session_id, facts)
            .map_err(|e| GrpcStatus::error(GrpcStatusCode::NotFound, e.to_string()))?;
        self.get_facts(GetFactsRequest {
            session_id: req.session_id,
        })
        .await
    }

    /// Alias for [`Self::add_facts`].
    pub async fn set_session_facts(
        &self,
        req: SetSessionFactsRequest,
    ) -> Result<SessionFactsProto, GrpcStatus> {
        self.add_facts(req).await
    }

    /// Session lifecycle: retract facts from an active session (`RetractFacts`).
    pub async fn retract_facts(
        &self,
        req: RetractFactsRequest,
    ) -> Result<SessionFactsProto, GrpcStatus> {
        self.session_manager
            .retract_facts(&req.session_id, &req.keys)
            .map_err(|e| GrpcStatus::error(GrpcStatusCode::NotFound, e.to_string()))?;
        self.get_facts(GetFactsRequest {
            session_id: req.session_id,
        })
        .await
    }

    /// Session lifecycle: execute inference against an active session (`ExecuteSession`).
    pub async fn execute_session(
        &self,
        req: ExecuteSessionRequest,
    ) -> Result<ExecuteSessionResponse, GrpcStatus> {
        let session = self
            .session_manager
            .get_session(&req.session_id)
            .ok_or_else(|| {
                GrpcStatus::error(
                    GrpcStatusCode::NotFound,
                    format!("Session '{}' not found", req.session_id),
                )
            })?;
        let kb = self.repository.get(session.ruleset_name()).ok_or_else(|| {
            GrpcStatus::error(
                GrpcStatusCode::NotFound,
                format!("Ruleset '{}' not found", session.ruleset_name()),
            )
        })?;

        let max_cycles = if req.max_cycle > 0 {
            req.max_cycle as usize
        } else {
            5000
        };
        let engine = RuleEngine::new()
            .with_max_cycles(max_cycles)
            .with_tracing(req.tracing);

        session.set_status(SessionStatus::Running);
        let start = Instant::now();
        let exec_res = session.with_context_mut(|ctx| {
            if req.agenda_sequence.is_empty() {
                engine.execute(&kb, ctx)
            } else {
                let seq: Vec<&str> = req.agenda_sequence.iter().map(String::as_str).collect();
                engine.execute_agenda(&kb, ctx, &seq)
            }
        });
        let duration_seconds = start.elapsed().as_secs_f64();

        match exec_res {
            Ok(rep) => {
                session.set_status(SessionStatus::Completed);
                let traces = rep
                    .traces
                    .into_iter()
                    .map(|t| RuleTraceProto {
                        cycle: t.cycle,
                        rule_name: t.rule_name,
                        rule_description: t.rule_description,
                    })
                    .collect();
                Ok(ExecuteSessionResponse {
                    session_id: session.id().to_string(),
                    status: session.status().to_string(),
                    facts: fact_map_to_proto(&session.snapshot_facts()),
                    total_cycles: rep.total_cycles,
                    duration_seconds,
                    traces,
                })
            }
            Err(e) => {
                session.set_status(SessionStatus::Failed);
                Err(GrpcStatus::error(
                    GrpcStatusCode::Internal,
                    format!("Session execution failed: {e}"),
                ))
            }
        }
    }

    /// Session lifecycle: cancel an active session (`CancelSession`).
    pub async fn cancel_session(
        &self,
        req: CancelSessionRequest,
    ) -> Result<ActionResponse, GrpcStatus> {
        let cancelled = self.session_manager.cancel_session(&req.session_id);
        Ok(ActionResponse {
            success: cancelled,
            message: if cancelled {
                format!("Session '{}' cancelled", req.session_id)
            } else {
                format!("Session '{}' not found", req.session_id)
            },
        })
    }

    /// Session lifecycle: delete/destroy a session (`DeleteSession` / `DestroySession`).
    pub async fn delete_session(
        &self,
        req: DeleteSessionRequest,
    ) -> Result<ActionResponse, GrpcStatus> {
        let removed = self.session_manager.remove_session(&req.session_id);
        Ok(ActionResponse {
            success: removed,
            message: if removed {
                format!("Session '{}' deleted", req.session_id)
            } else {
                format!("Session '{}' not found", req.session_id)
            },
        })
    }

    /// Alias for [`Self::delete_session`].
    pub async fn destroy_session(
        &self,
        req: DestroySessionRequest,
    ) -> Result<ActionResponse, GrpcStatus> {
        self.delete_session(req).await
    }

    /// Rule tooling: static AST linting.
    pub async fn lint_ruleset(
        &self,
        req: LintRulesetRequest,
    ) -> Result<LintRulesetResponse, GrpcStatus> {
        let report = self.linter.lint_source(&req.source);
        let is_valid = !report.has_errors();
        let formatted_description = report.to_string();
        let diagnostics = report
            .issues
            .into_iter()
            .map(|issue| LintDiagnosticProto {
                severity: format!("{:?}", issue.severity),
                message: issue.message,
                line: issue.line.map_or(0, |l| l as i32),
                column: issue.column.map_or(0, |c| c as i32),
                rule_name: issue.rule_name.unwrap_or_default(),
            })
            .collect();

        Ok(LintRulesetResponse {
            is_valid,
            diagnostics,
            formatted_description,
        })
    }

    /// Rule tooling: compile CSV decision table into ruleset.
    pub async fn compile_decision_table(
        &self,
        req: CompileDecisionTableRequest,
    ) -> Result<RulesetSummary, GrpcStatus> {
        let config = DecisionTableConfiguration::new().with_table_name(&req.name);
        match DecisionTableCompiler::compile_csv_to_grl(&req.csv_content, &config) {
            Ok(grl) => {
                let reg_req = RegisterRulesetRequest {
                    name: req.name,
                    source: grl,
                    version: req.version,
                };
                self.register_ruleset(reg_req).await
            }
            Err(e) => Err(GrpcStatus::error(
                GrpcStatusCode::InvalidArgument,
                format!("Failed to compile decision table: {e}"),
            )),
        }
    }
}
