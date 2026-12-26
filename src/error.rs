// Copyright (c) 2026 the Sarita project authors

//! Error types and diagnostic representations for `Sarita Stream`.

use std::fmt;

/// Primary error type for `Sarita Stream` operations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamError {
    /// An error encountered during lexical analysis or tokenization.
    LexerError {
        /// Line number (1-based) where error occurred.
        line: usize,
        /// Column number (1-based) where error occurred.
        column: usize,
        /// Detailed description of the error.
        message: String,
    },
    /// An error encountered during syntax parsing of GRL rules.
    ParseError {
        /// Line number (1-based) where error occurred.
        line: usize,
        /// Column number (1-based) where error occurred.
        column: usize,
        /// Detailed description of the error.
        message: String,
    },
    /// An error encountered during runtime evaluation of an expression.
    EvaluationError(String),
    /// An error encountered when resolving or modifying fact paths in working memory.
    FactError(String),
    /// The maximum allowed inference cycle limit was exceeded (cycle loop prevention).
    MaxCycleExceeded(usize),
    /// A schema contract violation occurred during fact validation.
    SchemaViolation(String),
    /// An error encountered during hierarchical ruleflow pipeline execution.
    RuleflowError(String),
    /// An error encountered during wire serialization, deserialization, or framing.
    SerializationError(String),
}

impl fmt::Display for StreamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LexerError {
                line,
                column,
                message,
            } => {
                write!(f, "Lexer error at {line}:{column}: {message}")
            }
            Self::ParseError {
                line,
                column,
                message,
            } => {
                write!(f, "Parse error at {line}:{column}: {message}")
            }
            Self::EvaluationError(msg) => write!(f, "Evaluation error: {msg}"),
            Self::FactError(msg) => write!(f, "Fact error: {msg}"),
            Self::MaxCycleExceeded(limit) => {
                write!(
                    f,
                    "Execution cycle limit ({limit}) exceeded; potential infinite loop"
                )
            }
            Self::SchemaViolation(msg) => write!(f, "Schema violation: {msg}"),
            Self::RuleflowError(msg) => write!(f, "Ruleflow error: {msg}"),
            Self::SerializationError(msg) => write!(f, "Serialization error: {msg}"),
        }
    }
}

impl std::error::Error for StreamError {}

impl StreamError {
    /// Creates a generic parse error with default location coordinates.
    #[must_use]
    pub fn parse_error(message: impl Into<String>) -> Self {
        Self::ParseError {
            line: 1,
            column: 1,
            message: message.into(),
        }
    }
}

/// Standard Result alias for `Sarita Stream` operations.
pub type Result<T> = std::result::Result<T, StreamError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_formats_correctly() {
        let err = StreamError::MaxCycleExceeded(5000);
        assert_eq!(
            err.to_string(),
            "Execution cycle limit (5000) exceeded; potential infinite loop"
        );

        let parse_err = StreamError::ParseError {
            line: 10,
            column: 4,
            message: "unexpected token".to_string(),
        };
        assert_eq!(
            parse_err.to_string(),
            "Parse error at 10:4: unexpected token"
        );
    }
}
