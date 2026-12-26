// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Token definitions and lexical representations for GRL rule scripts.

use std::fmt;

pub use crate::parser::span::{LocatedToken, SourceLocation, SourceSpan};

/// Token types recognized by the GRL lexer.
#[derive(Debug, Clone, PartialEq)]
pub enum GRLToken {
    /// Keyword `rule` declaring a business rule.
    Rule,
    /// Keyword `when` opening the condition block.
    When,
    /// Keyword `then` opening the action block.
    Then,
    /// Keyword `salience` setting rule priority.
    Salience,
    /// Keyword `agenda` assigning rule to an agenda group.
    Agenda,
    /// Keyword `delete` retracting a fact from memory.
    Delete,
    /// Keyword `local` declaring a scoped local variable.
    Local,
    /// Keyword `all` collection quantifier.
    All,
    /// Keyword `any` collection quantifier.
    Any,
    /// Keyword `for` iterative loop keyword.
    For,
    /// Literal constant `true`.
    True,
    /// Literal constant `false`.
    False,
    /// Literal constant `nil`.
    Nil,
    /// Keyword `in` for membership checks.
    In,

    /// Identifier string naming a variable, fact, or property.
    Identifier(String),
    /// String literal enclosed in double or single quotes.
    StringLiteral(String),
    /// 64-bit signed integer numeric literal.
    IntegerLiteral(i64),
    /// 64-bit IEEE 754 floating point literal.
    RealLiteral(f64),
    /// Boolean literal value.
    BooleanLiteral(bool),

    /// Assignment operator `=`.
    Assign,
    /// Addition assignment operator `+=`.
    AddAssign,
    /// Subtraction assignment operator `-=`.
    SubAssign,

    /// Equality comparison operator `==`.
    Equal,
    /// Inequality comparison operator `!=`.
    NotEqual,
    /// Less-than operator `<`.
    LessThan,
    /// Less-than-or-equal operator `<=`.
    LessThanOrEqual,
    /// Greater-than operator `>`.
    GreaterThan,
    /// Greater-than-or-equal operator `>=`.
    GreaterThanOrEqual,
    /// Regular expression pattern match `=~`.
    RegexMatch,
    /// Regular expression non-match `!~`.
    NotRegexMatch,

    /// Short-circuit logical AND `&&`.
    And,
    /// Short-circuit logical OR `||`.
    Or,
    /// Logical negation operator `!` or keyword `not`.
    Not,

    /// Addition operator `+`.
    Plus,
    /// Subtraction operator `-`.
    Minus,
    /// Multiplication operator `*`.
    Multiply,
    /// Division operator `/`.
    Divide,
    /// Modulo / remainder operator `%`.
    Modulo,

    /// Left parenthesis `(`.
    LeftParen,
    /// Right parenthesis `)`.
    RightParen,
    /// Left curly brace `{`.
    LeftBrace,
    /// Right curly brace `}`.
    RightBrace,
    /// Left bracket `[`.
    LeftBracket,
    /// Right bracket `]`.
    RightBracket,
    /// Member access dot `.`.
    Dot,
    /// Item separator comma `,`.
    Comma,
    /// Statement terminator semicolon `;`.
    Semicolon,
    /// Ternary or label colon `:`.
    Colon,
    /// Ternary condition operator `?`.
    QuestionMark,

    /// End-of-file sentinel token.
    Eof,
}

impl GRLToken {
    /// Resolves a string identifier into a known GRL keyword token if matched.
    #[must_use]
    pub fn keyword_from_str(s: &str) -> Option<Self> {
        match s {
            "rule" => Some(Self::Rule),
            "when" => Some(Self::When),
            "then" => Some(Self::Then),
            "salience" => Some(Self::Salience),
            "agenda" => Some(Self::Agenda),
            "delete" => Some(Self::Delete),
            "local" => Some(Self::Local),
            "all" => Some(Self::All),
            "any" => Some(Self::Any),
            "for" => Some(Self::For),
            "true" => Some(Self::True),
            "false" => Some(Self::False),
            "nil" => Some(Self::Nil),
            "in" => Some(Self::In),
            "not" => Some(Self::Not),
            _ => None,
        }
    }

