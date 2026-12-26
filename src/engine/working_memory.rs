// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Inverted dependency index and condition evaluation cache for fast cycle execution.

use crate::ast::expr::ExpressionNode;
use crate::ast::path::{PathStep, format_path};
use crate::ast::rule::RuleEntry;
use crate::collections::PathTrie;
use crate::engine::expr_eval::evaluate_expr;
use crate::error::Result;
use crate::model::data_context::DataContext;
use std::collections::{HashMap, HashSet};

/// Manages rule condition memoization and selective dependency invalidation.
///
/// `WorkingMemory` indexes rules by the variable paths accessed in their `when` conditions
/// using an internal [`PathTrie`]. When facts mutate, dependent rules are selectively
/// evicted from the condition cache in $O(K + D)$ time, eliminating redundant evaluations.
#[derive(Debug, Clone, Default)]
pub struct WorkingMemory {
    /// Maps canonical variable paths to the set of rule names that depend on them.
    variable_to_rule_map: HashMap<String, HashSet<String>>,
    /// Hierarchical prefix trie for $O(K + D)$ variable path dependency lookups.
    path_trie: PathTrie,
    /// Cached evaluation results for rule `when` conditions: `rule_name -> truthiness`.
    condition_cache: HashMap<String, bool>,
    /// Cumulative condition cache hits recorded during rule evaluations.
    cache_hit_count: usize,
}

impl WorkingMemory {
    /// Creates a new, empty working memory index.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Initializes a new working memory instance pre-seeded with a dependency index.
    #[must_use]
    pub fn from_index(dependency_index: HashMap<String, HashSet<String>>) -> Self {
        let path_trie = PathTrie::from_index(&dependency_index);
        Self {
            variable_to_rule_map: dependency_index,
            path_trie,
            condition_cache: HashMap::new(),
            cache_hit_count: 0,
        }
    }

    /// Returns a reference to the variable-to-rule dependency mapping.
    #[must_use]
    pub const fn dependency_index(&self) -> &HashMap<String, HashSet<String>> {
        &self.variable_to_rule_map
    }

    /// Returns the cumulative number of condition cache hits recorded.
    #[must_use]
    pub const fn cache_hit_count(&self) -> usize {
        self.cache_hit_count
    }

    /// Returns the cached condition truthiness for a rule, if available.
    #[must_use]
    pub fn cached_condition(&self, rule_name: &str) -> Option<&bool> {
        self.condition_cache.get(rule_name)
    }

    /// Stores a computed condition evaluation result in the cache.
    pub fn set_cached_condition(&mut self, rule_name: String, matched: bool) {
        self.condition_cache.insert(rule_name, matched);
    }

    /// Indexes a slice of rules by the variable paths accessed in their `when` conditions.
    pub fn index_rules(&mut self, rules: &[RuleEntry]) {
        self.variable_to_rule_map = Self::build_dependency_index(rules);
        self.path_trie.clear();
        for (path, r_names) in &self.variable_to_rule_map {
            for r in r_names {
                self.path_trie.insert(path, r);
            }
        }
        self.condition_cache.clear();
        self.cache_hit_count = 0;
    }

    /// Computes a variable-to-rule dependency index by inspecting rule `when` expressions.
    #[must_use]
    pub fn build_dependency_index(rules: &[RuleEntry]) -> HashMap<String, HashSet<String>> {
        let mut map: HashMap<String, HashSet<String>> = HashMap::new();
        for rule in rules {
            let paths = Self::extract_variable_paths(&rule.when_scope);
            for path in paths {
                map.entry(path).or_default().insert(rule.name.clone());
            }
        }
        map
    }

    /// Evaluates a rule's `when` condition against the context, using cached results when valid.
    ///
    /// # Errors
    ///
    /// Returns [`crate::error::StreamError::EvaluationError`] if expression evaluation fails.
    pub fn evaluate(&mut self, rule: &RuleEntry, context: &mut DataContext) -> Result<bool> {
        if let Some(&cached) = self.condition_cache.get(&rule.name) {
            self.cache_hit_count += 1;
            return Ok(cached);
        }

        let result = evaluate_expr(&rule.when_scope, context)?;
        let is_truthy = result.is_truthy();
        self.condition_cache.insert(rule.name.clone(), is_truthy);
        Ok(is_truthy)
    }

    /// Invalidates condition caches for all rules that depend on the modified variable path.
    ///
    /// Resolves exact matches, ancestor parent rules, and descendant child rules in $O(K + D)$ time.
    pub fn invalidate(&mut self, modified_path: &str) -> HashSet<String> {
        let invalidated = self.path_trie.find_invalidated_rules(modified_path);
        for rule_name in &invalidated {
            self.condition_cache.remove(rule_name);
        }
        invalidated
    }

