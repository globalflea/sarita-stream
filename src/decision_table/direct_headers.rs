// Copyright (c) 2026 the Sarita project authors

//! Direct Header-Operator table compiler.

use crate::decision_table::config::DecisionTableConfiguration;
use std::fmt::Write as _;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DirectColumnKind {
    RuleName,
    Description,
    Salience,
    AgendaGroup,
    Condition { field: String, op: &'static str },
    Action { field: String, op: &'static str },
    CompleteAction,
    DeleteAction { field: String },
}

/// Generates a GRL rule script from a Direct Header-Operator CSV matrix.
#[must_use]
pub fn generate_grl_from_direct_headers(
    matrix: &[Vec<String>],
    config: &DecisionTableConfiguration,
) -> String {
    if matrix.is_empty() {
        return String::new();
    }

    let header_row = &matrix[0];
    let mut columns = Vec::with_capacity(header_row.len());

    for raw_header in header_row {
        let header = raw_header.trim();
        columns.push(parse_header_column(header));
    }

    let mut grl_output = String::new();
    let data_row_count = matrix.len().saturating_sub(1);

    for (row_idx, row) in matrix.iter().enumerate().skip(1) {
        let mut rule_name = format!("{}_Row_{row_idx}", config.table_name);
        let mut description = format!("Rule {row_idx} from {}", config.table_name);
        let mut salience = config.default_salience;
        let mut explicit_salience = false;
        let mut agenda_group = config.default_agenda_group.clone();
        let mut conditions = Vec::new();
        let mut actions = Vec::new();

        for (col_idx, col_kind) in columns.iter().enumerate() {
            if col_idx >= row.len() {
                continue;
            }
            let cell = row[col_idx].trim();
            if cell.is_empty() {
                continue;
            }

            match col_kind {
                DirectColumnKind::RuleName => rule_name = sanitize_identifier(cell),
                DirectColumnKind::Description => description = cell.to_string(),
                DirectColumnKind::Salience => {
                    if let Ok(s) = cell.parse::<i64>() {
                        salience = s;
                        explicit_salience = true;
                    }
                }
                DirectColumnKind::AgendaGroup => agenda_group = cell.to_string(),
                DirectColumnKind::Condition { field, op } => {
                    let formatted = format_grl_value(cell);
                    conditions.push(format!("{field} {op} {formatted}"));
                }
                DirectColumnKind::Action { field, op } => {
                    let formatted = format_grl_value(cell);
                    actions.push(format!("{field} {op} {formatted};"));
                }
                DirectColumnKind::CompleteAction => {
                    if is_truthy(cell) {
                        actions.push("Complete();".to_string());
                    }
                }
                DirectColumnKind::DeleteAction { field } => {
                    if is_truthy(cell) {
                        actions.push(format!("delete {field};"));
                    }
                }
            }
        }

        if actions.is_empty() {
            continue;
        }

        if config.hit_policy.is_first_hit() {
            if !explicit_salience {
                #[allow(clippy::cast_possible_wrap)]
                let row_priority = (data_row_count.saturating_sub(row_idx - 1) as i64) * 10;
                salience = config.default_salience + row_priority;
            }
            let retract_stmt = format!("Retract(\"{rule_name}\");");
            if !actions.iter().any(|a| a.starts_with("Retract(")) {
                actions.push(retract_stmt);
            }
            if !actions.iter().any(|a| a.contains("Complete()")) {
                actions.push("Complete();".to_string());
            }
        }

        let when_clause = if conditions.is_empty() {
            "true".to_string()
        } else {
            conditions.join(" &&\n        ")
        };
        let then_clause = actions.join("\n        ");

        let _ = writeln!(
            grl_output,
            "rule {rule_name} \"{description}\" agenda \"{agenda_group}\" salience {salience} {{\n    when\n        {when_clause}\n    then\n        {then_clause}\n}}\n"
        );
    }

    grl_output
}

fn parse_header_column(header: &str) -> DirectColumnKind {
    let lower = header.to_lowercase();
    if matches!(lower.as_str(), "rulename" | "rule" | "id" | "name") {
        return DirectColumnKind::RuleName;
    }
    if matches!(lower.as_str(), "description" | "desc") {
        return DirectColumnKind::Description;
    }
    if matches!(lower.as_str(), "salience" | "priority") {
        return DirectColumnKind::Salience;
    }
    if matches!(lower.as_str(), "agenda" | "agendagroup") {
        return DirectColumnKind::AgendaGroup;
    }
    if matches!(lower.as_str(), "complete" | "complete()") {
        return DirectColumnKind::CompleteAction;
    }
    if let Some(rest) = header
        .strip_prefix("delete ")
        .or_else(|| header.strip_prefix("Delete "))
    {
        return DirectColumnKind::DeleteAction {
            field: rest.trim().to_string(),
        };
    }

    // Check multi-char operators first, specifically =~ and !~
    for (op_str, is_action) in [
        ("+=", true),
        ("-=", true),
        ("=~", false),
        ("!~", false),
        ("==", false),
        ("!=", false),
        (">=", false),
        ("<=", false),
        (">", false),
        ("<", false),
        ("=", true),
    ] {
        if let Some((field, _)) = header.split_once(op_str) {
            let trimmed_field = field.trim().to_string();
            return if is_action {
                DirectColumnKind::Action {
                    field: trimmed_field,
                    op: op_str,
                }
            } else {
                DirectColumnKind::Condition {
                    field: trimmed_field,
                    op: op_str,
                }
            };
        }
    }

    DirectColumnKind::Condition {
        field: header.trim().to_string(),
        op: "==",
    }
}

pub(crate) fn format_grl_value(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    if let Some(expr) = trimmed.strip_prefix('=') {
        let expr_trimmed = expr.trim();
        if !expr_trimmed.is_empty() {
            return expr_trimmed.to_string();
        }
    }
    if trimmed.starts_with('"') && trimmed.ends_with('"') && trimmed.len() >= 2 {
        return trimmed.to_string();
    }
    if (trimmed.starts_with('[') && trimmed.ends_with(']'))
        || (trimmed.starts_with('{') && trimmed.ends_with('}'))
    {
        return trimmed.to_string();
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower == "true" || lower == "false" {
        return lower;
    }
    if lower == "null" || lower == "nil" {
        return "nil".to_string();
    }
    if trimmed.parse::<i64>().is_ok() || trimmed.parse::<f64>().is_ok() {
        return trimmed.to_string();
    }
    let escaped = trimmed.replace('"', "\\\"");
    format!("\"{escaped}\"")
}

pub(crate) fn sanitize_identifier(raw: &str) -> String {
    let mut cleaned: String = raw
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    if cleaned.is_empty() || cleaned.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        cleaned.insert_str(0, "Rule_");
    }
    cleaned
}

fn is_truthy(cell: &str) -> bool {
    let lower = cell.to_lowercase();
    matches!(lower.as_str(), "true" | "yes" | "1" | "x" | "y")
}
