// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Token navigation, inspection, and consumption primitives for `GRLParser`.

use crate::error::{Result, StreamError};
use crate::parser::rule_parser::GRLParser;
use crate::parser::span::{LocatedToken, SourceLocation, SourceSpan};
use crate::parser::token::GRLToken;

impl GRLParser {
    /// Returns a slice of the tokens being parsed.
    #[must_use]
    pub fn tokens(&self) -> &[LocatedToken] {
        &self.tokens
    }

    /// Returns the current token cursor index.
    #[must_use]
    pub const fn cursor(&self) -> usize {
        self.cursor
    }

    /// Returns the optional raw source script text.
    #[must_use]
    pub fn raw_source(&self) -> Option<&str> {
        self.raw_source.as_deref()
    }

    pub(crate) fn is_at_end(&self) -> bool {
        self.peek() == &GRLToken::Eof || self.cursor >= self.tokens.len()
    }

    pub(crate) fn peek(&self) -> &GRLToken {
        if self.cursor < self.tokens.len() {
            &self.tokens[self.cursor].token
        } else {
            &GRLToken::Eof
        }
    }

    pub(crate) fn peek_location(&self) -> SourceLocation {
        if self.cursor < self.tokens.len() {
            self.tokens[self.cursor].span.start
        } else if let Some(last) = self.tokens.last() {
            last.span.end
        } else {
            SourceLocation::default()
        }
    }

    pub(crate) fn previous(&self) -> &LocatedToken {
        if self.cursor > 0 {
            &self.tokens[self.cursor - 1]
        } else {
            static DUMMY: std::sync::LazyLock<LocatedToken> = std::sync::LazyLock::new(|| {
                LocatedToken::new(GRLToken::Eof, SourceSpan::default())
            });
            &DUMMY
        }
    }

    pub(crate) fn advance(&mut self) -> LocatedToken {
        if !self.is_at_end() {
            let tok = self.tokens[self.cursor].clone();
            self.cursor += 1;
            tok
        } else if let Some(last) = self.tokens.last() {
            last.clone()
        } else {
            LocatedToken::new(GRLToken::Eof, SourceSpan::default())
        }
    }

    pub(crate) fn check(&self, expected: &GRLToken) -> bool {
        if self.is_at_end() {
            false
        } else {
            self.peek() == expected
        }
    }

    pub(crate) fn peek_next(&self) -> &GRLToken {
        if self.cursor + 1 < self.tokens.len() {
            &self.tokens[self.cursor + 1].token
        } else {
            &GRLToken::Eof
        }
    }

    pub(crate) fn check_next(&self, expected: &GRLToken) -> bool {
        self.peek_next() == expected
    }

    pub(crate) fn match_token(&mut self, expected: &GRLToken) -> bool {
        if self.check(expected) {
            self.advance();
            true
        } else {
            false
        }
    }

    pub(crate) fn consume(&mut self, expected: &GRLToken, msg: &str) -> Result<LocatedToken> {
        if self.check(expected) {
            Ok(self.advance())
        } else {
            let loc = self.peek_location();
            Err(StreamError::ParseError {
                line: loc.line,
                column: loc.column,
                message: format!("expected {msg}, got '{}'", self.peek()),
            })
        }
    }
}
