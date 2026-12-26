// Copyright (c) 2026 the Sarita project authors

//! State manager for active rule sessions with WAL persistence and recovery replay.

#![allow(
    clippy::missing_panics_doc,
    clippy::missing_errors_doc,
    clippy::cast_possible_truncation
)]

use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use super::fact_bridge::facts_to_json_map;
use super::metrics::EngineMetricsCollector;
use super::recovery::reconstruct_session;
use super::session::{RuleSession, SessionStatus};
use crate::engine::{KnowledgeBase, RuleEngine};
use crate::error::StreamError;
use crate::model::FactValue;
use crate::server::wal::{FileSessionWALStorage, SessionSnapshot, SessionWALRecord};

/// Manages the lifecycle, persistence, and inference execution of active rule sessions.
pub struct SessionManager {
    sessions: RwLock<HashMap<String, Arc<RuleSession>>>,
    wal_storage: Option<Arc<FileSessionWALStorage>>,
    metrics: Option<Arc<EngineMetricsCollector>>,
}

impl SessionManager {
    /// Creates a new in-memory session manager.
    #[must_use]
    pub fn new() -> Self {
        Self {
            sessions: RwLock::new(HashMap::new()),
            wal_storage: None,
            metrics: None,
        }
    }

    /// Creates a session manager backed by WAL storage and metrics telemetry.
    #[must_use]
    pub fn with_wal_and_metrics(
        wal: Arc<FileSessionWALStorage>,
        metrics: Option<Arc<EngineMetricsCollector>>,
    ) -> Self {
        Self {
            sessions: RwLock::new(HashMap::new()),
            wal_storage: Some(wal),
            metrics,
        }
    }

    /// Creates a new stateful rule evaluation session.
    pub fn create_session(
        &self,
        ruleset_name: &str,
        initial_facts: Option<HashMap<String, FactValue>>,
    ) -> Arc<RuleSession> {
        let session_id = uuid_v4_simple();
        let session = Arc::new(RuleSession::new(
            session_id.clone(),
            ruleset_name.to_string(),
            initial_facts.clone(),
        ));

        self.sessions
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(session_id.clone(), Arc::clone(&session));

        if let Some(wal) = &self.wal_storage {
            let now = now_ms();
            let rec = SessionWALRecord::SessionCreated {
                session_id: session_id.clone(),
                ruleset_name: ruleset_name.to_string(),
                timestamp_ms: now,
            };
            let _ = wal.append(&rec, &session_id);
            if let Some(facts) = initial_facts.filter(|f| !f.is_empty()) {
                let rec = SessionWALRecord::FactsUpserted {
                    seq: session.next_seq(),
                    facts: facts_to_json_map(&facts),
                    timestamp_ms: now,
                };
                let _ = wal.append(&rec, &session_id);
            }
        }
        session
    }

    /// Retrieves an active session by ID, recovering from WAL if not cached in memory.
    pub fn get_session(&self, id: &str) -> Option<Arc<RuleSession>> {
        if let Some(s) = self
            .sessions
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
        {
            return Some(Arc::clone(s));
        }
        let wal = self.wal_storage.as_ref()?;
        let loaded = wal.load_session(id).ok()??;
        let session = Arc::new(reconstruct_session(loaded)?);
        self.sessions
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(id.to_string(), Arc::clone(&session));
        Some(session)
    }

    /// Adds or updates facts in the active session.
    pub fn add_facts(
        &self,
        id: &str,
        facts: HashMap<String, FactValue>,
    ) -> Result<(), StreamError> {
        let session = self
            .get_session(id)
            .ok_or_else(|| StreamError::EvaluationError(format!("Session '{id}' not found")))?;
        let json_facts = facts_to_json_map(&facts);
        session.insert_facts(facts);
        if let Some(wal) = &self.wal_storage {
            let rec = SessionWALRecord::FactsUpserted {
                seq: session.next_seq(),
                facts: json_facts,
                timestamp_ms: now_ms(),
            };
            let _ = wal.append(&rec, id);
            self.check_compaction(&session);
        }
        Ok(())
    }

