// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Abstract syntax tree (AST) nodes for actions executed in the `then` clause.

use crate::ast::expr::ExpressionNode;
use crate::ast::path::PathStep;

/// Actions executed in the `then` clause when a rule fires.
#[derive(Debug, Clone, PartialEq)]
pub enum ActionNode {
    /// Assignment of an expression value to a variable path: `Path = Expr;`.
    Assign {
        /// Target variable path steps.
        target: Vec<PathStep>,
        /// Expression evaluated to produce assigned value.
        value: ExpressionNode,
    },
    /// Additive assignment to a numeric variable: `Path += Expr;`.
    AddAssign {
        /// Target variable path steps.
        target: Vec<PathStep>,
        /// Increment expression.
        value: ExpressionNode,
    },
    /// Subtractive assignment to a numeric variable: `Path -= Expr;`.
    SubAssign {
        /// Target variable path steps.
        target: Vec<PathStep>,
        /// Decrement expression.
        value: ExpressionNode,
    },
    /// Local scoped variable declaration and assignment: `local Path = Expr;`.
    LocalAssign {
        /// Target local variable path steps.
        target: Vec<PathStep>,
        /// Initializer expression.
        value: ExpressionNode,
    },
    /// Function execution statement: `MyFunc(args);`.
    FunctionCall {
        /// Name of the function.
        name: String,
        /// Positional argument expressions.
        arguments: Vec<ExpressionNode>,
    },
    /// Method invocation statement along a property path: `Target.method(args);`.
    MethodCall(Vec<PathStep>),
    /// Fact deletion/retraction by path: `delete(Path);` or `delete Path;`.
    Delete(Vec<PathStep>),
    /// Complete execution signal: `Complete();`.
    Complete,
    /// Retract rule by name signal: `Retract("RuleName");`.
    Retract(String),
    /// For-in iterative loop: `for $item in Collection { ... }`.
    ForEach {
        /// Loop item variable identifier.
        item_var: String,
        /// Collection expression to iterate over.
        collection: ExpressionNode,
        /// Block of actions executed for each item.
        body: Vec<ActionNode>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_node_variants() {
        let action = ActionNode::Complete;
        assert_eq!(action, ActionNode::Complete);

        let retract = ActionNode::Retract("MyRule".into());
        assert_eq!(retract, ActionNode::Retract("MyRule".into()));
    }
}
