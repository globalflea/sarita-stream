// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Core forward-chaining inference engine executing rule cycles against working memory.

use crate::ast::rule::RuleEntry;
use crate::engine::conflict::{ConflictResolver, SalienceResolver};
use crate::engine::engine_eval::run_inference_loop;
use crate::engine::working_memory::WorkingMemory;
use crate::error::Result;
use crate::model::data_context::DataContext;
use crate::schema::FactSchema;
use crate::telemetry::{
    ExecutionReport, RuleEventListener, SubscriptionToken, TelemetryDispatcher,
};
use std::sync::{Arc, Mutex};

/// High-level catalog of parsed rules and associated working memory.
#[derive(Debug, Clone, Default)]
pub struct KnowledgeBase {
    rules: Vec<RuleEntry>,
    working_memory: WorkingMemory,
}

impl KnowledgeBase {
    /// Creates a new, empty knowledge base.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a rule entry to the knowledge base, replacing any existing rule with the same name,
    /// and indexes its variable dependencies.
    pub fn add_rule(&mut self, rule: RuleEntry) {
        if let Some(pos) = self.rules.iter().position(|r| r.name == rule.name) {
            self.rules[pos] = rule;
        } else {
            self.rules.push(rule);
        }
        self.working_memory.index_rules(&self.rules);
    }

    /// Returns a slice of all registered rules.
    #[must_use]
    pub fn rules(&self) -> &[RuleEntry] {
        &self.rules
    }

    /// Returns the total number of rules registered in this knowledge base.
    #[must_use]
    pub fn rule_count(&self) -> usize {
        self.rules.len()
    }

    /// Returns a reference to the internal working memory index.
    #[must_use]
    pub const fn working_memory(&self) -> &WorkingMemory {
        &self.working_memory
    }

    /// Creates a fresh working memory index in $O(1)$ by cloning the pre-indexed working memory.
    #[must_use]
    pub fn create_working_memory(&self) -> WorkingMemory {
        self.working_memory.clone()
    }
}

/// Production rule engine evaluating rules against a data context until quiescence.
#[derive(Clone)]
pub struct RuleEngine<R: ConflictResolver = SalienceResolver> {
    max_cycles: usize,
    conflict_resolver: R,
    dispatcher: Arc<TelemetryDispatcher>,
    last_report: Arc<Mutex<Option<ExecutionReport>>>,
}

impl Default for RuleEngine<SalienceResolver> {
    fn default() -> Self {
        Self {
            max_cycles: 5000,
            conflict_resolver: SalienceResolver,
            dispatcher: Arc::new(TelemetryDispatcher::new()),
            last_report: Arc::new(Mutex::new(None)),
        }
    }
}

impl RuleEngine<SalienceResolver> {
    /// Creates a new rule engine with default cycle limits and salience conflict resolution.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
}

impl<R: ConflictResolver> RuleEngine<R> {
    /// Configures the maximum cycle limit for infinite loop prevention.
    #[must_use]
    pub fn with_max_cycles(mut self, max_cycles: usize) -> Self {
        self.max_cycles = max_cycles;
        self
    }

    /// Enables or disables execution trace recording.
    #[must_use]
    pub fn with_tracing(self, enabled: bool) -> Self {
        self.dispatcher.set_tracing(enabled);
        self
    }

    /// Registers a rule event listener during builder construction.
    #[must_use]
    pub fn with_listener(self, listener: Arc<dyn RuleEventListener>) -> Self {
        self.dispatcher.add_listener(listener);
        self
    }

    /// Registers an observer to receive engine telemetry, evaluation, and mutation callbacks.
    pub fn add_listener(&self, listener: Arc<dyn RuleEventListener>) -> SubscriptionToken {
        self.dispatcher.add_listener(listener)
    }

    /// Unregisters a previously registered telemetry observer.
    pub fn remove_listener(&self, token: SubscriptionToken) -> bool {
        self.dispatcher.remove_listener(token)
    }

