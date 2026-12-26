// Copyright (c) 2026 the Sarita project authors

//! Ruleset registry management and introspection route handlers.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;

use crate::decision_table::DecisionTableHitPolicy;
use crate::server::app::AppState;
use crate::server::dto::{
    ActionStatusResponse, DecisionTableUploadRequest, ErrorResponse, FunctionsListResponse,
    RegisterRulesetRequest, RulesetDetailResponse,
};
use crate::server::state::{RuleDetail, RulesetSummary};

/// `GET /api/v1/rulesets`
pub async fn list_rulesets(State(state): State<AppState>) -> Json<Vec<RulesetSummary>> {
    Json(state.repository.list())
}

/// `POST /api/v1/rulesets`
///
/// # Errors
/// Returns an HTTP error status code and error payload if the ruleset is invalid or compilation fails.
pub async fn register_ruleset(
    State(state): State<AppState>,
    Json(req): Json<RegisterRulesetRequest>,
) -> Result<Json<RulesetSummary>, (StatusCode, Json<ErrorResponse>)> {
    if req.name.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: "Ruleset name must not be empty".to_string(),
                reason: None,
            }),
        ));
    }

    let version = req.version.unwrap_or_else(|| "1.0.0".to_string());
    match state.repository.register_grl(&req.name, &req.grl, &version) {
        Ok(kb) => Ok(Json(RulesetSummary {
            name: req.name,
            version,
            rule_count: kb.rules().len(),
            rules: kb.rules().iter().map(|r| r.name.clone()).collect(),
        })),
        Err(e) => Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: "Failed to compile GRL ruleset".to_string(),
                reason: Some(e.to_string()),
            }),
        )),
    }
}

/// `GET /api/v1/rulesets/:name`
///
/// # Errors
/// Returns an HTTP error status code and error payload if the ruleset is not found.
pub async fn get_ruleset(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> Result<Json<RulesetDetailResponse>, (StatusCode, Json<ErrorResponse>)> {
    let kb = state.repository.get(&name).ok_or_else(|| {
        (
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("Ruleset '{name}' was not found"),
                reason: None,
            }),
        )
    })?;

    let rules = kb
        .rules()
        .iter()
        .map(|r| RuleDetail {
            name: r.name.clone(),
            description: r.description.clone(),
            salience: i64::from(r.salience),
            agenda_group: Some(r.agenda_group.clone()),
        })
        .collect();

    let version = state
        .repository
        .get_version(&name)
        .unwrap_or_else(|| "1.0.0".to_string());

    Ok(Json(RulesetDetailResponse {
        name,
        version,
        rule_count: kb.rules().len(),
        rules,
    }))
}

/// `POST /api/v1/rulesets/:name/decision-table`
///
/// # Errors
/// Returns an HTTP error status code and error payload if the decision table fails compilation.
pub async fn register_decision_table(
    State(state): State<AppState>,
    Path(name): Path<String>,
    Json(req): Json<DecisionTableUploadRequest>,
) -> Result<Json<RulesetSummary>, (StatusCode, Json<ErrorResponse>)> {
    let hit_policy = req.hit_policy.as_deref().map(|hp| {
        if hp.eq_ignore_ascii_case("firstmatch") {
            DecisionTableHitPolicy::FirstMatch
        } else {
            DecisionTableHitPolicy::RuleOrder
        }
    });

    match state.repository.register_decision_table(
        &name,
        &req.csv,
        req.default_salience,
        req.default_agenda_group,
        hit_policy,
    ) {
        Ok(kb) => Ok(Json(RulesetSummary {
            name,
            version: "1.0.0".to_string(),
            rule_count: kb.rules().len(),
            rules: kb.rules().iter().map(|r| r.name.clone()).collect(),
        })),
        Err(e) => Err((
            StatusCode::BAD_REQUEST,
            Json(ErrorResponse {
                error: "Failed to compile Decision Table CSV".to_string(),
                reason: Some(e.to_string()),
            }),
        )),
    }
}

/// `DELETE /api/v1/rulesets/:name`
///
/// # Errors
/// Returns an HTTP error status code and error payload if the ruleset is not found.
pub async fn delete_ruleset(
    State(state): State<AppState>,
    Path(name): Path<String>,
) -> Result<Json<ActionStatusResponse>, (StatusCode, Json<ErrorResponse>)> {
    if state.repository.remove(&name) {
        Ok(Json(ActionStatusResponse {
            success: true,
            message: format!("Ruleset '{name}' unloaded successfully"),
        }))
    } else {
        Err((
            StatusCode::NOT_FOUND,
            Json(ErrorResponse {
                error: format!("Ruleset '{name}' was not found"),
                reason: None,
            }),
        ))
    }
}

/// `GET /api/v1/functions`
pub async fn list_functions() -> Json<FunctionsListResponse> {
    let built_in = vec![
        "Abs", "Ceil", "Floor", "Round", "Min", "Max", "Mod", "Sqrt", "Pow", "Now",
    ]
    .into_iter()
    .map(String::from)
    .collect::<Vec<_>>();

    let string_methods = vec![
        "Contains",
        "HasPrefix",
        "HasSuffix",
        "IndexOf",
        "Length",
        "ToLower",
        "ToUpper",
        "Trim",
    ]
    .into_iter()
    .map(String::from)
    .collect::<Vec<_>>();

    let array_methods = vec!["Append", "Contains", "Length", "RemoveAt"]
        .into_iter()
        .map(String::from)
        .collect::<Vec<_>>();

    let map_methods = vec!["ContainsKey", "Length", "Remove"]
        .into_iter()
        .map(String::from)
        .collect::<Vec<_>>();

    let total = built_in.len() + string_methods.len() + array_methods.len() + map_methods.len();

    Json(FunctionsListResponse {
        total_functions: total,
        built_in_functions: built_in,
        string_methods,
        array_methods,
        map_methods,
    })
}
