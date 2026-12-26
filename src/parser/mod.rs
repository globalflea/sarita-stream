// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Lexical analysis and syntax parsing components for GRL rule scripts.

pub(crate) mod action_parser;
pub(crate) mod expr_parser;
pub mod lexer;
pub(crate) mod literal_scanner;
pub(crate) mod navigation;
pub(crate) mod operator_scanner;
pub(crate) mod primary_parser;
pub mod rule_parser;
pub mod span;
pub mod token;

pub use lexer::GRLLexer;
pub use rule_parser::GRLParser;
pub use span::{LocatedToken, SourceLocation, SourceSpan};
pub use token::GRLToken;

/// Convenience helper to parse all rules from a GRL script string.
///
/// # Errors
///
/// Returns [`crate::error::StreamError::LexerError`] or [`crate::error::StreamError::ParseError`] on syntax errors.
pub fn parse_rules(script: &str) -> crate::error::Result<Vec<crate::ast::rule::RuleEntry>> {
    let mut parser = GRLParser::from_script(script)?;
    parser.parse_rules()
}
