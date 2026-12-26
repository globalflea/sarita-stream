// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Subroutines for scanning operators and punctuation in GRL.

use crate::error::{Result, StreamError};
use crate::parser::lexer::GRLLexer;
use crate::parser::token::{GRLToken, LocatedToken, SourceLocation};

impl GRLLexer<'_> {
    pub(crate) fn scan_operator_or_punctuation(
        &mut self,
        ch: char,
        start_loc: SourceLocation,
    ) -> Result<LocatedToken> {
        if let Some(tok) = self.scan_simple_delimiter(ch, start_loc) {
            return Ok(tok);
        }
        self.scan_compound_operator(ch, start_loc)
    }

    fn scan_simple_delimiter(
        &mut self,
        ch: char,
        start_loc: SourceLocation,
    ) -> Option<LocatedToken> {
        let tok = match ch {
            '{' => GRLToken::LeftBrace,
            '}' => GRLToken::RightBrace,
            '(' => GRLToken::LeftParen,
            ')' => GRLToken::RightParen,
            '[' => GRLToken::LeftBracket,
            ']' => GRLToken::RightBracket,
            ',' => GRLToken::Comma,
            ';' => GRLToken::Semicolon,
            ':' => GRLToken::Colon,
            '?' => GRLToken::QuestionMark,
            '*' => GRLToken::Multiply,
            '/' => GRLToken::Divide,
            '%' => GRLToken::Modulo,
            _ => return None,
        };
        Some(self.make_token(tok, start_loc))
    }

    fn scan_compound_operator(
        &mut self,
        ch: char,
        start_loc: SourceLocation,
    ) -> Result<LocatedToken> {
        match ch {
            '.' => {
                if self.peek().is_some_and(|c| c.is_ascii_digit()) {
                    self.scan_number(ch, start_loc)
                } else {
                    Ok(self.make_token(GRLToken::Dot, start_loc))
                }
            }
            '+' => {
                let tok = if self.peek() == Some('=') {
                    self.advance();
                    GRLToken::AddAssign
                } else {
                    GRLToken::Plus
                };
                Ok(self.make_token(tok, start_loc))
            }
            '-' => {
                let tok = if self.peek() == Some('=') {
                    self.advance();
                    GRLToken::SubAssign
                } else {
                    GRLToken::Minus
                };
                Ok(self.make_token(tok, start_loc))
            }
            '=' => Ok(self.scan_eq_family(start_loc)),
            '!' => Ok(self.scan_not_family(start_loc)),
            '>' => Ok(self.scan_relational(
                GRLToken::GreaterThan,
                GRLToken::GreaterThanOrEqual,
                start_loc,
            )),
            '<' => {
                Ok(self.scan_relational(GRLToken::LessThan, GRLToken::LessThanOrEqual, start_loc))
            }
            '&' => self.scan_logical('&', GRLToken::And, "&&", start_loc),
            '|' => self.scan_logical('|', GRLToken::Or, "||", start_loc),
            _ => Err(StreamError::LexerError {
                line: start_loc.line,
                column: start_loc.column,
                message: format!("Unexpected character '{ch}' in GRL script"),
            }),
        }
    }

    fn scan_eq_family(&mut self, start_loc: SourceLocation) -> LocatedToken {
        let tok = if self.peek() == Some('=') {
            self.advance();
            GRLToken::Equal
        } else if self.peek() == Some('~') {
            self.advance();
            GRLToken::RegexMatch
        } else {
            GRLToken::Assign
        };
        self.make_token(tok, start_loc)
    }

    fn scan_not_family(&mut self, start_loc: SourceLocation) -> LocatedToken {
        let tok = if self.peek() == Some('=') {
            self.advance();
            GRLToken::NotEqual
        } else if self.peek() == Some('~') {
            self.advance();
            GRLToken::NotRegexMatch
        } else {
            GRLToken::Not
        };
        self.make_token(tok, start_loc)
    }

    fn scan_relational(
        &mut self,
        single: GRLToken,
        compound: GRLToken,
        start_loc: SourceLocation,
    ) -> LocatedToken {
        let tok = if self.peek() == Some('=') {
            self.advance();
            compound
        } else {
            single
        };
        self.make_token(tok, start_loc)
    }

    fn scan_logical(
        &mut self,
        expected: char,
        tok: GRLToken,
        suggestion: &'static str,
        start_loc: SourceLocation,
    ) -> Result<LocatedToken> {
        if self.peek() == Some(expected) {
            self.advance();
            Ok(self.make_token(tok, start_loc))
        } else {
            Err(StreamError::LexerError {
                line: start_loc.line,
                column: start_loc.column,
                message: format!("Unexpected character '{expected}'. Did you mean '{suggestion}'?"),
            })
        }
    }
}
