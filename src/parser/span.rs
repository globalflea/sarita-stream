// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Source coordinates and span representations for GRL tokens and AST nodes.

use crate::parser::token::GRLToken;
use std::fmt;

/// Represents a discrete 1-based source code coordinate within a GRL script.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct SourceLocation {
    /// 1-based line number.
    pub line: usize,
    /// 1-based column number.
    pub column: usize,
    /// 0-based byte offset in the source document.
    pub offset: usize,
}

impl SourceLocation {
    /// Creates a new source location coordinate.
    #[must_use]
    pub const fn new(line: usize, column: usize, offset: usize) -> Self {
        Self {
            line,
            column,
            offset,
        }
    }
}

impl fmt::Display for SourceLocation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.line, self.column)
    }
}

/// Represents a contiguous span between two source locations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct SourceSpan {
    /// Starting location (inclusive).
    pub start: SourceLocation,
    /// Ending location (exclusive).
    pub end: SourceLocation,
}

impl SourceSpan {
    /// Creates a new source span from start to end location.
    #[must_use]
    pub const fn new(start: SourceLocation, end: SourceLocation) -> Self {
        Self { start, end }
    }

    /// Creates a zero-width span at a specific location.
    #[must_use]
    pub const fn point(location: SourceLocation) -> Self {
        Self {
            start: location,
            end: location,
        }
    }
}

/// A lexical token bundled with its source code span.
#[derive(Debug, Clone, PartialEq)]
pub struct LocatedToken {
    /// The token variant.
    pub token: GRLToken,
    /// The exact source span where this token occurred.
    pub span: SourceSpan,
}

impl LocatedToken {
    /// Creates a new located token.
    #[must_use]
    pub const fn new(token: GRLToken, span: SourceSpan) -> Self {
        Self { token, span }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn location_and_span() {
        let loc1 = SourceLocation::new(1, 1, 0);
        let loc2 = SourceLocation::new(1, 5, 4);
        let span = SourceSpan::new(loc1, loc2);
        assert_eq!(loc1.to_string(), "1:1");
        assert_eq!(span.start.line, 1);
        assert_eq!(span.end.column, 5);

        let point = SourceSpan::point(loc1);
        assert_eq!(point.start, point.end);
    }
}