    /// Flushes all cached condition evaluations and resets the cache hit counter.
    pub fn reset(&mut self) {
        self.condition_cache.clear();
        self.cache_hit_count = 0;
    }

    /// Recursively extracts all variable paths accessed within an expression tree.
    ///
    /// Checks quantifier loop variable exclusions on
    /// token boundaries rather than raw string prefixes.
    #[must_use]
    pub fn extract_variable_paths(node: &ExpressionNode) -> HashSet<String> {
        let mut paths = HashSet::new();
        match node {
            ExpressionNode::Variable(steps) => {
                paths.insert(format_path(steps));
                for step in steps {
                    match step {
                        PathStep::Index(idx_expr) => {
                            paths.extend(Self::extract_variable_paths(idx_expr));
                        }
                        PathStep::Call { arguments, .. } => {
                            for arg in arguments {
                                paths.extend(Self::extract_variable_paths(arg));
                            }
                        }
                        PathStep::Member(_) => {}
                    }
                }
            }
            ExpressionNode::Unary { operand, .. } => {
                paths.extend(Self::extract_variable_paths(operand));
            }
            ExpressionNode::Binary { left, right, .. } => {
                paths.extend(Self::extract_variable_paths(left));
                paths.extend(Self::extract_variable_paths(right));
            }
            ExpressionNode::Ternary {
                condition,
                true_branch,
                false_branch,
            } => {
                paths.extend(Self::extract_variable_paths(condition));
                paths.extend(Self::extract_variable_paths(true_branch));
                paths.extend(Self::extract_variable_paths(false_branch));
            }
            ExpressionNode::FunctionCall { arguments, .. } => {
                for arg in arguments {
                    paths.extend(Self::extract_variable_paths(arg));
                }
            }
            ExpressionNode::MethodCall {
                target, arguments, ..
            } => {
                paths.extend(Self::extract_variable_paths(target));
                for arg in arguments {
                    paths.extend(Self::extract_variable_paths(arg));
                }
            }
            ExpressionNode::ArrayLiteral(elements) => {
                for elem in elements {
                    paths.extend(Self::extract_variable_paths(elem));
                }
            }
            ExpressionNode::ObjectLiteral(entries) => {
                for (_, val) in entries {
                    paths.extend(Self::extract_variable_paths(val));
                }
            }
            ExpressionNode::All {
                item_var,
                collection,
                predicate,
            }
            | ExpressionNode::Any {
                item_var,
                collection,
                predicate,
            } => {
                paths.extend(Self::extract_variable_paths(collection));
                for p in Self::extract_variable_paths(predicate) {
                    let tokens = PathTrie::tokenize_path(&p);
                    let is_loop_var = tokens.first() == Some(item_var);
                    if !is_loop_var {
                        paths.insert(p);
                    }
                }
            }
            ExpressionNode::Literal(_) => {}
        }
        paths
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ast::expr::BinaryOp;
    use crate::ast::path::PathStep;

    #[test]
    fn working_memory_cache_invalidation() {
        let mut wm = WorkingMemory::new();
        wm.reset();
        assert_eq!(wm.cache_hit_count(), 0);
    }

    #[test]
    fn quantifier_path_extraction_resolves_ref_bug_002() {
        // Quantifier over $item with predicate accessing both $item.price and external $item_count
        let expr = ExpressionNode::All {
            item_var: "$item".into(),
            collection: Box::new(ExpressionNode::Variable(vec![PathStep::Member(
                "Order.Items".into(),
            )])),
            predicate: Box::new(ExpressionNode::Binary {
                op: BinaryOp::And,
                left: Box::new(ExpressionNode::Binary {
                    op: BinaryOp::GreaterThan,
                    left: Box::new(ExpressionNode::Variable(vec![
                        PathStep::Member("$item".into()),
                        PathStep::Member("price".into()),
                    ])),
                    right: Box::new(ExpressionNode::Literal(0.into())),
                }),
                right: Box::new(ExpressionNode::Binary {
                    op: BinaryOp::GreaterThan,
                    left: Box::new(ExpressionNode::Variable(vec![PathStep::Member(
                        "$item_count".into(),
                    )])),
                    right: Box::new(ExpressionNode::Literal(0.into())),
                }),
            }),
        };

        let paths = WorkingMemory::extract_variable_paths(&expr);

        // "$item_count" starts with "$item" but is another variable:
        // token-boundary checking must retain "$item_count" and drop "$item.price"!
        assert!(paths.contains("Order.Items"));
        assert!(paths.contains("$item_count"));
        assert!(!paths.contains("$item.price"));
    }
}
