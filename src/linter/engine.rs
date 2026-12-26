// Copyright (c) 2026 the Sarita project authors

//! Comprehensive static analysis and linting engine for GRL rulesets.

use super::analysis::analyze_rule;
use super::issue::{LintCategory, LintIssue, LintSeverity};
use super::pairwise::analyze_pairs;
use super::report::LintReport;
use crate::ast::rule::RuleEntry;
use crate::engine::rule_engine::KnowledgeBase;
use crate::parser::rule_parser::GRLParser;
use std::collections::HashSet;

/// Comprehensive static analysis and linting engine for GRL rulesets.
#[derive(Debug, Clone)]
pub struct RuleLinter {
    /// Set of known function and method identifiers considered valid.
    pub recognized_functions: HashSet<String>,
}

impl Default for RuleLinter {
    fn default() -> Self {
        Self::new()
    }
}

impl RuleLinter {
    /// Creates a new [`RuleLinter`] recognising every built-in function ([`crate::functions::builtin_names`]),
    /// every value method ([`crate::functions::methods::METHOD_NAMES`]) and the statements, mutating methods,
    /// timer and CEP functions the engine provides ([`super::known_names::ENGINE_NAMES`]). Deriving the set
    /// from the registry keeps the linter in step with what the engine can actually call.
    #[must_use]
    pub fn new() -> Self {
        let recognized_functions = crate::functions::builtin_names()
            .into_iter()
            .chain(crate::functions::methods::METHOD_NAMES.iter().copied())
            .chain(super::known_names::ENGINE_NAMES.iter().copied())
            .map(str::to_owned)
            .collect();
        Self {
            recognized_functions,
        }
    }

    /// Adds an additional recognized function or method identifier.
    #[must_use]
    pub fn with_recognized_function(mut self, func: impl Into<String>) -> Self {
        self.recognized_functions.insert(func.into());
        self
    }

    /// Adds multiple recognized function or method identifiers.
    #[must_use]
    pub fn with_recognized_functions(
        mut self,
        funcs: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        for f in funcs {
            self.recognized_functions.insert(f.into());
        }
        self
    }

    /// Lints a raw GRL script string, executing multi-error recovery and semantic analysis.
    #[must_use]
    pub fn lint_source(&self, grl: &str) -> LintReport {
        let mut issues = Vec::new();

        let mut parser = match GRLParser::from_script(grl) {
            Ok(p) => p,
            Err(err) => {
                issues.push(LintIssue::new(
                    LintSeverity::Error,
                    LintCategory::SyntaxError,
                    None,
                    None,
                    None,
                    err.to_string(),
                ));
                return LintReport::new(issues);
            }
        };

        let (rules, parse_errors) = parser.parse_with_diagnostics();

        for err in parse_errors {
            issues.push(LintIssue::new(
                LintSeverity::Error,
                LintCategory::SyntaxError,
                None,
                None,
                None,
                err.to_string(),
            ));
        }

        if !rules.is_empty() {
            let semantic_report = self.lint_rules(&rules);
            issues.extend(semantic_report.issues);
        }

        LintReport::new(issues)
    }

    /// Executes semantic conflict and anomaly analysis on pre-parsed [`RuleEntry`] AST nodes.
    #[must_use]
    pub fn lint_rules(&self, rules: &[RuleEntry]) -> LintReport {
        let mut issues = Vec::new();

        for rule in rules {
            issues.extend(analyze_rule(rule, &self.recognized_functions));
        }

        issues.extend(analyze_pairs(rules));

        LintReport::new(issues)
    }

    /// Executes static analysis across all rules in a [`KnowledgeBase`].
    #[must_use]
    pub fn lint_kb(&self, kb: &KnowledgeBase) -> LintReport {
        self.lint_rules(kb.rules())
    }
}
