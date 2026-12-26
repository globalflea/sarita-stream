// Copyright (c) 2026 the Sarita project authors

//! Diagnostic issue structures and categorization for rule static analysis.

use std::fmt;

/// The severity level of a static rule analysis diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LintSeverity {
    /// Informational feedback such as style recommendations or redundancy notices.
    Info = 1,
    /// A warning indicating a potential bug, semantic conflict, or infinite loop hazard.
    Warning = 2,
    /// A fatal error that prevents rule execution or indicates invalid syntax.
    Error = 3,
}

impl fmt::Display for LintSeverity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Info => write!(f, "INFO"),
            Self::Warning => write!(f, "WARNING"),
            Self::Error => write!(f, "ERROR"),
        }
    }
}

/// The category of a detected rule diagnostic or static analysis finding.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LintCategory {
    /// Malformed syntax in the GRL script preventing AST construction.
    SyntaxError,
    /// Reference to a function that has not been registered in the context or standard library.
    UnknownFunction,
    /// Multiple rules sharing the identical name.
    DuplicateRule,
    /// Two or more rules with identical conditions assigning contradictory values to the same variable.
    ConflictingAction,
    /// Two or more rules with identical conditions and identical actions.
    RedundantRule,
    /// A rule whose condition is fully subsumed by a higher-priority rule.
    ShadowedRule,
    /// A rule modifying variables tested in its own condition without a state guard or `Retract()` call.
    CyclicSelfModification,
    /// A condition containing contradictory clauses that can never evaluate to true.
    DeadCondition,
    /// A condition that is statically provable as always true.
    TautologicalCondition,
    /// A rule declared with no actions in its `then` clause.
    EmptyAction,
    /// A circular dependency between two rules ping-ponging without a guard or `Retract()`.
    MutualCycleHazard,
    /// A single rule assigning contradictory values to the same variable in its action block.
    InternalActionConflict,
    /// A single rule executing the exact same action statement more than once.
    DuplicateAction,
    /// A rule invoking `Retract()` with a target name that does not match its own rule name.
    MismatchedRetract,
    /// A condition expression comparing constant literals against each other.
    ConstantComparison,
    /// A rule with negative salience executing with lower priority than default rules.
    NegativeSalience,
    /// An executive rule directly evaluating primitive sensor signals without intermediate abstraction.
    CrossTierLeakage,
    /// A local variable is referenced before it has been assigned or initialized.
    UninitializedVariable,
    /// A local variable is declared and assigned but never subsequently referenced or read.
    DeadLocalVariable,
    /// Custom user-defined diagnostic.
    Custom,
}

impl fmt::Display for LintCategory {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}

/// A single diagnostic finding reported during static rule analysis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LintIssue {
    /// Severity level of the issue.
    pub severity: LintSeverity,
    /// Classification category.
    pub category: LintCategory,
    /// Name of the affected rule, if applicable.
    pub rule_name: Option<String>,
    /// 1-based source line number.
    pub line: Option<usize>,
    /// 1-based source column number.
    pub column: Option<usize>,
    /// Human-readable diagnostic description.
    pub message: String,
    /// Contextual source code snippet.
    pub snippet: Option<String>,
    /// Recommended remediation suggestion.
    pub suggestion: Option<String>,
}

impl LintIssue {
    /// Creates a new diagnostic issue.
    #[must_use]
    pub fn new(
        severity: LintSeverity,
        category: LintCategory,
        rule_name: Option<String>,
        line: Option<usize>,
        column: Option<usize>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            severity,
            category,
            rule_name,
            line,
            column,
            message: message.into(),
            snippet: None,
            suggestion: None,
        }
    }

    /// Attaches an actionable remediation suggestion.
    #[must_use]
    pub fn with_suggestion(mut self, suggestion: impl Into<String>) -> Self {
        self.suggestion = Some(suggestion.into());
        self
    }

    /// Attaches a contextual source snippet.
    #[must_use]
    pub fn with_snippet(mut self, snippet: impl Into<String>) -> Self {
        self.snippet = Some(snippet.into());
        self
    }
}

impl fmt::Display for LintIssue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let rule_str = self
            .rule_name
            .as_deref()
            .map_or(String::new(), |r| format!(" [{r}]"));
        let loc_str = match (self.line, self.column) {
            (Some(l), Some(c)) => format!(" ({l}:{c})"),
            (Some(l), None) => format!(" (line {l})"),
            _ => String::new(),
        };
        write!(
            f,
            "{}: {:?}{rule_str}{loc_str}: {}",
            self.severity, self.category, self.message
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn severity_ordering() {
        assert!(LintSeverity::Error > LintSeverity::Warning);
        assert!(LintSeverity::Warning > LintSeverity::Info);
    }

    #[test]
    fn issue_display() {
        let issue = LintIssue::new(
            LintSeverity::Warning,
            LintCategory::EmptyAction,
            Some("EmptyRule".into()),
            Some(10),
            Some(5),
            "Empty then block",
        )
        .with_suggestion("Add action");
        assert_eq!(
            issue.to_string(),
            "WARNING: EmptyAction [EmptyRule] (10:5): Empty then block"
        );
    }
}
