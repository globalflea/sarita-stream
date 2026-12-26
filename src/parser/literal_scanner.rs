// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Subroutines for scanning string literals, numbers, and identifiers.

use crate::error::{Result, StreamError};
use crate::parser::lexer::GRLLexer;
use crate::parser::token::{GRLToken, LocatedToken, SourceLocation};

impl GRLLexer<'_> {
    pub(crate) fn scan_string(
        &mut self,
        quote: char,
        start_loc: SourceLocation,
    ) -> Result<LocatedToken> {
        let mut s = String::new();
        while let Some(c) = self.peek() {
            if c == quote {
                self.advance();
                return Ok(self.make_token(GRLToken::StringLiteral(s), start_loc));
            }
            if c == '\n' {
                return Err(StreamError::LexerError {
                    line: start_loc.line,
                    column: start_loc.column,
                    message: "Unterminated string literal before newline".into(),
                });
            }
            self.advance();
            if c == '\\' {
                let esc = self.advance().ok_or_else(|| StreamError::LexerError {
                    line: start_loc.line,
                    column: start_loc.column,
                    message: "Unterminated escape sequence in string literal".into(),
                })?;
                match esc {
                    'n' => s.push('\n'),
                    't' => s.push('\t'),
                    'r' => s.push('\r'),
                    '0' => s.push('\0'),
                    '\\' => s.push('\\'),
                    q if q == quote => s.push(quote),
                    other => s.push(other),
                }
            } else {
                s.push(c);
            }
        }
        Err(StreamError::LexerError {
            line: start_loc.line,
            column: start_loc.column,
            message: "Unterminated string literal at end of file".into(),
        })
    }

    pub(crate) fn scan_number(
        &mut self,
        first: char,
        start_loc: SourceLocation,
    ) -> Result<LocatedToken> {
        let mut num_str = String::from(first);
        let mut is_float = first == '.';

        while let Some(c) = self.peek() {
            if c.is_ascii_digit() {
                num_str.push(c);
                self.advance();
            } else if c == '.' && !is_float {
                let mut cloned = self.chars.clone();
                if let Some((_, next_char)) = cloned.next() {
                    if !next_char.is_ascii_digit() {
                        break;
                    }
                } else {
                    break;
                }
                num_str.push('.');
                self.advance();
                is_float = true;
            } else {
                break;
            }
        }

        if let Some(c) = self.peek() {
            if c == 'e' || c == 'E' {
                num_str.push(c);
                self.advance();
                if let Some(sign) = self.peek() {
                    if sign == '+' || sign == '-' {
                        num_str.push(sign);
                        self.advance();
                    }
                }
                let mut has_exp_digits = false;
                while let Some(d) = self.peek() {
                    if d.is_ascii_digit() {
                        num_str.push(d);
                        self.advance();
                        has_exp_digits = true;
                    } else {
                        break;
                    }
                }
                if !has_exp_digits {
                    return Err(StreamError::LexerError {
                        line: start_loc.line,
                        column: start_loc.column,
                        message: format!(
                            "Malformed scientific exponent in numeric literal '{num_str}'"
                        ),
                    });
                }
                is_float = true;
            }
        }

        let token = if is_float {
            let val = num_str
                .parse::<f64>()
                .map_err(|e| StreamError::LexerError {
                    line: start_loc.line,
                    column: start_loc.column,
                    message: format!("Invalid floating point literal '{num_str}': {e}"),
                })?;
            GRLToken::RealLiteral(val)
        } else {
            let val = num_str
                .parse::<i64>()
                .map_err(|_| StreamError::LexerError {
                    line: start_loc.line,
                    column: start_loc.column,
                    message: format!("Integer literal '{num_str}' exceeds 64-bit signed bounds"),
                })?;
            GRLToken::IntegerLiteral(val)
        };

        Ok(self.make_token(token, start_loc))
    }

    pub(crate) fn scan_identifier_or_keyword(
        &mut self,
        first: char,
        start_loc: SourceLocation,
    ) -> LocatedToken {
        let mut word = String::from(first);
        while let Some(c) = self.peek() {
            if c.is_alphanumeric() || c == '_' || c == '$' {
                word.push(c);
                self.advance();
            } else {
                break;
            }
        }
        let token = match word.as_str() {
            "rule" => GRLToken::Rule,
            "when" => GRLToken::When,
            "then" => GRLToken::Then,
            "salience" => GRLToken::Salience,
            "agenda" => GRLToken::Agenda,
            "delete" => GRLToken::Delete,
            "local" => GRLToken::Local,
            "all" => GRLToken::All,
            "any" => GRLToken::Any,
            "for" => GRLToken::For,
            "true" => GRLToken::True,
            "false" => GRLToken::False,
            "nil" => GRLToken::Nil,
            "in" => GRLToken::In,
            "not" => GRLToken::Not,
            _ => GRLToken::Identifier(word),
        };
        self.make_token(token, start_loc)
    }
}
