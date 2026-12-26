// Copyright (c) 2026 the Sarita project authors

//! CEP sequence pattern matching, repetition quantifiers, and NFA execution engine.

pub mod match_result;
pub mod matcher;
pub mod parser;
pub mod pattern_def;
pub mod run;
pub mod stage;

pub use match_result::PatternMatch;
pub use matcher::PatternMatcher;
pub use parser::CEPPatternParser;
pub use pattern_def::Pattern;
pub use run::PatternRun;
pub use stage::{NegativeCondition, PatternContiguity, PatternQuantifier, PatternStage};
