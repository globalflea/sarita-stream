// Copyright (c) 2026 the Sarita project authors

//! Configuration parameters and hit policies for decision table compilation.

/// The evaluation policy governing how a decision table executes matching rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DecisionTableHitPolicy {
    /// Rules execute in priority (salience) order; multiple matching rows may fire.
    #[default]
    RuleOrder,
    /// Alias for [`Self::RuleOrder`]: all matching rows fire and collect their actions.
    Collect,
    /// Only the first matching rule in row/salience order fires (`Retract` + `Complete()` appended).
    FirstMatch,
    /// Alias for [`Self::FirstMatch`]: decreasing row salience with `Retract` + `Complete()`.
    First,
}

impl DecisionTableHitPolicy {
    /// Returns `true` if this policy halts after the first matching row fires.
    #[must_use]
    pub const fn is_first_hit(self) -> bool {
        matches!(self, Self::FirstMatch | Self::First)
    }
}

/// Configuration options for compiling tabular decision matrices into executable rule definitions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionTableConfiguration {
    /// The prefix used when generating identifiers for compiled rules.
    pub table_name: String,
    /// Default agenda group assigned to generated rules.
    pub default_agenda_group: String,
    /// Default salience (priority) assigned to generated rules.
    pub default_salience: i64,
    /// Hit policy controlling single vs multi-match execution.
    pub hit_policy: DecisionTableHitPolicy,
}

impl Default for DecisionTableConfiguration {
    fn default() -> Self {
        Self {
            table_name: "DecisionTable".to_string(),
            default_agenda_group: "MAIN".to_string(),
            default_salience: 0,
            hit_policy: DecisionTableHitPolicy::RuleOrder,
        }
    }
}

impl DecisionTableConfiguration {
    /// Creates a decision table configuration with default options.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the base table name prefix.
    #[must_use]
    pub fn with_table_name(mut self, name: impl Into<String>) -> Self {
        self.table_name = name.into();
        self
    }

    /// Sets the default agenda group.
    #[must_use]
    pub fn with_agenda_group(mut self, group: impl Into<String>) -> Self {
        self.default_agenda_group = group.into();
        self
    }

    /// Sets the default salience.
    #[must_use]
    pub const fn with_salience(mut self, salience: i64) -> Self {
        self.default_salience = salience;
        self
    }

    /// Sets the hit policy.
    #[must_use]
    pub const fn with_hit_policy(mut self, policy: DecisionTableHitPolicy) -> Self {
        self.hit_policy = policy;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configuration_defaults_and_builders() {
        let cfg = DecisionTableConfiguration::new()
            .with_table_name("Pricing")
            .with_agenda_group("PRICING_GROUP")
            .with_salience(50)
            .with_hit_policy(DecisionTableHitPolicy::FirstMatch);

        assert_eq!(cfg.table_name, "Pricing");
        assert_eq!(cfg.default_agenda_group, "PRICING_GROUP");
        assert_eq!(cfg.default_salience, 50);
        assert_eq!(cfg.hit_policy, DecisionTableHitPolicy::FirstMatch);
        assert!(DecisionTableHitPolicy::First.is_first_hit());
        assert!(!DecisionTableHitPolicy::Collect.is_first_hit());
    }
}
