// Copyright (c) 2026 the Sarita project authors

//! Stateful session management, fact manipulation, and session inference route handlers.

#![allow(clippy::missing_errors_doc, clippy::missing_panics_doc)]

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;

use crate::server::app::AppState;
use crate::server::dto::{
    ActionStatusResponse, AddFactsRequest, CreateSessionRequest, ErrorResponse,
    ExecuteRulesetRequest, ExecuteRulesetResponse, RetractFactsRequest, SessionFactsResponse,
    SessionInfoResponse,
};
use crate::server::state::{facts_to_json_map, json_map_to_facts};

/// `POST /api/v1/sessions`
pub async fn create_session(
    State(state): State<AppState>,
    Json(req): Json<CreateSessionRequest>,
) -> Result<Json<SessionInfoResponse>, (StatusCode, Json<ErrorResponse>)> {
    if state.repository.get(&req.ruleset).is_none() {
        return Err((
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("Ruleset '{}' not found", req.ruleset),
                reason: None,
            }),
        ));
    }

    let initial = req.initial_facts.as_ref().map(json_map_to_facts);
    let session = state.session_manager.create_session(&req.ruleset, initial);

    Ok(Json(SessionInfoResponse {
        session_id: session.id().to_string(),
        ruleset: session.ruleset_name().to_string(),
        status: format!("{:?}", session.status()).to_lowercase(),
        fact_count: session.snapshot_facts().len(),
        created_at_ms: session.created_at_ms(),
        last_activity_at_ms: session.last_activity_at_ms(),
    }))
}

/// `GET /api/v1/sessions/:id`
pub async fn get_session(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<SessionInfoResponse>, (StatusCode, Json<ErrorResponse>)> {
    let session = state.session_manager.get_session(&id).ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("Session '{id}' was not found"),
                reason: None,
            }),
        )
    })?;

    Ok(Json(SessionInfoResponse {
        session_id: session.id().to_string(),
        ruleset: session.ruleset_name().to_string(),
        status: format!("{:?}", session.status()).to_lowercase(),
        fact_count: session.snapshot_facts().len(),
        created_at_ms: session.created_at_ms(),
        last_activity_at_ms: session.last_activity_at_ms(),
    }))
}

/// `GET /api/v1/sessions/:id/facts`
pub async fn get_session_facts(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<SessionFactsResponse>, (StatusCode, Json<ErrorResponse>)> {
    let session = state.session_manager.get_session(&id).ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("Session '{id}' was not found"),
                reason: None,
            }),
        )
    })?;

    let facts = session.snapshot_facts();
    Ok(Json(SessionFactsResponse {
        session_id: id,
        facts: facts_to_json_map(&facts),
        retracted_keys: session.all_retracted_keys(),
    }))
}

/// `POST /api/v1/sessions/:id/facts`
pub async fn add_session_facts(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<AddFactsRequest>,
) -> Result<Json<SessionFactsResponse>, (StatusCode, Json<ErrorResponse>)> {
    let internal_facts = json_map_to_facts(&req.facts);
    if let Err(e) = state.session_manager.add_facts(&id, internal_facts) {
        return Err((
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("Failed to add facts to session '{id}'"),
                reason: Some(e.to_string()),
            }),
        ));
    }

    let session = state.session_manager.get_session(&id).ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("Session '{id}' was not found"),
                reason: None,
            }),
        )
    })?;
    let facts = session.snapshot_facts();
    Ok(Json(SessionFactsResponse {
        session_id: id,
        facts: facts_to_json_map(&facts),
        retracted_keys: session.all_retracted_keys(),
    }))
}

/// `DELETE /api/v1/sessions/:id/facts/:key`
pub async fn retract_session_fact(
    State(state): State<AppState>,
    Path((id, key)): Path<(String, String)>,
) -> Result<Json<SessionFactsResponse>, (StatusCode, Json<ErrorResponse>)> {
    if let Err(e) = state.session_manager.retract_facts(&id, &[key]) {
        return Err((
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("Failed to retract fact from session '{id}'"),
                reason: Some(e.to_string()),
            }),
        ));
    }

    let session = state.session_manager.get_session(&id).ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("Session '{id}' was not found"),
                reason: None,
            }),
        )
    })?;
    let facts = session.snapshot_facts();
    Ok(Json(SessionFactsResponse {
        session_id: id,
        facts: facts_to_json_map(&facts),
        retracted_keys: session.all_retracted_keys(),
    }))
}

/// `POST /api/v1/sessions/:id/retract`
pub async fn retract_session_facts_batch(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<RetractFactsRequest>,
) -> Result<Json<SessionFactsResponse>, (StatusCode, Json<ErrorResponse>)> {
    if let Err(e) = state.session_manager.retract_facts(&id, &req.keys) {
        return Err((
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("Failed to retract facts from session '{id}'"),
                reason: Some(e.to_string()),
            }),
        ));
    }

    let session = state.session_manager.get_session(&id).ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("Session '{id}' was not found"),
                reason: None,
            }),
        )
    })?;
    let facts = session.snapshot_facts();
    Ok(Json(SessionFactsResponse {
        session_id: id,
        facts: facts_to_json_map(&facts),
        retracted_keys: session.all_retracted_keys(),
    }))
}

/// `POST /api/v1/sessions/:id/execute`
pub async fn execute_session(
    State(state): State<AppState>,
    Path(id): Path<String>,
    Json(req): Json<ExecuteRulesetRequest>,
) -> Result<Json<ExecuteRulesetResponse>, (StatusCode, Json<ErrorResponse>)> {
    let session = state.session_manager.get_session(&id).ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("Session '{id}' was not found"),
                reason: None,
            }),
        )
    })?;

    let ruleset_name = session.ruleset_name().to_string();
    let kb = state.repository.get(&ruleset_name).ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("Bound ruleset '{ruleset_name}' was not found"),
                reason: None,
            }),
        )
    })?;

    if !req.facts.is_empty() {
        let _ = state
            .session_manager
            .add_facts(&id, json_map_to_facts(&req.facts));
    }

    match state
        .session_manager
        .execute_session(&id, &kb, req.max_cycle)
    {
        Ok((cycles, duration_seconds)) => {
            let facts = session.snapshot_facts();
            Ok(Json(ExecuteRulesetResponse {
                ruleset: ruleset_name,
                facts: facts_to_json_map(&facts),
                total_cycles: cycles,
                duration_seconds,
            }))
        }
        Err(e) => Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(ErrorResponse {
                error: "Session evaluation failed".to_string(),
                reason: Some(e.to_string()),
            }),
        )),
    }
}

/// `DELETE /api/v1/sessions/:id`
pub async fn delete_session(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<ActionStatusResponse>, (StatusCode, Json<ErrorResponse>)> {
    if state.session_manager.remove_session(&id) {
        Ok(Json(ActionStatusResponse {
            success: true,
            message: format!("Session '{id}' terminated successfully"),
        }))
    } else {
        Err((
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("Session '{id}' was not found"),
                reason: None,
            }),
        ))
    }
}