    /// Returns the raw identifier string or keyword name if the token represents an identifier or keyword.
    #[must_use]
    pub fn identifier_or_keyword_name(&self) -> Option<&str> {
        match self {
            Self::Identifier(s) => Some(s.as_str()),
            Self::Rule => Some("rule"),
            Self::When => Some("when"),
            Self::Then => Some("then"),
            Self::Salience => Some("salience"),
            Self::Agenda => Some("agenda"),
            Self::Delete => Some("delete"),
            Self::Local => Some("local"),
            Self::All => Some("all"),
            Self::Any => Some("any"),
            Self::For => Some("for"),
            Self::True => Some("true"),
            Self::False => Some("false"),
            Self::Nil => Some("nil"),
            Self::In => Some("in"),
            Self::Not => Some("not"),
            _ => None,
        }
    }

    /// Returns the string literal contents if this token is a string literal.
    #[must_use]
    pub fn string_literal_value(&self) -> Option<&str> {
        if let Self::StringLiteral(s) = self {
            Some(s.as_str())
        } else {
            None
        }
    }
}

impl fmt::Display for GRLToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Rule => write!(f, "rule"),
            Self::When => write!(f, "when"),
            Self::Then => write!(f, "then"),
            Self::Salience => write!(f, "salience"),
            Self::Agenda => write!(f, "agenda"),
            Self::Delete => write!(f, "delete"),
            Self::Local => write!(f, "local"),
            Self::All => write!(f, "all"),
            Self::Any => write!(f, "any"),
            Self::For => write!(f, "for"),
            Self::True => write!(f, "true"),
            Self::False => write!(f, "false"),
            Self::Nil => write!(f, "nil"),
            Self::In => write!(f, "in"),
            Self::Identifier(s) => write!(f, "{s}"),
            Self::StringLiteral(s) => write!(f, "\"{s}\""),
            Self::IntegerLiteral(i) => write!(f, "{i}"),
            Self::RealLiteral(r) => write!(f, "{r}"),
            Self::BooleanLiteral(b) => write!(f, "{b}"),
            Self::Assign => write!(f, "="),
            Self::AddAssign => write!(f, "+="),
            Self::SubAssign => write!(f, "-="),
            Self::Equal => write!(f, "=="),
            Self::NotEqual => write!(f, "!="),
            Self::LessThan => write!(f, "<"),
            Self::LessThanOrEqual => write!(f, "<="),
            Self::GreaterThan => write!(f, ">"),
            Self::GreaterThanOrEqual => write!(f, ">="),
            Self::RegexMatch => write!(f, "=~"),
            Self::NotRegexMatch => write!(f, "!~"),
            Self::And => write!(f, "&&"),
            Self::Or => write!(f, "||"),
            Self::Not => write!(f, "!"),
            Self::Plus => write!(f, "+"),
            Self::Minus => write!(f, "-"),
            Self::Multiply => write!(f, "*"),
            Self::Divide => write!(f, "/"),
            Self::Modulo => write!(f, "%"),
            Self::LeftParen => write!(f, "("),
            Self::RightParen => write!(f, ")"),
            Self::LeftBrace => write!(f, "{{"),
            Self::RightBrace => write!(f, "}}"),
            Self::LeftBracket => write!(f, "["),
            Self::RightBracket => write!(f, "]"),
            Self::Dot => write!(f, "."),
            Self::Comma => write!(f, ","),
            Self::Semicolon => write!(f, ";"),
            Self::Colon => write!(f, ":"),
            Self::QuestionMark => write!(f, "?"),
            Self::Eof => write!(f, "<EOF>"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_variants_and_keywords() {
        assert_eq!(GRLToken::Rule, GRLToken::Rule);
        assert_eq!(GRLToken::keyword_from_str("rule"), Some(GRLToken::Rule));
        assert_eq!(
            GRLToken::keyword_from_str("salience"),
            Some(GRLToken::Salience)
        );
        assert_eq!(GRLToken::keyword_from_str("unknown_id"), None);
        assert_eq!(
            GRLToken::Identifier("Speed".into()),
            GRLToken::Identifier("Speed".into())
        );
        assert_eq!(GRLToken::Rule.to_string(), "rule");
        assert_eq!(GRLToken::Eof.to_string(), "<EOF>");
    }
}
