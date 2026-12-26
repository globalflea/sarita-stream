// Copyright (c) 2026 the Sarita project authors

//! Aggregate static analysis report and filtering methods.

use super::issue::{LintCategory, LintIssue, LintSeverity};
use std::fmt;

/// An aggregate diagnostic report containing all findings from static analysis.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LintReport {
    /// All reported diagnostics.
    pub issues: Vec<LintIssue>,
}

impl LintReport {
    /// Creates a report from a list of diagnostic issues.
    #[must_use]
    pub fn new(issues: Vec<LintIssue>) -> Self {
        Self { issues }
    }

    /// Returns `true` if zero issues of any severity were found.
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.issues.is_empty()
    }

    /// Returns `true` if any [`LintSeverity::Error`] issues are present.
    #[must_use]
    pub fn has_errors(&self) -> bool {
        self.issues
            .iter()
            .any(|i| i.severity == LintSeverity::Error)
    }

    /// Iterates over all error-level issues.
    pub fn errors(&self) -> impl Iterator<Item = &LintIssue> {
        self.issues
            .iter()
            .filter(|i| i.severity == LintSeverity::Error)
    }

    /// Iterates over all warning-level issues.
    pub fn warnings(&self) -> impl Iterator<Item = &LintIssue> {
        self.issues
            .iter()
            .filter(|i| i.severity == LintSeverity::Warning)
    }

    /// Iterates over all info-level issues.
    pub fn infos(&self) -> impl Iterator<Item = &LintIssue> {
        self.issues
            .iter()
            .filter(|i| i.severity == LintSeverity::Info)
    }

    /// Returns total count of error-level diagnostics.
    #[must_use]
    pub fn error_count(&self) -> usize {
        self.errors().count()
    }

    /// Returns total count of warning-level diagnostics.
    #[must_use]
    pub fn warning_count(&self) -> usize {
        self.warnings().count()
    }

    /// Returns total count of info-level diagnostics.
    #[must_use]
    pub fn info_count(&self) -> usize {
        self.infos().count()
    }

    /// Returns all issues matching the specified category.
    #[must_use]
    pub fn issues_by_category(&self, cat: LintCategory) -> Vec<&LintIssue> {
        self.issues.iter().filter(|i| i.category == cat).collect()
    }

    /// Returns all issues associated with a specific rule name.
    #[must_use]
    pub fn issues_for_rule(&self, name: &str) -> Vec<&LintIssue> {
        self.issues
            .iter()
            .filter(|i| i.rule_name.as_deref() == Some(name))
            .collect()
    }
}

impl fmt::Display for LintReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "Lint Report: {} error(s), {} warning(s), {} info(s)",
            self.error_count(),
            self.warning_count(),
            self.info_count()
        )?;
        for issue in &self.issues {
            writeln!(f, "  - {issue}")?;
            if let Some(sugg) = &issue.suggestion {
                writeln!(f, "    Suggestion: {sugg}")?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_filtering_and_counts() {
        let i1 = LintIssue::new(
            LintSeverity::Error,
            LintCategory::SyntaxError,
            None,
            Some(1),
            None,
            "Parse error",
        );
        let i2 = LintIssue::new(
            LintSeverity::Warning,
            LintCategory::EmptyAction,
            Some("R1".into()),
            Some(2),
            None,
            "Empty action",
        );

        let report = LintReport::new(vec![i1, i2]);
        assert_eq!(report.error_count(), 1);
        assert_eq!(report.warning_count(), 1);
        assert_eq!(report.info_count(), 0);
        assert!(report.has_errors());
        assert_eq!(report.issues_for_rule("R1").len(), 1);
    }
}
