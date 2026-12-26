// Copyright (c) 2026 the Sarita project authors

//! Strongly-typed error representations for hierarchical ruleflow execution.

use crate::error::StreamError;
use std::fmt;

/// Errors encountered during Ruleflow Pipeline choreography and invariant verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RuleflowError {
    /// Stage pre-condition evaluation failed or returned an error reason.
    PreconditionFailed {
        /// Zero-based index of the stage in the pipeline.
        stage_index: usize,
        /// Human-readable name of the stage.
        stage_name: String,
        /// Specific reason or condition failure description.
        reason: String,
    },

    /// Stage post-condition invariant check failed (asserted truth was violated).
    InvariantFailed {
        /// Zero-based index of the stage in the pipeline.
        stage_index: usize,
        /// Human-readable name of the stage.
        stage_name: String,
        /// Description of the invariant violation.
        reason: String,
    },

    /// The underlying rule engine failed during stage inference.
    StageExecutionFailed {
        /// Zero-based index of the stage in the pipeline.
        stage_index: usize,
        /// Human-readable name of the stage.
        stage_name: String,
        /// The underlying rule engine execution error.
        source: StreamError,
    },

    /// A requested pipeline stage was not found by name.
    StageNotFound {
        /// The missing stage name.
        name: String,
    },
}

impl fmt::Display for RuleflowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PreconditionFailed {
                stage_index,
                stage_name,
                reason,
            } => {
                write!(
                    f,
                    "Ruleflow pre-condition failed at stage [{stage_index}] '{stage_name}': {reason}"
                )
            }
            Self::InvariantFailed {
                stage_index,
                stage_name,
                reason,
            } => {
                write!(
                    f,
                    "Ruleflow post-condition invariant violated at stage [{stage_index}] '{stage_name}': {reason}"
                )
            }
            Self::StageExecutionFailed {
                stage_index,
                stage_name,
                source,
            } => {
                write!(
                    f,
                    "Ruleflow execution aborted at stage [{stage_index}] '{stage_name}': {source}"
                )
            }
            Self::StageNotFound { name } => write!(f, "Stage not found: '{name}'"),
        }
    }
}

impl std::error::Error for RuleflowError {}

impl From<RuleflowError> for StreamError {
    fn from(err: RuleflowError) -> Self {
        StreamError::RuleflowError(err.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_error_display_formatting() {
        let err = RuleflowError::InvariantFailed {
            stage_index: 1,
            stage_name: "FeatureExtraction".to_string(),
            reason: "features.is_speeding was not asserted".to_string(),
        };
        assert_eq!(
            err.to_string(),
            "Ruleflow post-condition invariant violated at stage [1] 'FeatureExtraction': features.is_speeding was not asserted"
        );

        let pre_err = RuleflowError::PreconditionFailed {
            stage_index: 0,
            stage_name: "Normalization".to_string(),
            reason: "missing telemetry raw input".to_string(),
        };
        assert_eq!(
            pre_err.to_string(),
            "Ruleflow pre-condition failed at stage [0] 'Normalization': missing telemetry raw input"
        );

        let exec_err = RuleflowError::StageExecutionFailed {
            stage_index: 2,
            stage_name: "Directives".to_string(),
            source: StreamError::MaxCycleExceeded(5000),
        };
        assert!(exec_err.to_string().contains("Execution cycle limit"));

        let stream_err: StreamError = exec_err.into();
        assert!(matches!(stream_err, StreamError::RuleflowError(_)));
    }
}