    /// Returns a copy of the most recent execution report.
    #[must_use]
    pub fn last_execution_report(&self) -> Option<ExecutionReport> {
        self.last_report
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Configures a custom conflict resolution strategy.
    #[must_use]
    pub fn with_conflict_resolver<R2: ConflictResolver>(self, resolver: R2) -> RuleEngine<R2> {
        RuleEngine {
            max_cycles: self.max_cycles,
            conflict_resolver: resolver,
            dispatcher: self.dispatcher,
            last_report: self.last_report,
        }
    }

    /// Executes the inference cycle against the knowledge base and data context.
    ///
    /// # Errors
    ///
    /// Returns [`StreamError::MaxCycleExceeded`](crate::error::StreamError::MaxCycleExceeded)
    /// if evaluations exceed limit, or evaluation error if conditions fail.
    pub fn execute(
        &self,
        kb: &KnowledgeBase,
        context: &mut DataContext,
    ) -> Result<ExecutionReport> {
        let mut wm = kb.create_working_memory();
        self.execute_rules(kb.rules(), &mut wm, context)
    }

    /// Validates context facts against a schema before executing the inference cycle.
    ///
    /// # Errors
    ///
    /// Returns [`StreamError::SchemaViolation`](crate::error::StreamError::SchemaViolation)
    /// if context violates the schema contract.
    pub fn execute_with_schema(
        &self,
        kb: &KnowledgeBase,
        context: &mut DataContext,
        schema: &FactSchema,
    ) -> Result<ExecutionReport> {
        schema.validate_or_throw(context)?;
        self.execute(kb, context)
    }

    /// Executes rules across an ordered sequence of partitioned agenda groups.
    ///
    /// Halts early if a rule fires `Complete()`.
    ///
    /// # Errors
    ///
    /// Returns [`StreamError::MaxCycleExceeded`](crate::error::StreamError::MaxCycleExceeded)
    /// if cycle limit is exceeded during any stage.
    pub fn execute_agenda(
        &self,
        kb: &KnowledgeBase,
        context: &mut DataContext,
        agenda_sequence: &[&str],
    ) -> Result<ExecutionReport> {
        let mut total_cycles = 0;
        let mut all_fired_rules = Vec::new();
        let mut all_traces = Vec::new();
        let mut total_duration = 0.0;

        for &stage in agenda_sequence {
            if context.is_complete() {
                break;
            }
            let stage_rules: Vec<RuleEntry> = kb
                .rules()
                .iter()
                .filter(|r| r.agenda_group == stage)
                .cloned()
                .collect();
            if !stage_rules.is_empty() {
                let mut wm = WorkingMemory::new();
                wm.index_rules(&stage_rules);
                let report = self.execute_rules(&stage_rules, &mut wm, context)?;
                total_cycles += report.total_cycles;
                total_duration += report.duration_seconds;
                all_fired_rules.extend(report.fired_rules);
                all_traces.extend(report.traces);
            }
        }

        let combined = ExecutionReport {
            total_cycles,
            duration_seconds: total_duration,
            traces: all_traces,
            fired_rules: all_fired_rules,
        };
        *self
            .last_report
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(combined.clone());
        Ok(combined)
    }

    /// Core forward-chaining inference loop evaluating rules against working memory until quiescence.
    ///
    /// # Errors
    ///
    /// Returns [`StreamError::MaxCycleExceeded`](crate::error::StreamError::MaxCycleExceeded)
    /// if cycle limit is exceeded.
    pub fn execute_rules(
        &self,
        rules: &[RuleEntry],
        working_memory: &mut WorkingMemory,
        context: &mut DataContext,
    ) -> Result<ExecutionReport> {
        let report = run_inference_loop(
            rules,
            working_memory,
            context,
            &self.conflict_resolver,
            self.max_cycles,
            &self.dispatcher,
        )?;
        *self
            .last_report
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(report.clone());
        Ok(report)
    }

    /// Executes a [`RuleflowPipeline`](crate::ruleflow::RuleflowPipeline) synchronously across all stages.
    ///
    /// # Errors
    /// Returns [`RuleflowError`](crate::ruleflow::RuleflowError) if precondition, execution,
    /// or postcondition verification fails.
    pub fn execute_pipeline(
        &self,
        pipeline: &crate::ruleflow::RuleflowPipeline,
        context: &mut DataContext,
    ) -> std::result::Result<(), crate::ruleflow::RuleflowError> {
        pipeline.execute_sync(context, self)
    }

    /// Evaluates candidate rule conditions concurrently across tasks.
    ///
    /// # Errors
    /// Returns [`StreamError::EvaluationError`](crate::error::StreamError::EvaluationError)
    /// if expression evaluation fails.
    #[cfg(feature = "runtime")]
    pub async fn evaluate_candidates_parallel(
        &self,
        rules: &[RuleEntry],
        working_memory: &mut WorkingMemory,
        context: &DataContext,
    ) -> Result<Vec<RuleEntry>> {
        crate::engine::engine_parallel::evaluate_candidates_parallel(
            rules,
            working_memory,
            context,
            &self.dispatcher,
        )
        .await
    }
}
