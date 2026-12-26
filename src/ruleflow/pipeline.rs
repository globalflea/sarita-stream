// Copyright (c) 2026 the Sarita project authors

//! Multi-stage rule execution pipeline orchestrating knowledge stratification across discrete stages.

use crate::engine::{ConflictResolver, RuleEngine};
use crate::model::DataContext;
use crate::ruleflow::error::RuleflowError;
use crate::ruleflow::stage::PipelineStage;

/// Multi-stage, decoupled rule execution pipeline orchestrating knowledge stratification.
///
/// Evaluates an ordered sequence of [`PipelineStage`] instances against a shared [`DataContext`].
/// Enforces formal contract invariants via pre-conditions and post-conditions, and supports
/// early short-circuit termination when rules invoke `Complete()`.
#[derive(Debug, Clone, Default)]
pub struct RuleflowPipeline {
    stages: Vec<PipelineStage>,
}

impl RuleflowPipeline {
    /// Creates a new empty ruleflow pipeline.
    #[must_use]
    pub fn new() -> Self {
        Self { stages: Vec::new() }
    }

    /// Appends a stage in-place to the pipeline.
    pub fn add_stage(&mut self, stage: PipelineStage) {
        self.stages.push(stage);
    }

    /// Fluent builder method returning a new pipeline with the specified stage appended.
    #[must_use]
    pub fn with_stage(mut self, stage: PipelineStage) -> Self {
        self.stages.push(stage);
        self
    }

    /// Returns the total number of stages in the pipeline.
    #[must_use]
    pub fn stage_count(&self) -> usize {
        self.stages.len()
    }

    /// Returns `true` if the pipeline contains zero stages.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.stages.is_empty()
    }

    /// Returns a borrowed slice of the configured pipeline stages.
    #[must_use]
    pub fn stages(&self) -> &[PipelineStage] {
        &self.stages
    }

    /// Searches for a stage by its human-readable name.
    #[must_use]
    pub fn find_stage(&self, name: &str) -> Option<&PipelineStage> {
        self.stages.iter().find(|s| s.name() == name)
    }

    /// Executes the pipeline sequentially across all stages using the provided [`RuleEngine`].
    ///
    /// # Lifecycle Execution Order per Stage
    /// 1. **Early Termination Check**: If `context.is_complete()` is flagged, halts immediately.
    /// 2. **Pre-Condition Evaluation**: If the stage defines a pre-condition:
    ///    - Returns `Ok(true)`: proceeds to evaluation.
    ///    - Returns `Ok(false)`: skips the stage cooperatively.
    ///    - Returns `Err(reason)`: halts with [`RuleflowError::PreconditionFailed`].
    /// 3. **Stage Rule Inference**: Evaluates the stage's [`KnowledgeBase`](crate::engine::KnowledgeBase).
    ///    On engine error, halts with [`RuleflowError::StageExecutionFailed`].
    /// 4. **Post-Condition Invariant Check**: If the stage defines a post-condition:
    ///    - Returns `Ok(true)`: stage successfully committed.
    ///    - Returns `Ok(false)` or `Err(reason)`: halts with [`RuleflowError::InvariantFailed`].
    ///
    /// # Errors
    /// Returns [`RuleflowError`] if any stage fails precondition evaluation, engine execution,
    /// or post-condition invariant verification.
    pub fn execute_sync<R: ConflictResolver>(
        &self,
        context: &mut DataContext,
        engine: &RuleEngine<R>,
    ) -> Result<(), RuleflowError> {
        for (index, stage) in self.stages.iter().enumerate() {
            if context.is_complete() {
                break;
            }

            match stage.evaluate_precondition(context) {
                Ok(true) => {}
                Ok(false) => continue,
                Err(reason) => {
                    return Err(RuleflowError::PreconditionFailed {
                        stage_index: index,
                        stage_name: stage.name().to_string(),
                        reason,
                    });
                }
            }

            if let Err(source) = engine.execute(stage.knowledge_base(), context) {
                return Err(RuleflowError::StageExecutionFailed {
                    stage_index: index,
                    stage_name: stage.name().to_string(),
                    source,
                });
            }

            match stage.evaluate_postcondition(context) {
                Ok(true) => {}
                Ok(false) => {
                    return Err(RuleflowError::InvariantFailed {
                        stage_index: index,
                        stage_name: stage.name().to_string(),
                        reason: "Post-condition check returned false".to_string(),
                    });
                }
                Err(reason) => {
                    return Err(RuleflowError::InvariantFailed {
                        stage_index: index,
                        stage_name: stage.name().to_string(),
                        reason,
                    });
                }
            }
        }

        Ok(())
    }

    /// Asynchronously executes the pipeline across all stages.
    ///
    /// Yields cooperatively between stages to preserve async cancellation safety.
    ///
    /// # Errors
    /// Returns [`RuleflowError`] on stage failure.
    #[cfg(feature = "runtime")]
    pub async fn execute<R: ConflictResolver>(
        &self,
        context: &mut DataContext,
        engine: &RuleEngine<R>,
    ) -> Result<(), RuleflowError> {
        for (index, stage) in self.stages.iter().enumerate() {
            tokio::task::yield_now().await;

            if context.is_complete() {
                break;
            }

            match stage.evaluate_precondition(context) {
                Ok(true) => {}
                Ok(false) => continue,
                Err(reason) => {
                    return Err(RuleflowError::PreconditionFailed {
                        stage_index: index,
                        stage_name: stage.name().to_string(),
                        reason,
                    });
                }
            }

            if let Err(source) = engine.execute(stage.knowledge_base(), context) {
                return Err(RuleflowError::StageExecutionFailed {
                    stage_index: index,
                    stage_name: stage.name().to_string(),
                    source,
                });
            }

            match stage.evaluate_postcondition(context) {
                Ok(true) => {}
                Ok(false) => {
                    return Err(RuleflowError::InvariantFailed {
                        stage_index: index,
                        stage_name: stage.name().to_string(),
                        reason: "Post-condition check returned false".to_string(),
                    });
                }
                Err(reason) => {
                    return Err(RuleflowError::InvariantFailed {
                        stage_index: index,
                        stage_name: stage.name().to_string(),
                        reason,
                    });
                }
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::KnowledgeBase;

    #[test]
    fn test_pipeline_builder_and_accessors() {
        let mut pipeline = RuleflowPipeline::new();
        assert!(pipeline.is_empty());
        assert_eq!(pipeline.stage_count(), 0);

        let stage1 = PipelineStage::new("Stage1", KnowledgeBase::new());
        let stage2 = PipelineStage::new("Stage2", KnowledgeBase::new());

        pipeline.add_stage(stage1);
        pipeline = pipeline.with_stage(stage2);

        assert_eq!(pipeline.stage_count(), 2);
        assert!(!pipeline.is_empty());
        assert!(pipeline.find_stage("Stage1").is_some());
        assert!(pipeline.find_stage("Stage2").is_some());
        assert!(pipeline.find_stage("NonExistent").is_none());
    }
}
