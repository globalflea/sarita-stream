// Copyright (c) 2026 the Sarita project authors

//! Central decision table compilation orchestrator.

use crate::ast::rule::RuleEntry;
use crate::decision_table::config::DecisionTableConfiguration;
use crate::decision_table::csv_parser::CSVParser;
use crate::decision_table::direct_headers::generate_grl_from_direct_headers;
use crate::decision_table::template_compiler::generate_grl_from_template;
use crate::error::{Result, StreamError};
use crate::parser::parse_rules;

/// Compiles tabular CSV decision matrices into standard GRL rules and abstract syntax trees.
pub struct DecisionTableCompiler;

impl DecisionTableCompiler {
    /// Compiles an RFC 4180 CSV string into a vector of executable [`RuleEntry`] instances.
    ///
    /// # Errors
    ///
    /// Returns [`StreamError::EvaluationError`] if table is empty, or
    /// [`StreamError::ParseError`] if generated GRL has syntax errors.
    pub fn compile_csv(
        csv_str: &str,
        config: &DecisionTableConfiguration,
    ) -> Result<Vec<RuleEntry>> {
        let matrix = CSVParser::parse(csv_str);
        if matrix.is_empty() {
            return Err(StreamError::EvaluationError("CSV table is empty".into()));
        }
        Self::compile_matrix(&matrix, config)
    }

    /// Compiles an RFC 4180 CSV string into generated GRL source text.
    ///
    /// # Errors
    ///
    /// Returns [`StreamError::EvaluationError`] if table is empty or invalid.
    pub fn compile_csv_to_grl(
        csv_str: &str,
        config: &DecisionTableConfiguration,
    ) -> Result<String> {
        let matrix = CSVParser::parse(csv_str);
        if matrix.is_empty() {
            return Err(StreamError::EvaluationError("CSV table is empty".into()));
        }
        let is_template_format = matrix.len() >= 2
            && matrix[0].iter().any(|cell| {
                let upper = cell.trim().to_uppercase();
                upper == "CONDITION" || upper == "ACTION" || upper == "COLUMN_TYPE"
            });

        if is_template_format {
            generate_grl_from_template(&matrix, config)
        } else {
            Ok(generate_grl_from_direct_headers(&matrix, config))
        }
    }

    /// Compiles a pre-parsed two-dimensional matrix of CSV cells into a vector of [`RuleEntry`] instances.
    ///
    /// # Errors
    ///
    /// Returns [`StreamError::ParseError`] or [`StreamError::EvaluationError`] on invalid table structure.
    pub fn compile_matrix(
        matrix: &[Vec<String>],
        config: &DecisionTableConfiguration,
    ) -> Result<Vec<RuleEntry>> {
        if matrix.is_empty() {
            return Ok(Vec::new());
        }

        let is_template_format = matrix.len() >= 2
            && matrix[0].iter().any(|cell| {
                let upper = cell.trim().to_uppercase();
                upper == "CONDITION" || upper == "ACTION" || upper == "COLUMN_TYPE"
            });

        let grl_script = if is_template_format {
            generate_grl_from_template(matrix, config)?
        } else {
            generate_grl_from_direct_headers(matrix, config)
        };

        parse_rules(&grl_script)
    }
}
