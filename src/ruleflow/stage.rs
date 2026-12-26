// Copyright (c) 2026 the Sarita project authors

//! Execution stages within a multi-tier hierarchical ruleflow pipeline.

use crate::engine::KnowledgeBase;
use crate::model::DataContext;
use std::fmt;
use std::sync::Arc;

/// Type alias for stage predicate closures returning `Ok(true)` to execute, `Ok(false)` to skip,
/// or `Err(reason)` on failure.
pub type StageCondition = Arc<dyn Fn(&DataContext) -> Result<bool, String> + Send + Sync>;

/// An isolated execution stage within a multi-tier [`super::RuleflowPipeline`].
#[derive(Clone)]
pub struct PipelineStage {
    /// Descriptive name of the stage (e.g., `"Normalization"`, `"FeatureExtraction"`).
    pub(crate) name: String,
    /// The isolated rule repository evaluated during this stage.
    pub(crate) knowledge_base: KnowledgeBase,
    /// Optional pre-condition closure evaluated before stage execution.
    /// If returns `Ok(false)`, the stage is skipped cooperatively.
    pub(crate) pre_condition: Option<StageCondition>,
    /// Optional post-condition invariant closure validating output facts.
    /// If returns `Ok(false)` or `Err(reason)`, execution halts with an invariant error.
    pub(crate) post_condition: Option<StageCondition>,
}

impl PipelineStage {
    /// Creates a new pipeline stage with the given name and knowledge base.
    #[must_use]
    pub fn new(name: impl Into<String>, knowledge_base: KnowledgeBase) -> Self {
        Self {
            name: name.into(),
            knowledge_base,
            pre_condition: None,
            post_condition: None,
        }
    }

    /// Attaches an optional pre-condition closure evaluated before stage inference.
    ///
    /// The closure receives an immutable reference to [`DataContext`]:
    /// - Returns `Ok(true)` to proceed with stage execution.
    /// - Returns `Ok(false)` to skip this stage cooperatively.
    /// - Returns `Err(reason)` if precondition verification fails fatally.
    #[must_use]
    pub fn with_precondition<F>(mut self, precondition: F) -> Self
    where
        F: Fn(&DataContext) -> Result<bool, String> + Send + Sync + 'static,
    {
        self.pre_condition = Some(Arc::new(precondition));
        self
    }

    /// Attaches an optional post-condition closure validating invariants after stage inference.
    ///
    /// The closure receives an immutable reference to the mutated [`DataContext`]:
    /// - Returns `Ok(true)` if all post-condition invariants hold.
    /// - Returns `Ok(false)` or `Err(reason)` to halt the pipeline with an invariant failure.
    #[must_use]
    pub fn with_postcondition<F>(mut self, postcondition: F) -> Self
    where
        F: Fn(&DataContext) -> Result<bool, String> + Send + Sync + 'static,
    {
        self.post_condition = Some(Arc::new(postcondition));
        self
    }

    /// Returns the descriptive name of the stage.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns a borrowed reference to the stage's isolated knowledge base.
    #[must_use]
    pub fn knowledge_base(&self) -> &KnowledgeBase {
        &self.knowledge_base
    }

    /// Evaluates the pre-condition for this stage, if present.
    ///
    /// # Errors
    /// Returns `Err(reason)` if the pre-condition evaluation fails.
    pub fn evaluate_precondition(&self, context: &DataContext) -> Result<bool, String> {
        match &self.pre_condition {
            Some(pred) => pred(context),
            None => Ok(true),
        }
    }

    /// Evaluates the post-condition invariant for this stage, if present.
    ///
    /// # Errors
    /// Returns `Err(reason)` if the post-condition verification fails.
    pub fn evaluate_postcondition(&self, context: &DataContext) -> Result<bool, String> {
        match &self.post_condition {
            Some(post) => post(context),
            None => Ok(true),
        }
    }
}

impl fmt::Debug for PipelineStage {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PipelineStage")
            .field("name", &self.name)
            .field("rule_count", &self.knowledge_base.rule_count())
            .field("has_precondition", &self.pre_condition.is_some())
            .field("has_postcondition", &self.post_condition.is_some())
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::FactValue;

    #[test]
    fn test_stage_construction_and_accessors() {
        let kb = KnowledgeBase::new();
        let stage = PipelineStage::new("TestStage", kb);
        assert_eq!(stage.name(), "TestStage");
        assert_eq!(stage.knowledge_base().rule_count(), 0);
        assert!(format!("{stage:?}").contains("TestStage"));
    }

    #[test]
    fn test_stage_conditions_evaluation() {
        let kb = KnowledgeBase::new();
        let stage = PipelineStage::new("ConditionStage", kb)
            .with_precondition(|ctx| {
                if ctx.get("ready").and_then(FactValue::as_bool) == Some(true) {
                    Ok(true)
                } else {
                    Ok(false)
                }
            })
            .with_postcondition(|ctx| {
                if ctx.get("result").and_then(FactValue::as_i64) == Some(42) {
                    Ok(true)
                } else {
                    Err("expected result == 42".to_string())
                }
            });

        let mut ctx = DataContext::new();
        assert_eq!(stage.evaluate_precondition(&ctx), Ok(false));

        ctx.insert("ready", true);
        assert_eq!(stage.evaluate_precondition(&ctx), Ok(true));

        assert_eq!(
            stage.evaluate_postcondition(&ctx),
            Err("expected result == 42".to_string())
        );

        ctx.insert("result", 42);
        assert_eq!(stage.evaluate_postcondition(&ctx), Ok(true));
    }
}
