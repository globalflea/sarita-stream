// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Handcrafted, zero-regex lexical analyzer scanning GRL source code.

use crate::error::{Result, StreamError};
use crate::parser::token::{GRLToken, LocatedToken, SourceLocation, SourceSpan};

/// Lexical scanner for GRL rule scripts.
#[derive(Debug, Clone)]
pub struct GRLLexer<'a> {
    pub(crate) source: &'a str,
    pub(crate) chars: std::str::CharIndices<'a>,
    pub(crate) peeked: Option<(usize, char)>,
    pub(crate) line: usize,
    pub(crate) column: usize,
    pub(crate) offset: usize,
}

impl<'a> GRLLexer<'a> {
    /// Creates a new lexer over the given source code slice.
    #[must_use]
    pub fn new(source: &'a str) -> Self {
        Self {
            source,
            chars: source.char_indices(),
            peeked: None,
            line: 1,
            column: 1,
            offset: 0,
        }
    }

    /// Returns the source text being scanned.
    #[must_use]
    pub const fn source(&self) -> &'a str {
        self.source
    }

    /// Returns the current byte offset.
    #[must_use]
    pub const fn offset(&self) -> usize {
        self.offset
    }

    /// Returns current 1-based line number.
    #[must_use]
    pub const fn line(&self) -> usize {
        self.line
    }

    /// Returns current 1-based column number.
    #[must_use]
    pub const fn column(&self) -> usize {
        self.column
    }

    /// Returns current source location coordinate.
    #[must_use]
    pub const fn current_location(&self) -> SourceLocation {
        SourceLocation {
            line: self.line,
            column: self.column,
            offset: self.offset,
        }
    }

    pub(crate) fn peek(&mut self) -> Option<char> {
        if self.peeked.is_none() {
            self.peeked = self.chars.next();
        }
        self.peeked.map(|(_, c)| c)
    }

    pub(crate) fn advance(&mut self) -> Option<char> {
        let (offset, ch) = if let Some(p) = self.peeked.take() {
            p
        } else {
            self.chars.next()?
        };

        self.offset = offset + ch.len_utf8();
        if ch == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        Some(ch)
    }

    pub(crate) fn make_token(&self, token: GRLToken, start_loc: SourceLocation) -> LocatedToken {
        let end_loc = self.current_location();
        LocatedToken::new(token, SourceSpan::new(start_loc, end_loc))
    }

    /// Scans the next token from the input stream.
    ///
    /// # Errors
    /// Returns [`StreamError::LexerError`] on unexpected or malformed characters.
    pub fn next_token(&mut self) -> Result<GRLToken> {
        self.next_located_token().map(|loc| loc.token)
    }

    /// Scans the next located token including source code span coordinates.
    ///
    /// # Errors
    /// Returns [`StreamError::LexerError`] on unexpected or malformed characters.
    pub fn next_located_token(&mut self) -> Result<LocatedToken> {
        self.skip_whitespace_and_comments()?;
        let start_loc = self.current_location();

        let Some(ch) = self.advance() else {
            return Ok(LocatedToken::new(
                GRLToken::Eof,
                SourceSpan::point(start_loc),
            ));
        };

        match ch {
            '"' | '\'' => self.scan_string(ch, start_loc),
            _ if ch.is_ascii_digit() => self.scan_number(ch, start_loc),
            _ if ch.is_alphabetic() || ch == '_' || ch == '$' => {
                Ok(self.scan_identifier_or_keyword(ch, start_loc))
            }
            _ => self.scan_operator_or_punctuation(ch, start_loc),
        }
    }

    fn skip_whitespace_and_comments(&mut self) -> Result<()> {
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.advance();
            } else if c == '/' {
                let mut lookahead = self.chars.clone();
                if let Some((_, next_char)) = lookahead.next() {
                    if next_char == '/' {
                        self.advance();
                        self.advance();
                        while let Some(ch) = self.peek() {
                            self.advance();
                            if ch == '\n' {
                                break;
                            }
                        }
                        continue;
                    } else if next_char == '*' {
                        let comment_start = self.current_location();
                        self.advance();
                        self.advance();
                        let mut depth = 1usize;
                        while let Some(ch) = self.advance() {
                            if ch == '/' && self.peek() == Some('*') {
                                self.advance();
                                depth += 1;
                            } else if ch == '*' && self.peek() == Some('/') {
                                self.advance();
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                        }
                        if depth > 0 {
                            return Err(StreamError::LexerError {
                                line: comment_start.line,
                                column: comment_start.column,
                                message: "Unterminated block comment at end of file".into(),
                            });
                        }
                        continue;
                    }
                }
                break;
            } else {
                break;
            }
        }
        Ok(())
    }

    /// Scans all tokens until EOF is reached.
    ///
    /// # Errors
    /// Returns [`StreamError::LexerError`] on lexical errors during scanning.
    pub fn tokenize_all(&mut self) -> Result<Vec<GRLToken>> {
        let mut tokens = Vec::new();
        loop {
            let tok = self.next_token()?;
            let is_eof = tok == GRLToken::Eof;
            tokens.push(tok);
            if is_eof {
                break;
            }
        }
        Ok(tokens)
    }

    /// Scans all located tokens with exact source spans until EOF.
    ///
    /// # Errors
    /// Returns [`StreamError::LexerError`] on lexical errors during scanning.
    pub fn tokenize_located(&mut self) -> Result<Vec<LocatedToken>> {
        let mut tokens = Vec::new();
        loop {
            let tok = self.next_located_token()?;
            let is_eof = tok.token == GRLToken::Eof;
            tokens.push(tok);
            if is_eof {
                break;
            }
        }
        Ok(tokens)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lexer_basic_tokenization() {
        let script = "rule Check salience 10 { when true then delete(x); }";
        let mut lexer = GRLLexer::new(script);
        let tokens = lexer.tokenize_all().expect("tokens");
        assert_eq!(tokens[0], GRLToken::Rule);
        assert_eq!(tokens[1], GRLToken::Identifier("Check".into()));
        assert_eq!(tokens[2], GRLToken::Salience);
        assert_eq!(tokens[3], GRLToken::IntegerLiteral(10));
        assert_eq!(tokens[4], GRLToken::LeftBrace);
        assert_eq!(tokens[5], GRLToken::When);
        assert_eq!(tokens[6], GRLToken::True);
        assert_eq!(tokens[7], GRLToken::Then);
        assert_eq!(tokens[8], GRLToken::Delete);
        assert_eq!(tokens[9], GRLToken::LeftParen);
        assert_eq!(tokens[10], GRLToken::Identifier("x".into()));
        assert_eq!(tokens[11], GRLToken::RightParen);
        assert_eq!(tokens[12], GRLToken::Semicolon);
        assert_eq!(tokens[13], GRLToken::RightBrace);
        assert_eq!(tokens[14], GRLToken::Eof);
    }
}
