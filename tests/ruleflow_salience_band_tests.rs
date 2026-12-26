// Copyright (c) 2026 the Sarita project authors

//! Integration tests for `SalienceBands` and Knowledge Stratification.

use sarita_stream::prelude::*;

#[test]
fn test_salience_bands_exhaustive_intervals() {
    assert_eq!(
        SalienceBands::tier_for_salience(2000),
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
        SalienceBands::tier_for_salience(750),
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
        SalienceBands::tier_for_salience(500),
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
        SalienceBands::tier_for_salience(200),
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
        SalienceBands::tier_for_salience(-100),
        SalienceTier::SubDirective
    );
}

#[test]
fn test_ref_bug_048_elimination_gapless_classification() {
    // These values must not fall through gaps between ranges to "Sub-Directive"
    assert_eq!(SalienceBands::tier_name(875), "Level 2: Feature Extraction");
    assert_eq!(
        SalienceBands::tier_name(680),
        "Level 3: Situational Synthesis"
    );
    assert_eq!(
        SalienceBands::tier_name(425),
        "Level 4: Executive Directives"
    );
    assert_eq!(SalienceBands::tier_name(1200), "Super-Priority");
    assert_eq!(SalienceBands::tier_name(10), "Sub-Directive");
}

#[test]
fn test_salience_tier_display_and_equality() {
    let t1 = SalienceBands::tier_for_salience(950);
    let t2 = SalienceTier::Normalization;
    assert_eq!(t1, t2);
    assert_eq!(format!("{t1}"), "Level 1: Normalization");
}
