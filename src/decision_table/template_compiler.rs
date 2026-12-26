// Copyright (c) 2026 the Sarita project authors

//! Template-based decision table compiler using $1 parameterized expressions.

use crate::decision_table::config::DecisionTableConfiguration;
use crate::decision_table::direct_headers::{format_grl_value, sanitize_identifier};
use crate::error::{Result, StreamError};
use std::fmt::Write as _;

/// Generates a GRL rule script from a Template-Based CSV matrix.
///
/// # Errors
///
/// Returns [`StreamError::EvaluationError`] if the table has fewer than 3 rows.
pub fn generate_grl_from_template(
    matrix: &[Vec<String>],
    config: &DecisionTableConfiguration,
) -> Result<String> {
    if matrix.len() < 3 {
        return Err(StreamError::EvaluationError(
            "Template-based decision table requires at least 3 rows (Column Types, Expressions, and Data)".into(),
        ));
    }

    let type_row = &matrix[0];
    let template_row = &matrix[1];
    let mut grl_output = String::new();
    let data_row_count = matrix.len().saturating_sub(2);

    for (row_idx, row) in matrix.iter().enumerate().skip(2) {
        let display_idx = row_idx - 1;
        let mut rule_name = format!("{}_Row_{display_idx}", config.table_name);
        let mut description = format!("Rule {display_idx} from {}", config.table_name);
        let mut salience = config.default_salience;
        let mut explicit_salience = false;
        let mut agenda_group = config.default_agenda_group.clone();
        let mut conditions = Vec::new();
        let mut actions = Vec::new();

        let col_limit = type_row.len().min(template_row.len());
        for col_idx in 0..col_limit {
            if col_idx >= row.len() {
                continue;
            }
            let cell = row[col_idx].trim();
            if cell.is_empty() {
                continue;
            }

            let role = type_row[col_idx].trim().to_uppercase();
            let template = template_row[col_idx].trim();

            match role.as_str() {
                "METADATA" => {
                    let lower = template.to_lowercase();
                    match lower.as_str() {
                        "rulename" | "name" | "id" => rule_name = sanitize_identifier(cell),
                        "description" | "desc" => description = cell.to_string(),
                        "salience" | "priority" => {
                            if let Ok(s) = cell.parse::<i64>() {
                                salience = s;
                                explicit_salience = true;
                            }
                        }
                        "agenda" | "agendagroup" => agenda_group = cell.to_string(),
                        _ => {}
                    }
                }
                "CONDITION" => {
                    let expr = substitute_or_append(template, cell);
                    conditions.push(expr);
                }
                "ACTION" => {
                    let mut stmt = substitute_or_append(template, cell);
                    if !stmt.ends_with(';') {
                        stmt.push(';');
                    }
                    actions.push(stmt);
                }
                _ => {}
            }
        }

        if actions.is_empty() {
            continue;
        }

        if config.hit_policy.is_first_hit() {
            if !explicit_salience {
                #[allow(clippy::cast_possible_wrap)]
                let row_priority = (data_row_count.saturating_sub(display_idx - 1) as i64) * 10;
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

    Ok(grl_output)
}

fn substitute_or_append(template: &str, cell: &str) -> String {
    let formatted_val = format_grl_value(cell);
    if template.contains("$1") {
        template.replace("$1", &formatted_val)
    } else {
        let t = template.trim_end();
        if t.ends_with("==")
            || t.ends_with("!=")
            || t.ends_with(">=")
            || t.ends_with("<=")
            || t.ends_with("=~")
            || t.ends_with("!~")
            || t.ends_with('>')
            || t.ends_with('<')
            || t.ends_with('=')
            || t.ends_with("+=")
            || t.ends_with("-=")
        {
            format!("{t} {formatted_val}")
        } else {
            format!("{t} == {formatted_val}")
        }
    }
}
