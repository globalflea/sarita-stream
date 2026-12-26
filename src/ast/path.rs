// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Path step representations for property navigation, array indexing, and method invocations.

use crate::ast::expr::ExpressionNode;
use std::fmt;

/// Represents a single traversal step along a variable or object property path.
#[derive(Debug, Clone, PartialEq)]
pub enum PathStep {
    /// Named property or struct field access: `.field`.
    Member(String),
    /// Subscript or array indexing: `[index]`.
    Index(Box<ExpressionNode>),
    /// Method invocation with positional arguments: `.method(arg1, arg2)`.
    Call {
        /// Method identifier name.
        method: String,
        /// Evaluated argument expressions.
        arguments: Vec<ExpressionNode>,
    },
}

impl PathStep {
    /// Returns the member or method name if this step represents a named access.
    #[must_use]
    pub fn name(&self) -> Option<&str> {
        match self {
            Self::Member(name) => Some(name),
            Self::Call { method, .. } => Some(method),
            Self::Index(_) => None,
        }
    }
}

/// Formats a sequence of path steps into canonical dot-separated and bracketed notation.
#[must_use]
pub fn format_path(steps: &[PathStep]) -> String {
    let mut result = String::new();
    for (i, step) in steps.iter().enumerate() {
        match step {
            PathStep::Member(name) => {
                if i > 0 {
                    result.push('.');
                }
                result.push_str(name);
            }
            PathStep::Index(expr) => {
                use std::fmt::Write as _;
                let _ = write!(result, "[{expr}]");
            }
            PathStep::Call { method, arguments } => {
                if i > 0 {
                    result.push('.');
                }
                result.push_str(method);
                result.push('(');
                for (arg_idx, arg) in arguments.iter().enumerate() {
                    if arg_idx > 0 {
                        result.push_str(", ");
                    }
                    result.push_str(&arg.to_string());
                }
                result.push(')');
            }
        }
    }
    result
}

/// Returns the root variable name if the first step is a member access.
#[must_use]
pub fn root_name(steps: &[PathStep]) -> Option<&str> {
    if let Some(PathStep::Member(name)) = steps.first() {
        Some(name)
    } else {
        None
    }
}

impl fmt::Display for PathStep {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Member(name) => write!(f, "{name}"),
            Self::Index(expr) => write!(f, "[{expr}]"),
            Self::Call { method, arguments } => {
                write!(f, "{method}(")?;
                for (i, arg) in arguments.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{arg}")?;
                }
                write!(f, ")")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_step_variants() {
        let step1 = PathStep::Member("Account".into());
        let step2 = PathStep::Call {
            method: "getBalance".into(),
            arguments: vec![],
        };
        assert_eq!(step1.name(), Some("Account"));
        assert_eq!(step2.name(), Some("getBalance"));
        assert_eq!(step1.to_string(), "Account");
        assert_eq!(step2.to_string(), "getBalance()");

        let path = vec![
            PathStep::Member("Order".into()),
            PathStep::Member("items".into()),
            PathStep::Index(Box::new(ExpressionNode::Literal(
                crate::model::FactValue::Integer(0),
            ))),
            PathStep::Member("price".into()),
        ];
        assert_eq!(format_path(&path), "Order.items[0].price");
        assert_eq!(root_name(&path), Some("Order"));
    }
}
