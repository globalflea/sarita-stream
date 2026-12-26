// Copyright (c) 2026 the Sarita project authors

//! Integration tests for CSV parsing and decision table compilation.

use sarita_stream::prelude::*;
use std::collections::HashMap;

#[test]
fn csv_parser_rfc4180_and_ref_bug_014() {
    let csv = "ID,\"  Padded Name  \",Score\n101,\"  VIP Customer  \",95\n102,Normal,80";
    let grid = CSVParser::parse(csv);

    assert_eq!(grid.len(), 3);
    assert_eq!(grid[0][1], "  Padded Name  ");
    assert_eq!(grid[1][1], "  VIP Customer  ");
    assert_eq!(grid[2][1], "Normal");
}

#[test]
fn direct_headers_table_compilation_and_execution() {
    let csv = "\
RuleName, Age >=, Status ==, Discount =, Complete
YouthRule, 0, \"Student\", 0.20, true
SeniorRule, 65, \"Retired\", 0.25, true
";
    let config = DecisionTableConfiguration::new().with_table_name("DiscountMatrix");
    let rules = DecisionTableCompiler::compile_csv(csv, &config).expect("compilation");

    assert_eq!(rules.len(), 2);
    assert_eq!(rules[0].name, "YouthRule");
    assert_eq!(rules[1].name, "SeniorRule");

    let mut kb = KnowledgeBase::new();
    for r in rules {
        kb.add_rule(r);
    }

    let engine = RuleEngine::new();

    // 1. Senior match
    let mut ctx = DataContext::new();
    ctx.set("Age", FactValue::Integer(70));
    ctx.set("Status", FactValue::String("Retired".into()));
    let report = engine.execute(&kb, &mut ctx).expect("execution");

    assert_eq!(report.fired_rules, vec!["SeniorRule"]);
    assert_eq!(ctx.get("Discount"), Some(&FactValue::Real(0.25)));
}

#[test]
fn ref_bug_013_regex_match_in_direct_headers() {
    let csv = "\
RuleName, User.Email =~, User.Verified =
CorpUser, \".*@corp\\\\.x$\", true
GovUser, \".*@gov\\\\.org$\", true
";
    let config = DecisionTableConfiguration::new();
    let rules = DecisionTableCompiler::compile_csv(csv, &config).expect("compilation");

    assert_eq!(rules.len(), 2);
    // Ensure the when clause contains RegexMatch and not an assignment action
    if let ExpressionNode::Binary { op, .. } = &rules[0].when_scope {
        assert_eq!(*op, BinaryOp::RegexMatch);
    } else {
        panic!("expected RegexMatch binary condition");
    }

    let mut kb = KnowledgeBase::new();
    for r in rules {
        kb.add_rule(r);
    }

    let engine = RuleEngine::new();

    let mut ctx = DataContext::new();
    let mut user = HashMap::new();
    user.insert(
        "Email".to_string(),
        FactValue::String("alice@corp.x".into()),
    );
    ctx.set("User", FactValue::Object(user));

    let report = engine.execute(&kb, &mut ctx).expect("execution");
    assert_eq!(report.fired_rules, vec!["CorpUser"]);
    let user_obj = ctx.get("User").unwrap();
    if let FactValue::Object(map) = user_obj {
        assert_eq!(map.get("Verified"), Some(&FactValue::Boolean(true)));
    } else {
        panic!("expected User object");
    }
}

#[test]
fn template_based_table_compilation_and_execution() {
    let csv = "\
METADATA, CONDITION, CONDITION, ACTION
RuleName, Applicant.CreditScore >= $1, Applicant.Income >= $1, Application.Approved = $1
Tier1, 750, 100000, true
Tier2, 680, 60000, true
";
    let config = DecisionTableConfiguration::new();
    let rules = DecisionTableCompiler::compile_csv(csv, &config).expect("compilation");

    assert_eq!(rules.len(), 2);
    assert_eq!(rules[0].name, "Tier1");
    assert_eq!(rules[1].name, "Tier2");

    let mut kb = KnowledgeBase::new();
    for r in rules {
        kb.add_rule(r);
    }

    let engine = RuleEngine::new();

    let mut ctx = DataContext::new();
    let mut applicant = HashMap::new();
    applicant.insert("CreditScore".to_string(), FactValue::Integer(700));
    applicant.insert("Income".to_string(), FactValue::Integer(75000));
    ctx.set("Applicant", FactValue::Object(applicant));
    ctx.set("Application", FactValue::Object(HashMap::new()));

    let report = engine.execute(&kb, &mut ctx).expect("execution");
    assert_eq!(report.fired_rules, vec!["Tier2"]);
    let app_obj = ctx.get("Application").unwrap();
    if let FactValue::Object(map) = app_obj {
        assert_eq!(map.get("Approved"), Some(&FactValue::Boolean(true)));
    } else {
        panic!("expected Application object");
    }
}

#[test]
fn hit_policy_first_match_vs_rule_order() {
    let csv = "\
RuleName, Score >=, Tier =
RuleA, 50, \"Bronze\"
RuleB, 80, \"Silver\"
RuleC, 90, \"Gold\"
";
    // First match policy: only the highest salience or first matching fires
    let config_first =
        DecisionTableConfiguration::new().with_hit_policy(DecisionTableHitPolicy::FirstMatch);
    let rules_first = DecisionTableCompiler::compile_csv(csv, &config_first).expect("compilation");

    let mut kb_first = KnowledgeBase::new();
    for r in rules_first {
        kb_first.add_rule(r);
    }

    let engine = RuleEngine::new();
    let mut ctx = DataContext::new();
    ctx.set("Score", FactValue::Integer(95));
    let report_first = engine.execute(&kb_first, &mut ctx).expect("execution");

    assert_eq!(report_first.fired_rules.len(), 1);
    assert_eq!(report_first.fired_rules[0], "RuleA");
}

#[test]
fn hit_policy_first_row_priority_and_formula_literals() {
    let csv = "\
RuleName, Active ==,Parent ==, Tier =, Bonus =
RowZ_First, true, nil, \"Platinum\", =BaseBonus * 2
RowA_Second, true, nil, \"Silver\", =BaseBonus
";
    let config = DecisionTableConfiguration::new().with_hit_policy(DecisionTableHitPolicy::First);
    let rules = DecisionTableCompiler::compile_csv(csv, &config).expect("compile");
    assert_eq!(rules.len(), 2);
    assert!(
        rules[0].salience > rules[1].salience,
        "First hit policy must assign decreasing salience by row order"
    );

    let mut kb = KnowledgeBase::new();
    for r in rules {
        kb.add_rule(r);
    }

    let mut ctx = DataContext::new();
    ctx.insert("Active", true);
    ctx.insert("BaseBonus", 50);

    let engine = RuleEngine::new();
    let report = engine.execute(&kb, &mut ctx).expect("execute");

    // RowZ_First must fire before RowA_Second despite 'Z' > 'A' because Row 1 has higher salience
    assert_eq!(report.fired_rules, vec!["RowZ_First"]);
    assert_eq!(ctx.get("Tier"), Some(&FactValue::from("Platinum")));
    assert_eq!(ctx.get("Bonus"), Some(&FactValue::Integer(100)));
}
