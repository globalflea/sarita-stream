// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Abstract syntax tree (AST) nodes for condition expressions.

use crate::ast::path::PathStep;
use crate::model::fact_value::FactValue;
use std::fmt;

/// Binary operators supported in rule condition expressions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    /// Addition (+)
    Add,
    /// Subtraction (-)
    Subtract,
    /// Multiplication (*)
    Multiply,
    /// Division (/)
    Divide,
    /// Modulo (%)
    Modulo,
    /// Equality (==)
    Equal,
    /// Inequality (!=)
    NotEqual,
    /// Less than (<)
    LessThan,
    /// Less than or equal (<=)
    LessThanOrEqual,
    /// Greater than (>)
    GreaterThan,
    /// Greater than or equal (>=)
    GreaterThanOrEqual,
    /// Regular expression pattern match (=~)
    RegexMatch,
    /// Regular expression non-match (!~)
    NotRegexMatch,
    /// Collection membership (in)
    In,
    /// Non-membership (not in)
    NotIn,
    /// Logical AND (&&)
    And,
    /// Logical OR (||)
    Or,
}

impl fmt::Display for BinaryOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let op_str = match self {
            Self::Add => "+",
            Self::Subtract => "-",
            Self::Multiply => "*",
            Self::Divide => "/",
            Self::Modulo => "%",
            Self::Equal => "==",
            Self::NotEqual => "!=",
            Self::LessThan => "<",
            Self::LessThanOrEqual => "<=",
            Self::GreaterThan => ">",
            Self::GreaterThanOrEqual => ">=",
            Self::RegexMatch => "=~",
            Self::NotRegexMatch => "!~",
            Self::In => "in",
            Self::NotIn => "not in",
            Self::And => "&&",
            Self::Or => "||",
        };
        write!(f, "{op_str}")
    }
}

/// Unary operators supported in rule condition expressions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    /// Logical NOT (!)
    Not,
    /// Numeric Negation (-)
    Negate,
    /// Positive Identity (+)
    Plus,
}

impl fmt::Display for UnaryOp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let op_str = match self {
            Self::Not => "!",
            Self::Negate => "-",
            Self::Plus => "+",
        };
        write!(f, "{op_str}")
    }
}

/// Recursive AST representation of conditions in `when` scopes.
#[derive(Debug, Clone, PartialEq)]
pub enum ExpressionNode {
    /// Literal constant value.
    Literal(FactValue),
    /// Variable or property path navigation.
    Variable(Vec<PathStep>),
    /// Unary operation applied to an expression.
    Unary {
        /// Operator to apply.
        op: UnaryOp,
        /// Target operand.
        operand: Box<ExpressionNode>,
    },
    /// Binary operation combining two expressions.
    Binary {
        /// Operator to apply.
        op: BinaryOp,
        /// Left-hand operand.
        left: Box<ExpressionNode>,
        /// Right-hand operand.
        right: Box<ExpressionNode>,
    },
    /// Ternary conditional expression: `condition ? true_branch : false_branch`.
    Ternary {
        /// Condition expression.
        condition: Box<ExpressionNode>,
        /// Expression evaluated if condition is true.
        true_branch: Box<ExpressionNode>,
        /// Expression evaluated if condition is false.
        false_branch: Box<ExpressionNode>,
    },
    /// Function execution call: `name(arg1, arg2)`.
    FunctionCall {
        /// Name of the function.
        name: String,
        /// Positional argument expressions.
        arguments: Vec<ExpressionNode>,
    },
    /// Method call on an expression target: `target.method(arg1)`.
    MethodCall {
        /// Target expression on which method is called.
        target: Box<ExpressionNode>,
        /// Name of the method.
        method: String,
        /// Positional argument expressions.
        arguments: Vec<ExpressionNode>,
    },
    /// Array literal: `[elem1, elem2]`.
    ArrayLiteral(Vec<ExpressionNode>),
    /// Object dictionary literal: `{ key: val }`.
    ObjectLiteral(Vec<(String, ExpressionNode)>),
    /// Quantifier expression: `all $x in Coll: pred`.
    All {
        /// Loop item variable name.
        item_var: String,
        /// Target collection expression.
        collection: Box<ExpressionNode>,
        /// Filter predicate condition.
        predicate: Box<ExpressionNode>,
    },
    /// Quantifier expression: `any $x in Coll: pred`.
    Any {
        /// Loop item variable name.
        item_var: String,
        /// Target collection expression.
        collection: Box<ExpressionNode>,
        /// Filter predicate condition.
        predicate: Box<ExpressionNode>,
    },
}

impl fmt::Display for ExpressionNode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Literal(val) => write!(f, "{val}"),
            Self::Variable(steps) => write!(f, "{}", crate::ast::path::format_path(steps)),
            Self::Unary { op, operand } => write!(f, "{op}{operand}"),
            Self::Binary { op, left, right } => write!(f, "({left} {op} {right})"),
            Self::Ternary {
                condition,
                true_branch,
                false_branch,
            } => write!(f, "({condition} ? {true_branch} : {false_branch})"),
            Self::FunctionCall { name, arguments } => {
                write!(f, "{name}(")?;
                for (i, arg) in arguments.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{arg}")?;
                }
                write!(f, ")")
            }
            Self::MethodCall {
                target,
                method,
                arguments,
            } => {
                write!(f, "{target}.{method}(")?;
                for (i, arg) in arguments.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{arg}")?;
                }
                write!(f, ")")
            }
            Self::ArrayLiteral(elements) => {
                write!(f, "[")?;
                for (i, elem) in elements.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{elem}")?;
                }
                write!(f, "]")
            }
            Self::ObjectLiteral(entries) => {
                write!(f, "{{")?;
                for (i, (k, v)) in entries.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{k}: {v}")?;
                }
                write!(f, "}}")
            }
            Self::All {
                item_var,
                collection,
                predicate,
            } => write!(f, "all {item_var} in {collection}: {predicate}"),
            Self::Any {
                item_var,
                collection,
                predicate,
            } => write!(f, "any {item_var} in {collection}: {predicate}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ast_construction() {
        let expr = ExpressionNode::Binary {
            op: BinaryOp::GreaterThan,
            left: Box::new(ExpressionNode::Variable(vec![
                PathStep::Member("Car".into()),
                PathStep::Member("Speed".into()),
            ])),
            right: Box::new(ExpressionNode::Literal(FactValue::Integer(60))),
        };

        if let ExpressionNode::Binary { op, .. } = &expr {
            assert_eq!(*op, BinaryOp::GreaterThan);
        } else {
            panic!("Expected binary expression");
        }

        assert_eq!(expr.to_string(), "(Car.Speed > 60)");
    }
}
