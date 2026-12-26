// Copyright (c) 2026 the Sarita project authors

//! Crash recovery logic reconstructing active rule sessions from snapshots and delta records.

use super::fact_bridge::json_map_to_facts;
use super::session::{RuleSession, SessionStatus};
use crate::server::wal::{SessionSnapshot, SessionWALRecord};

/// Reconstructs a [`RuleSession`] from a snapshot and subsequent mutation log records.
#[must_use]
pub fn reconstruct_session(
    data: (Option<SessionSnapshot>, Vec<SessionWALRecord>),
) -> Option<RuleSession> {
    let (snapshot, records) = data;
    let session = if let Some(snap) = snapshot {
        let status = match snap.status.as_str() {
            "running" => SessionStatus::Running,
            "completed" => SessionStatus::Completed,
            "failed" => SessionStatus::Failed,
            "cancelled" => SessionStatus::Cancelled,
            _ => SessionStatus::Idle,
        };
        RuleSession::from_snapshot(
            snap.session_id,
            snap.ruleset_name,
            snap.seq,
            status,
            json_map_to_facts(&snap.facts),
            &snap.retracted_keys,
            snap.created_at_ms,
            snap.last_activity_at_ms,
        )
    } else {
        let first = records.first()?;
        if let SessionWALRecord::SessionCreated {
            session_id,
            ruleset_name,
            timestamp_ms: _,
        } = first
        {
            let s = RuleSession::new(session_id.clone(), ruleset_name.clone(), None);
            s.set_seq(0);
            s
        } else {
            return None;
        }
    };

    // Replay remaining records
    for rec in records {
        if rec.sequence_number() <= session.seq() {
            continue;
        }
        match rec {
            SessionWALRecord::FactsUpserted { seq, facts, .. } => {
                session.set_seq(seq);
                session.insert_facts(json_map_to_facts(&facts));
            }
            SessionWALRecord::FactRetracted { seq, key, .. } => {
                session.set_seq(seq);
                session.retract_fact(&key);
            }
            SessionWALRecord::ExecutionStarted { seq, .. } => {
                session.set_seq(seq);
                session.set_status(SessionStatus::Running);
            }
            SessionWALRecord::ExecutionCompleted {
                seq,
                resulting_facts,
                ..
            } => {
                session.set_seq(seq);
                session.set_status(SessionStatus::Completed);
                session.insert_facts(json_map_to_facts(&resulting_facts));
            }
            SessionWALRecord::ExecutionCancelled { seq, .. } => {
                session.set_seq(seq);
                session.set_status(SessionStatus::Cancelled);
            }
            _ => {}
        }
    }

    Some(session)
}
