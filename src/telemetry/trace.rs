// Copyright (c) 2026 the Sarita project authors

//! Execution trace and report data structures for rule evaluation audit trails.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Detailed audit trace of a single winning rule execution cycle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleExecutionTrace {
    /// 1-indexed execution cycle number in which this rule fired.
    pub cycle: u64,
    /// Unique name of the fired rule.
    pub rule_name: String,
    /// Descriptive summary of the rule.
    pub rule_description: String,
    /// Agenda group under which the rule was selected and executed.
    pub agenda_group: String,
    /// Salience (priority) assigned to the rule.
    pub salience: i32,
    /// Condition expression text that triggered the rule.
    pub condition: String,
    /// String representations of all executed actions in the then-block.
    pub actions_fired: Vec<String>,
    /// Names of competing candidate rules matching the cycle that lost conflict resolution.
    pub competing_candidates: Vec<String>,
    /// Milliseconds since UNIX epoch when this rule fired.
    pub timestamp_millis: i64,
}

impl fmt::Display for RuleExecutionTrace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let candidates_str = if self.competing_candidates.is_empty() {
            "None".to_string()
        } else {
            self.competing_candidates.join(", ")
        };
        write!(
            f,
            "[Cycle {}] [Stage: {}] Rule: '{}' (Salience: {})\n  ├── Triggered By: {}\n  ├── Actions:      {}\n  └── Candidates:   {}",
            self.cycle,
            self.agenda_group,
            self.rule_name,
            self.salience,
            self.condition,
            self.actions_fired.join(", "),
            candidates_str
        )
    }
}

/// Comprehensive execution report populated during inference.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ExecutionReport {
    /// Total number of evaluation and activation cycles performed by the engine.
    pub total_cycles: u64,
    /// Total elapsed wall-clock duration of the engine run, in seconds.
    pub duration_seconds: f64,
    /// Chronological list of individual rule firing traces.
    pub traces: Vec<RuleExecutionTrace>,
    /// Chronological list of fired rule names.
    pub fired_rules: Vec<String>,
}

impl ExecutionReport {
    /// Creates a new execution report.
    #[must_use]
    pub fn new(
        total_cycles: u64,
        duration_seconds: f64,
        traces: Vec<RuleExecutionTrace>,
        fired_rules: Vec<String>,
    ) -> Self {
        Self {
            total_cycles,
            duration_seconds,
            traces,
            fired_rules,
        }
    }

    /// Returns the chronological sequence of rule names that fired during execution.
    #[must_use]
    pub fn rule_chain(&self) -> Vec<&str> {
        self.fired_rules.iter().map(String::as_str).collect()
    }
}

impl fmt::Display for ExecutionReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ms = self.duration_seconds * 1000.0;
        writeln!(
            f,
            "=== Sarita Stream Execution Trace ({} rules fired in {} cycles, {:.3}ms) ===",
            self.traces.count(),
            self.total_cycles,
            ms
        )?;
        for trace in &self.traces {
            writeln!(f, "{trace}")?;
        }
        let chain = self.rule_chain().join(" -> ");
        write!(f, "=== Rule Chain: {chain} ===")?;
        Ok(())
    }
}

trait SliceExt {
    fn count(&self) -> usize;
}

impl<T> SliceExt for [T] {
    fn count(&self) -> usize {
        self.len()
    }
}
