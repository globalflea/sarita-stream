// Copyright (c) 2026 the Sarita project authors

//! In-memory thread-safe repository for loaded and compiled `KnowledgeBases`.

#![allow(clippy::missing_panics_doc, clippy::missing_errors_doc)]

use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock};

use crate::decision_table::{
    DecisionTableCompiler, DecisionTableConfiguration, DecisionTableHitPolicy,
};
use crate::engine::KnowledgeBase;
use crate::error::StreamError;
use crate::parser::parse_rules;

/// Summary information describing a registered ruleset.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RulesetSummary {
    /// Identifier name of the ruleset.
    pub name: String,
    /// Semantic version string.
    pub version: String,
    /// Number of compiled rules contained in the ruleset.
    pub rule_count: usize,
    /// List of rule names.
    pub rules: Vec<String>,
}

/// Detailed rule inspection entry.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RuleDetail {
    /// Name of the rule.
    pub name: String,
    /// Rule description string.
    pub description: String,
    /// Integer execution priority salience.
    pub salience: i64,
    /// Optional agenda group partitioning.
    pub agenda_group: Option<String>,
}

struct ManagedRuleset {
    version: String,
    kb: Arc<KnowledgeBase>,
}

/// Thread-safe in-memory registry for compiled [`KnowledgeBase`] instances.
#[derive(Default)]
pub struct RulesetRepository {
    rulesets: RwLock<HashMap<String, ManagedRuleset>>,
}

impl RulesetRepository {
    /// Creates an empty ruleset repository.
    #[must_use]
    pub fn new() -> Self {
        Self {
            rulesets: RwLock::new(HashMap::new()),
        }
    }

    /// Compiles raw GRL script and registers the resulting ruleset under `name`.
    ///
    /// # Errors
    /// Returns [`StreamError`] if parsing fails.
    pub fn register_grl(
        &self,
        name: &str,
        grl: &str,
        version: &str,
    ) -> Result<Arc<KnowledgeBase>, StreamError> {
        let rules = parse_rules(grl)?;
        let mut kb = KnowledgeBase::new();
        for rule in rules {
            kb.add_rule(rule);
        }

        let arc = Arc::new(kb);
        self.rulesets
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                name.to_string(),
                ManagedRuleset {
                    version: version.to_string(),
                    kb: Arc::clone(&arc),
                },
            );
        Ok(arc)
    }

    /// Compiles a CSV Decision Table and registers the resulting ruleset under `name`.
    ///
    /// # Errors
    /// Returns [`StreamError`] if compilation fails.
    pub fn register_decision_table(
        &self,
        name: &str,
        csv: &str,
        default_salience: Option<i64>,
        default_agenda_group: Option<String>,
        hit_policy: Option<DecisionTableHitPolicy>,
    ) -> Result<Arc<KnowledgeBase>, StreamError> {
        let mut config = DecisionTableConfiguration::new().with_table_name(name);
        if let Some(s) = default_salience {
            config = config.with_salience(s);
        }
        if let Some(ag) = default_agenda_group {
            config = config.with_agenda_group(ag);
        }
        if let Some(hp) = hit_policy {
            config = config.with_hit_policy(hp);
        }

        let rules = DecisionTableCompiler::compile_csv(csv, &config)?;
        let mut kb = KnowledgeBase::new();
        for rule in rules {
            kb.add_rule(rule);
        }

        let arc = Arc::new(kb);
        self.rulesets
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                name.to_string(),
                ManagedRuleset {
                    version: "1.0.0".to_string(),
                    kb: Arc::clone(&arc),
                },
            );
        Ok(arc)
    }

    /// Looks up a registered ruleset by name.
    #[must_use]
    pub fn get(&self, name: &str) -> Option<Arc<KnowledgeBase>> {
        self.rulesets
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(name)
            .map(|m| Arc::clone(&m.kb))
    }

    /// Looks up ruleset version string by name.
    #[must_use]
    pub fn get_version(&self, name: &str) -> Option<String> {
        self.rulesets
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .get(name)
            .map(|m| m.version.clone())
    }

    /// Returns summaries of all currently registered rulesets.
    #[must_use]
    pub fn list(&self) -> Vec<RulesetSummary> {
        let guard = self.rulesets.read().unwrap_or_else(PoisonError::into_inner);
        let mut summaries: Vec<_> = guard
            .iter()
            .map(|(name, m)| RulesetSummary {
                name: name.clone(),
                version: m.version.clone(),
                rule_count: m.kb.rules().len(),
                rules: m.kb.rules().iter().map(|r| r.name.clone()).collect(),
            })
            .collect();
        summaries.sort_by(|a, b| a.name.cmp(&b.name));
        summaries
    }

    /// Unloads and removes a registered ruleset.
    pub fn remove(&self, name: &str) -> bool {
        self.rulesets
            .write()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(name)
            .is_some()
    }

    /// Returns the total number of registered rulesets.
    #[must_use]
    pub fn count(&self) -> usize {
        self.rulesets
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }
}
