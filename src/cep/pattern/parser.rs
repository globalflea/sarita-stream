// Copyright (c) 2026 the Sarita project authors

//! Declarative GRL parser for complex event sequence pattern blocks.

use super::pattern_def::Pattern;
use super::stage::{PatternContiguity, PatternQuantifier};
use crate::engine::expr_eval::evaluate_expr;
use crate::error::{Result, StreamError};
use crate::model::data_context::DataContext;
use crate::parser::rule_parser::GRLParser;
use std::time::Duration;

/// Parses declarative `pattern ... { ... }` blocks from GRL script text into executable [`Pattern`] models.
pub struct CEPPatternParser;

impl CEPPatternParser {
    /// Parses all pattern blocks from a GRL script string.
    ///
    /// # Errors
    ///
    /// Returns [`StreamError`] if pattern headers, syntax, or stage expressions are invalid.
    pub fn parse_patterns(script: &str) -> Result<Vec<Pattern>> {
        let mut patterns = Vec::new();
        let mut remaining = script;

        while let Some(pat_idx) = remaining.find("pattern") {
            let after_keyword = &remaining[pat_idx + 7..];
            let Some(open_brace) = after_keyword.find('{') else {
                return Err(StreamError::parse_error(
                    "Missing '{' in pattern definition".to_string(),
                ));
            };

            let header = after_keyword[..open_brace].trim();
            let body_start = open_brace + 1;
            let after_brace = &after_keyword[body_start..];

            // Match balanced braces
            let mut depth = 1usize;
            let mut close_brace = None;
            for (i, ch) in after_brace.char_indices() {
                if ch == '{' {
                    depth += 1;
                } else if ch == '}' {
                    depth -= 1;
                    if depth == 0 {
                        close_brace = Some(i);
                        break;
                    }
                }
            }

            let Some(close_idx) = close_brace else {
                return Err(StreamError::parse_error(
                    "Unmatched '{' in pattern block".to_string(),
                ));
            };

            let body = &after_brace[..close_idx];
            let compiled = Self::parse_single_pattern(header, body)?;
            patterns.push(compiled);

            remaining = &after_brace[close_idx + 1..];
        }

        Ok(patterns)
    }

    fn parse_single_pattern(header: &str, body: &str) -> Result<Pattern> {
        let token_strings = Self::tokenize_header(header);
        let mut tokens = token_strings.iter().map(String::as_str).peekable();
        let id = tokens
            .next()
            .ok_or_else(|| StreamError::parse_error("Missing pattern identifier".to_string()))?;

        let mut pattern = Pattern::new(id);
        let mut contiguity = PatternContiguity::Relaxed;

        while let Some(tok) = tokens.next() {
            if tok.starts_with('"') {
                let name = tok.trim_matches('"');
                pattern = pattern.with_name(name);
            } else if tok == "window" {
                if let Some(dur_str) = tokens.next() {
                    let dur = Self::parse_duration(dur_str)?;
                    pattern = pattern.within(dur);
                }
            } else if tok == "contiguity" {
                if let Some(mode) = tokens.next() {
                    if mode == "strict" {
                        contiguity = PatternContiguity::Strict;
                    }
                }
            } else if tok == "partitionBy" {
                if let Some(field) = tokens.next() {
                    let clean_field = field.trim_matches('"').to_string();
                    pattern = pattern.partition_by(move |ev| {
                        ev.get(&clean_field)
                            .and_then(|v| v.as_str())
                            .map_or_else(String::new, ToString::to_string)
                    });
                }
            }
        }
        pattern = pattern.with_contiguity(contiguity);

        for line in body.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with("//") {
                continue;
            }
            let clean_line = trimmed.trim_end_matches(';');
            let Some((decl, expr_str)) = clean_line.split_once(':') else {
                continue;
            };

            let decl_parts: Vec<&str> = decl.split_whitespace().collect();
            if decl_parts.len() != 2 {
                return Err(StreamError::parse_error(format!(
                    "Invalid stage declaration: '{decl}:'"
                )));
            }

            let modifier = decl_parts[0];
            let (stage_name, quantifier) = Self::parse_stage_name_and_quantifier(decl_parts[1]);

            let mut parser = GRLParser::from_script(expr_str.trim())?;
            let expr_node = parser.parse_expression()?;

            let predicate = move |event: &crate::cep::event::RuleEvent,
                                  matched: &std::collections::HashMap<
                String,
                crate::cep::event::RuleEvent,
            >| {
                let mut ctx = DataContext::new();
                ctx.insert("event", event.to_fact_value());
                for (stage, prior_ev) in matched {
                    ctx.insert(stage, prior_ev.to_fact_value());
                }
                evaluate_expr(&expr_node, &mut ctx).is_ok_and(|val| val.is_truthy())
            };

            pattern = match modifier {
                "where" => pattern.where_stage(stage_name, quantifier, predicate),
                "followedBy" => pattern.followed_by(stage_name, quantifier, predicate),
                "followedByStrict" => pattern.followed_by_strict(stage_name, quantifier, predicate),
                "notFollowedBy" => pattern.not_followed_by(stage_name, predicate),
                _ => {
                    return Err(StreamError::parse_error(format!(
                        "Unknown stage modifier '{modifier}'"
                    )));
                }
            };
        }

