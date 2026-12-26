// Copyright (c) 2026 the Sarita project authors

//! Static analysis, multi-error diagnostic recovery, and semantic linting for GRL rulesets.

pub mod analysis;
pub mod engine;
pub mod issue;
mod known_names;
pub mod pairwise;
pub mod report;

pub use engine::RuleLinter;
pub use issue::{LintCategory, LintIssue, LintSeverity};
pub use report::LintReport;
