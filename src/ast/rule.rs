// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Rule representation comprising name, description, priority salience, condition, and actions.

use crate::ast::action::ActionNode;
use crate::ast::expr::ExpressionNode;

/// Represents a single parsed business rule.
#[derive(Debug, Clone, PartialEq)]
pub struct RuleEntry {
    /// Unique identifier / name of the rule.
    pub name: String,
    /// Human-readable description of rule intent.
    pub description: String,
    /// Salience priority (higher values fire earlier in conflict resolution).
    pub salience: i32,
    /// Partitioned agenda group for stage-gated firing (defaults to "MAIN").
    pub agenda_group: String,
    /// Root condition expression evaluated in the `when` clause.
    pub when_scope: ExpressionNode,
    /// Sequence of actions executed in the `then` clause.
    pub then_scope: Vec<ActionNode>,
    /// Source location where the rule begins.
    pub location: crate::parser::span::SourceLocation,
}

impl RuleEntry {
    /// Creates a new rule entry with default zero salience and "MAIN" agenda group.
    #[must_use]
    pub fn new<N: Into<String>, D: Into<String>>(
        name: N,
        description: D,
        when_scope: ExpressionNode,
        then_scope: Vec<ActionNode>,
    ) -> Self {
        Self {
            name: name.into(),
            description: description.into(),
            salience: 0,
            agenda_group: "MAIN".to_string(),
            when_scope,
            then_scope,
            location: crate::parser::span::SourceLocation::default(),
        }
    }

    /// Builder method to set rule salience priority.
    #[must_use]
    pub const fn with_salience(mut self, salience: i32) -> Self {
        self.salience = salience;
        self
    }

    /// Builder method to set agenda group.
    #[must_use]
    pub fn with_agenda_group<A: Into<String>>(mut self, agenda_group: A) -> Self {
        self.agenda_group = agenda_group.into();
        self
    }

    /// Builder method to set source location.
    #[must_use]
    pub const fn with_location(mut self, location: crate::parser::span::SourceLocation) -> Self {
        self.location = location;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::fact_value::FactValue;

    #[test]
    fn rule_construction() {
        let rule = RuleEntry::new(
            "SpeedAlert",
            "Triggers alert when speed exceeds 80",
            ExpressionNode::Literal(FactValue::Boolean(true)),
            vec![ActionNode::Complete],
        )
        .with_salience(10)
        .with_agenda_group("HighPriority");

        assert_eq!(rule.name, "SpeedAlert");
        assert_eq!(rule.salience, 10);
        assert_eq!(rule.agenda_group, "HighPriority");
    }
}
