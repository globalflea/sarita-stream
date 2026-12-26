// Copyright (c) 2026 the Sarita project authors

//! Standardized topological salience bands enforcing Knowledge Stratification (Fact Pyramid).
//!
//! Categorizes rule salience into four foundational tiers plus super-priority and sub-directive
//! ranges, guaranteeing deterministic, gapless classification across all integer salience values.

use std::fmt;
use std::ops::RangeInclusive;

/// Semantic tier classification within the Knowledge Stratification Fact Pyramid.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum SalienceTier {
    /// Super-priority emergency rules overriding standard agendas (salience > 1000).
    SuperPriority,
    /// Level 1: Data normalization, units conversion, and schema sanitization (900..=1000).
    Normalization,
    /// Level 2: Spatial predicates, signal thresholding, and domain feature extraction (700..=899).
    FeatureExtraction,
    /// Level 3: Multi-factor risk synthesis, situational correlation, and composite threat assessment (450..=699).
    SituationalSynthesis,
    /// Level 4: Strategic executive directives, actuator dispatching, and audit logging (100..=449).
    ExecutiveDirectives,
    /// Sub-directive or background housekeeping rules (salience < 100).
    #[default]
    SubDirective,
}

impl SalienceTier {
    /// Returns the human-readable description of the semantic tier.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::SuperPriority => "Super-Priority",
            Self::Normalization => "Level 1: Normalization",
            Self::FeatureExtraction => "Level 2: Feature Extraction",
            Self::SituationalSynthesis => "Level 3: Situational Synthesis",
            Self::ExecutiveDirectives => "Level 4: Executive Directives",
            Self::SubDirective => "Sub-Directive",
        }
    }
}

impl fmt::Display for SalienceTier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.name())
    }
}

/// Standardized topological salience bands enforcing Knowledge Stratification.
///
/// Guarantees exhaustive, contiguous interval coverage
/// across all integer values without unmapped gaps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SalienceBands;

impl SalienceBands {
    /// Level 1: Data normalization, units conversion, and schema sanitization (900..=1000).
    pub const NORMALIZATION: RangeInclusive<i64> = 900..=1000;

    /// Level 2: Low-level spatial predicates, signal thresholding, and domain feature extraction (700..=899).
    pub const FEATURE_EXTRACTION: RangeInclusive<i64> = 700..=899;

    /// Level 3: Multi-factor risk synthesis, situational correlation, and threat assessment (450..=699).
    pub const SITUATIONAL_SYNTHESIS: RangeInclusive<i64> = 450..=699;

    /// Level 4: Strategic executive directives, actuator dispatching, outbox mutations (100..=449).
    pub const EXECUTIVE_DIRECTIVES: RangeInclusive<i64> = 100..=449;

    /// Maps any integer salience value exhaustively and contiguously to its semantic tier.
    ///
    /// There are no gaps between the ranges: this
    /// function covers every integer value $s \in [`i64::MIN`, `i64::MAX`]$ deterministically.
    #[must_use]
    pub const fn tier_for_salience(salience: i64) -> SalienceTier {
        if salience > 1000 {
            SalienceTier::SuperPriority
        } else if salience >= 900 {
            SalienceTier::Normalization
        } else if salience >= 700 {
            SalienceTier::FeatureExtraction
        } else if salience >= 450 {
            SalienceTier::SituationalSynthesis
        } else if salience >= 100 {
            SalienceTier::ExecutiveDirectives
        } else {
            SalienceTier::SubDirective
        }
    }

    /// Returns the semantic tier name corresponding to a given integer salience value.
    #[must_use]
    pub const fn tier_name(salience: i64) -> &'static str {
        Self::tier_for_salience(salience).name()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_tier_mapping_boundaries() {
        assert_eq!(
            SalienceBands::tier_for_salience(1500),
            SalienceTier::SuperPriority
        );
        assert_eq!(
            SalienceBands::tier_for_salience(1001),
            SalienceTier::SuperPriority
        );
        assert_eq!(
            SalienceBands::tier_for_salience(1000),
            SalienceTier::Normalization
        );
        assert_eq!(
            SalienceBands::tier_for_salience(950),
            SalienceTier::Normalization
        );
        assert_eq!(
            SalienceBands::tier_for_salience(900),
            SalienceTier::Normalization
        );

        assert_eq!(
            SalienceBands::tier_for_salience(899),
            SalienceTier::FeatureExtraction
        );
        assert_eq!(
            SalienceBands::tier_for_salience(800),
            SalienceTier::FeatureExtraction
        );
        assert_eq!(
            SalienceBands::tier_for_salience(700),
            SalienceTier::FeatureExtraction
        );

        assert_eq!(
            SalienceBands::tier_for_salience(699),
            SalienceTier::SituationalSynthesis
        );
        assert_eq!(
            SalienceBands::tier_for_salience(550),
            SalienceTier::SituationalSynthesis
        );
        assert_eq!(
            SalienceBands::tier_for_salience(450),
            SalienceTier::SituationalSynthesis
        );

        assert_eq!(
            SalienceBands::tier_for_salience(449),
            SalienceTier::ExecutiveDirectives
        );
        assert_eq!(
            SalienceBands::tier_for_salience(250),
            SalienceTier::ExecutiveDirectives
        );
        assert_eq!(
            SalienceBands::tier_for_salience(100),
            SalienceTier::ExecutiveDirectives
        );

        assert_eq!(
            SalienceBands::tier_for_salience(99),
            SalienceTier::SubDirective
        );
        assert_eq!(
            SalienceBands::tier_for_salience(0),
            SalienceTier::SubDirective
        );
        assert_eq!(
            SalienceBands::tier_for_salience(-500),
            SalienceTier::SubDirective
        );
    }

    #[test]
    fn test_ref_bug_048_elimination_unmapped_gaps_resolved() {
        // Salience 875, 680, and 425 must not fall through gaps between ranges to "Sub-Directive"!
        assert_eq!(
            SalienceBands::tier_name(875),
            "Level 2: Feature Extraction",
            "Salience 875 must be Feature Extraction, not Sub-Directive"
        );
        assert_eq!(
            SalienceBands::tier_name(680),
            "Level 3: Situational Synthesis",
            "Salience 680 must be Situational Synthesis, not Sub-Directive"
        );
        assert_eq!(
            SalienceBands::tier_name(425),
            "Level 4: Executive Directives",
            "Salience 425 must be Executive Directives, not Sub-Directive"
        );
    }

    #[test]
    fn test_tier_display() {
        assert_eq!(
            format!("{}", SalienceTier::Normalization),
            "Level 1: Normalization"
        );
        assert_eq!(
            format!("{}", SalienceTier::ExecutiveDirectives),
            "Level 4: Executive Directives"
        );
    }
}
