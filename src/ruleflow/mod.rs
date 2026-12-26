// Copyright (c) 2026 the Sarita project authors

//! Hierarchical Rule Sets, Knowledge Stratification & Ruleflow Pipelines.
//!
//! Provides topological salience banding ([`SalienceBands`]), stage execution encapsulation
//! ([`PipelineStage`]), and multi-stage pipeline orchestration ([`RuleflowPipeline`]).

pub mod error;
pub mod pipeline;
pub mod salience_bands;
pub mod stage;

pub use error::RuleflowError;
pub use pipeline::RuleflowPipeline;
pub use salience_bands::{SalienceBands, SalienceTier};
pub use stage::{PipelineStage, StageCondition};
