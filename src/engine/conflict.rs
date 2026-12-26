// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Conflict resolution strategies determining which matching rule fires first.

use crate::ast::rule::RuleEntry;

/// Conflict resolution strategy for candidate rules.
pub trait ConflictResolver {
    /// Selects the winning rule candidate from a list of matching rules.
    fn resolve_conflict<'a>(&self, candidates: &[&'a RuleEntry]) -> Option<&'a RuleEntry>;
}

/// Standard salience-based conflict resolution (higher salience integer fires first).
#[derive(Debug, Clone, Copy, Default)]
pub struct SalienceResolver;

impl ConflictResolver for SalienceResolver {
    fn resolve_conflict<'a>(&self, candidates: &[&'a RuleEntry]) -> Option<&'a RuleEntry> {
        candidates
            .iter()
            .copied()
            .fold(None, |best, item| match best {
                None => Some(item),
                Some(curr) => {
                    if item.salience > curr.salience
                        || (item.salience == curr.salience && item.name < curr.name)
                    {
                        Some(item)
                    } else {
                        Some(curr)
                    }
                }
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::expr::ExpressionNode;
    use crate::model::fact_value::FactValue;

    #[test]
    fn salience_resolution_picks_highest() {
        let r1 = RuleEntry::new(
            "Low",
            "",
            ExpressionNode::Literal(FactValue::Boolean(true)),
            vec![],
        )
        .with_salience(10);
        let r2 = RuleEntry::new(
            "High",
            "",
            ExpressionNode::Literal(FactValue::Boolean(true)),
            vec![],
        )
        .with_salience(100);

        let resolver = SalienceResolver;
        let winner = resolver.resolve_conflict(&[&r1, &r2]);
        assert_eq!(winner.map(|r| r.name.as_str()), Some("High"));
    }
}
