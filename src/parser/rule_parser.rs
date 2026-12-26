// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Precedence-climbing recursive descent parser turning tokens into rule ASTs.

use crate::ast::rule::RuleEntry;
use crate::error::{Result, StreamError};
use crate::parser::lexer::GRLLexer;
use crate::parser::span::{LocatedToken, SourceSpan};
use crate::parser::token::GRLToken;

/// Recursive descent parser for GRL scripts.
#[derive(Debug, Clone)]
pub struct GRLParser {
    pub(crate) tokens: Vec<LocatedToken>,
    pub(crate) cursor: usize,
    pub(crate) raw_source: Option<String>,
}

impl GRLParser {
    /// Creates a parser from pre-tokenized located tokens.
    #[must_use]
    pub const fn new(tokens: Vec<LocatedToken>) -> Self {
        Self {
            tokens,
            cursor: 0,
            raw_source: None,
        }
    }

    /// Creates a parser from located tokens with optional source text.
    #[must_use]
    pub const fn with_source(tokens: Vec<LocatedToken>, source: Option<String>) -> Self {
        Self {
            tokens,
            cursor: 0,
            raw_source: source,
        }
    }

    /// Creates a parser by scanning raw GRL script text.
    ///
    /// # Errors
    /// Returns [`StreamError::LexerError`] if tokenization fails.
    pub fn from_script(script: &str) -> Result<Self> {
        let mut lexer = GRLLexer::new(script);
        let tokens = lexer.tokenize_located()?;
        Ok(Self {
            tokens,
            cursor: 0,
            raw_source: Some(script.to_string()),
        })
    }

    /// Creates a parser from unlocated tokens (assigning default spans).
    #[must_use]
    pub fn from_tokens(tokens: Vec<GRLToken>) -> Self {
        let located = tokens
            .into_iter()
            .map(|tok| LocatedToken::new(tok, SourceSpan::default()))
            .collect();
        Self::new(located)
    }

    /// Parses all rules in the token stream until EOF.
    ///
    /// # Errors
    /// Returns [`StreamError::ParseError`] on syntax error.
    pub fn parse_rules(&mut self) -> Result<Vec<RuleEntry>> {
        let mut rules = Vec::new();
        while !self.is_at_end() {
            rules.push(self.parse_rule()?);
        }
        Ok(rules)
    }

    /// Parses a single rule declaration from the token stream.
    ///
    /// # Errors
    /// Returns [`StreamError::ParseError`] on syntax error.
    pub fn parse_rule(&mut self) -> Result<RuleEntry> {
        let rule_start_loc = self.peek_location();
        self.consume(&GRLToken::Rule, "'rule' keyword")?;

        let name_tok = self.advance();
        let name = match name_tok.token {
            GRLToken::Identifier(s) => s,
            other => {
                return Err(StreamError::ParseError {
                    line: name_tok.span.start.line,
                    column: name_tok.span.start.column,
                    message: format!("expected rule identifier name, got '{other}'"),
                });
            }
        };

        let mut description = String::new();
        if let GRLToken::StringLiteral(desc) = self.peek() {
            description.clone_from(desc);
            self.advance();
        }

        let mut salience: i32 = 0;
        let mut agenda_group = "MAIN".to_string();

        while self.check(&GRLToken::Salience) || self.check(&GRLToken::Agenda) {
            if self.match_token(&GRLToken::Salience) {
                let is_negative = if self.match_token(&GRLToken::Minus) {
                    true
                } else {
                    let _ = self.match_token(&GRLToken::Plus);
                    false
                };
                let sal_tok = self.advance();
                let val = match sal_tok.token {
                    GRLToken::IntegerLiteral(i) => i,
                    other => {
                        return Err(StreamError::ParseError {
                            line: sal_tok.span.start.line,
                            column: sal_tok.span.start.column,
                            message: format!(
                                "expected integer literal for salience, got '{other}'"
                            ),
                        });
                    }
                };
                let signed_val = if is_negative { -val } else { val };
                salience = i32::try_from(signed_val).map_err(|_| StreamError::ParseError {
                    line: sal_tok.span.start.line,
                    column: sal_tok.span.start.column,
                    message: format!(
                        "salience priority value '{signed_val}' exceeds 32-bit integer limits"
                    ),
                })?;
            } else if self.match_token(&GRLToken::Agenda) {
                let ag_tok = self.advance();
                agenda_group = match ag_tok.token {
                    GRLToken::StringLiteral(s) | GRLToken::Identifier(s) => s,
                    other => {
                        return Err(StreamError::ParseError {
                            line: ag_tok.span.start.line,
                            column: ag_tok.span.start.column,
                            message: format!(
                                "expected agenda group identifier or string, got '{other}'"
                            ),
                        });
                    }
                };
            }
        }

        self.consume(&GRLToken::LeftBrace, "'{' to open rule body")?;
        self.consume(&GRLToken::When, "'when' keyword")?;
        let when_scope = self.parse_expression()?;

        self.consume(&GRLToken::Then, "'then' keyword")?;
        let mut then_scope = Vec::new();
        while !self.check(&GRLToken::RightBrace) && !self.is_at_end() {
            then_scope.push(self.parse_action()?);
        }

        self.consume(&GRLToken::RightBrace, "'}' to close rule body")?;

        Ok(RuleEntry {
            name,
            description,
            salience,
            agenda_group,
            when_scope,
            then_scope,
            location: rule_start_loc,
        })
    }

    /// Parses rules with error recovery, synchronizing to the next rule boundary upon syntax errors.
    pub fn parse_with_diagnostics(&mut self) -> (Vec<RuleEntry>, Vec<StreamError>) {
        let mut rules = Vec::new();
        let mut errors = Vec::new();
        while !self.is_at_end() {
            if self.match_token(&GRLToken::Semicolon) {
                continue;
            }
            match self.parse_rule() {
                Ok(rule) => rules.push(rule),
                Err(err) => {
                    errors.push(err);
                    self.synchronize_to_next_rule();
                }
            }
        }
        (rules, errors)
    }

    fn synchronize_to_next_rule(&mut self) {
        if !self.is_at_end() {
            self.advance();
        }
        while !self.is_at_end() {
            if self.peek() == &GRLToken::Rule {
                return;
            }
            self.advance();
        }
    }
}