        Ok(pattern)
    }

    fn parse_stage_name_and_quantifier(token: &str) -> (String, PatternQuantifier) {
        if let Some(stripped) = token.strip_suffix('+') {
            (stripped.to_string(), PatternQuantifier::OneOrMore)
        } else if let Some(stripped) = token.strip_suffix('*') {
            (stripped.to_string(), PatternQuantifier::ZeroOrMore)
        } else if let Some(start_brace) = token.find('{') {
            if let Some(end_brace) = token.find('}') {
                let name = token[..start_brace].to_string();
                let params = &token[start_brace + 1..end_brace];
                if let Some((min_str, max_str)) = params.split_once(',') {
                    let min = min_str.trim().parse().unwrap_or(1);
                    let max = max_str.trim().parse().unwrap_or(usize::MAX);
                    (name, PatternQuantifier::Range(min, max))
                } else {
                    let exact = params.trim().parse().unwrap_or(1);
                    (name, PatternQuantifier::Exact(exact))
                }
            } else {
                (token.to_string(), PatternQuantifier::Once)
            }
        } else {
            (token.to_string(), PatternQuantifier::Once)
        }
    }

    fn parse_duration(s: &str) -> Result<Duration> {
        let clean = s.trim();
        if let Some(stripped) = clean.strip_suffix("ms") {
            let val: u64 = stripped
                .parse()
                .map_err(|e| StreamError::parse_error(format!("Invalid duration: {e}")))?;
            Ok(Duration::from_millis(val))
        } else if let Some(stripped) = clean.strip_suffix('s') {
            let val: f64 = stripped
                .parse()
                .map_err(|e| StreamError::parse_error(format!("Invalid duration: {e}")))?;
            Ok(Duration::from_secs_f64(val))
        } else if let Some(stripped) = clean.strip_suffix('m') {
            let val: f64 = stripped
                .parse()
                .map_err(|e| StreamError::parse_error(format!("Invalid duration: {e}")))?;
            Ok(Duration::from_secs_f64(val * 60.0))
        } else if let Some(stripped) = clean.strip_suffix('h') {
            let val: f64 = stripped
                .parse()
                .map_err(|e| StreamError::parse_error(format!("Invalid duration: {e}")))?;
            Ok(Duration::from_secs_f64(val * 3600.0))
        } else {
            let val: f64 = clean
                .parse()
                .map_err(|e| StreamError::parse_error(format!("Invalid duration: {e}")))?;
            Ok(Duration::from_secs_f64(val))
        }
    }

    fn tokenize_header(header: &str) -> Vec<String> {
        let mut tokens = Vec::new();
        let mut chars = header.chars().peekable();
        while let Some(&ch) = chars.peek() {
            if ch.is_whitespace() {
                chars.next();
            } else if ch == '"' {
                chars.next();
                let mut s = String::new();
                for inner in chars.by_ref() {
                    if inner == '"' {
                        break;
                    }
                    s.push(inner);
                }
                tokens.push(format!("\"{s}\""));
            } else {
                let mut s = String::new();
                while let Some(&c) = chars.peek() {
                    if c.is_whitespace() || c == '"' {
                        break;
                    }
                    s.push(c);
                    chars.next();
                }
                tokens.push(s);
            }
        }
        tokens
    }
}
