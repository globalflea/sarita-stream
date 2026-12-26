// Copyright (c) 2026 the Sarita project authors

//! Integration tests for static rule linting, conflict detection, and reference bug fixes.

use sarita_stream::prelude::*;

#[test]
fn linter_detects_syntax_errors_with_recovery() {
    let script = "\
rule ValidRule {
    when
        User.Age >= 18
    then
        User.Eligible = true;
}

rule BrokenRule
    when
        User.Age <
    then
        User.Eligible = false;
";
    let linter = RuleLinter::new();
    let report = linter.lint_source(script);

    assert!(report.has_errors());
    assert!(!report.is_clean());
    let syntax_issues = report.issues_by_category(LintCategory::SyntaxError);
    assert!(!syntax_issues.is_empty());
}

#[test]
fn linter_detects_single_rule_anomalies() {
    let script = "\
rule EmptyThen {
    when
        User.Active == true
    then
}

rule AlwaysTrue {
    when
        true
    then
        User.Active = true;
}

rule ConstantCmp {
    when
        10 > 20
    then
        User.Flag = 1;
}

rule InternalConflict {
    when
        User.Score > 50
    then
        User.Status = \"Gold\";
        User.Status = \"Silver\";
}

rule DupAction {
    when
        User.Score > 50
    then
        User.Status = \"Gold\";
        User.Status = \"Gold\";
}

rule BadRetract {
    when
        User.Active == true
    then
        Retract(\"NonExistentRule\");
}

rule NegSalience salience -10 {
    when
        User.Active == true
    then
        User.Pending = false;
}
";
    let linter = RuleLinter::new();
    let report = linter.lint_source(script);

    assert!(
        !report
            .issues_by_category(LintCategory::EmptyAction)
            .is_empty()
    );
    assert!(
        !report
            .issues_by_category(LintCategory::TautologicalCondition)
            .is_empty()
    );
    assert!(
        !report
            .issues_by_category(LintCategory::ConstantComparison)
            .is_empty()
    );
    assert!(
        !report
            .issues_by_category(LintCategory::InternalActionConflict)
            .is_empty()
    );
    assert!(
        !report
            .issues_by_category(LintCategory::DuplicateAction)
            .is_empty()
    );
    assert!(
        !report
            .issues_by_category(LintCategory::MismatchedRetract)
            .is_empty()
    );
    assert!(
        !report
            .issues_by_category(LintCategory::NegativeSalience)
            .is_empty()
    );
}

#[test]
fn linter_detects_pairwise_anomalies() {
    let script = "\
rule SameName {
    when
        X == 1
    then
        Y = 1;
}

rule SameName {
    when
        X == 2
    then
        Y = 2;
}

rule RedundantA salience 10 {
    when
        X == 10
    then
        Y = 10;
}

rule RedundantB salience 10 {
    when
        X == 10
    then
        Y = 10;
}

rule ConflictA {
    when
        Tier == \"Gold\"
    then
        Discount = 0.10;
}

rule ConflictB {
    when
        Tier == \"Gold\"
    then
        Discount = 0.25;
}
";
    let linter = RuleLinter::new();
    let report = linter.lint_source(script);

    assert!(
        !report
            .issues_by_category(LintCategory::DuplicateRule)
            .is_empty()
    );
    assert!(
        !report
            .issues_by_category(LintCategory::RedundantRule)
            .is_empty()
    );
    assert!(
        !report
            .issues_by_category(LintCategory::ConflictingAction)
            .is_empty()
    );
}

#[test]
fn ref_bug_015_shadowed_rule_detected_regardless_of_order() {
    // The shadowed rule must also be found if LowPriority appears BEFORE HighPriority!
    let script_low_first = "\
rule LowPriority salience 50 {
    when
        Customer.Points > 1000
    then
        Customer.Tier = \"Gold\";
}

rule HighPriority salience 100 {
    when
        Customer.Points > 1000
    then
        Customer.Tier = \"Diamond\";
        Retract(\"LowPriority\");
}
";
    let linter = RuleLinter::new();
    let report = linter.lint_source(script_low_first);

    let shadow_issues = report.issues_by_category(LintCategory::ShadowedRule);
    assert_eq!(
        shadow_issues.len(),
        1,
        "Must detect shadowed rule even when low salience is first"
    );
    assert_eq!(shadow_issues[0].rule_name.as_deref(), Some("LowPriority"));
}

#[test]
fn ref_bug_016_inverted_clauses_and_strict_boundary_contradictions() {
    // 1. Inverted order: 10 < Count && 5 > Count
    let script_inverted = "\
rule InvertedContradiction {
    when
        10 < Cart.Count && 5 > Cart.Count
    then
        Cart.Valid = false;
}
";
    let linter = RuleLinter::new();
    let report_inverted = linter.lint_source(script_inverted);
    let dead_issues_inv = report_inverted.issues_by_category(LintCategory::DeadCondition);
    assert_eq!(
        dead_issues_inv.len(),
        1,
        "Must detect contradiction with inverted clauses"
    );

    // 2. Strict boundary contradiction: Count > 10 && Count < 10
    let script_boundary = "\
rule StrictBoundaryContradiction {
    when
        Cart.Count > 10 && Cart.Count < 10
    then
        Cart.Valid = false;
}
";
    let report_boundary = linter.lint_source(script_boundary);
    let dead_issues_bound = report_boundary.issues_by_category(LintCategory::DeadCondition);
    assert_eq!(
        dead_issues_bound.len(),
        1,
        "Must detect strict boundary contradiction"
    );
}

#[test]
fn linter_detects_uninitialized_and_dead_local_variables_and_recognizes_builtins() {
    let script = r#"
rule LocalVarAnomalies salience 500 {
    when
        HaversineDistance(Lat1, Lon1, Lat2, Lon2) > 10.0 && Sin(Angle) > 0.0
    then
        local $unused = 42;
        Result = $uninit + 1;
        SetTimer("watchdog", 30, "Timeout");
        Retract("LocalVarAnomalies");
}
"#;
    let linter = RuleLinter::new();
    let report = linter.lint_source(script);

    assert_eq!(
        report
            .issues_by_category(LintCategory::UnknownFunction)
            .len(),
        0,
        "Built-in spatial, math, and timer functions must not be flagged as UnknownFunction"
    );
    assert_eq!(
        report
            .issues_by_category(LintCategory::UninitializedVariable)
            .len(),
        1
    );
    assert_eq!(
        report
            .issues_by_category(LintCategory::DeadLocalVariable)
            .len(),
        1
    );
}