    /// Retracts one or more fact keys from the active session.
    pub fn retract_facts(&self, id: &str, keys: &[String]) -> Result<(), StreamError> {
        let session = self
            .get_session(id)
            .ok_or_else(|| StreamError::EvaluationError(format!("Session '{id}' not found")))?;
        for key in keys {
            session.retract_fact(key);
            if let Some(wal) = &self.wal_storage {
                let rec = SessionWALRecord::FactRetracted {
                    seq: session.next_seq(),
                    key: key.clone(),
                    timestamp_ms: now_ms(),
                };
                let _ = wal.append(&rec, id);
            }
        }
        self.check_compaction(&session);
        Ok(())
    }

    /// Executes inference against the session context using the provided ruleset.
    pub fn execute_session(
        &self,
        id: &str,
        kb: &KnowledgeBase,
        max_cycle: Option<usize>,
    ) -> Result<(usize, f64), StreamError> {
        let session = self
            .get_session(id)
            .ok_or_else(|| StreamError::EvaluationError(format!("Session '{id}' not found")))?;
        session.set_status(SessionStatus::Running);
        let start = Instant::now();
        if let Some(wal) = &self.wal_storage {
            let rec = SessionWALRecord::ExecutionStarted {
                seq: session.next_seq(),
                timestamp_ms: now_ms(),
            };
            let _ = wal.append(&rec, id);
        }

        let engine = RuleEngine::new().with_max_cycles(max_cycle.unwrap_or(5000));
        let exec_res = session.with_context_mut(|ctx| engine.execute(kb, ctx));
        let duration_secs = start.elapsed().as_secs_f64();

        match exec_res {
            Ok(report) => {
                session.set_status(SessionStatus::Completed);
                if let Some(m) = &self.metrics {
                    m.record_execution(
                        session.ruleset_name(),
                        "stateful",
                        "success",
                        report.total_cycles,
                        duration_secs,
                    );
                }
                if let Some(wal) = &self.wal_storage {
                    let rec = SessionWALRecord::ExecutionCompleted {
                        seq: session.next_seq(),
                        resulting_facts: facts_to_json_map(&session.snapshot_facts()),
                        total_cycles: report.total_cycles,
                        duration_secs,
                        timestamp_ms: now_ms(),
                    };
                    let _ = wal.append(&rec, id);
                    self.check_compaction(&session);
                }
                Ok((report.total_cycles as usize, duration_secs))
            }
            Err(e) => {
                session.set_status(SessionStatus::Failed);
                if let Some(m) = &self.metrics {
                    m.record_execution(
                        session.ruleset_name(),
                        "stateful",
                        "failed",
                        0,
                        duration_secs,
                    );
                }
                Err(e)
            }
        }
    }

    fn check_compaction(&self, session: &RuleSession) {
        let Some(wal) = &self.wal_storage else { return };
        if !wal.should_compact(session.id()) {
            return;
        }
        let snapshot = SessionSnapshot {
            session_id: session.id().to_string(),
            ruleset_name: session.ruleset_name().to_string(),
            seq: session.seq(),
            status: format!("{:?}", session.status()).to_lowercase(),
            facts: facts_to_json_map(&session.snapshot_facts()),
            retracted_keys: session.all_retracted_keys(),
            created_at_ms: session.created_at_ms(),
            last_activity_at_ms: session.last_activity_at_ms(),
        };
        let _ = wal.compact(session.id(), &snapshot);
    }

    /// Terminates and removes a session from memory and persistent storage.
    pub fn remove_session(&self, id: &str) -> bool {
        let removed = self
            .sessions
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id)
            .is_some();
        if let Some(wal) = &self.wal_storage {
            let _ = wal.delete_session(id);
        }
        removed
    }

    /// Marks an active session as cancelled.
    pub fn cancel_session(&self, id: &str) -> bool {
        let Some(session) = self.get_session(id) else {
            return false;
        };
        session.set_status(SessionStatus::Cancelled);
        if let Some(wal) = &self.wal_storage {
            let rec = SessionWALRecord::ExecutionCancelled {
                seq: session.next_seq(),
                timestamp_ms: now_ms(),
            };
            let _ = wal.append(&rec, id);
        }
        true
    }

    /// Returns the count of active sessions.
    #[must_use]
    pub fn count(&self) -> usize {
        self.sessions
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }
}

impl Default for SessionManager {
    fn default() -> Self {
        Self::new()
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn uuid_v4_simple() -> String {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    format!("sess-{nanos:x}")
}
