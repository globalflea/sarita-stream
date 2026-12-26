// Copyright (c) 2026 the Sarita project authors

//! Integration tests for standard built-in functions in GRL rules and expressions.

use sarita_stream::ast::path::PathStep;
use sarita_stream::ast::{ActionNode, BinaryOp, ExpressionNode, RuleEntry};
use sarita_stream::model::fact_value::FactValue;
use sarita_stream::prelude::*;

#[test]
fn math_builtins_in_rule_execution() {
    let mut kb = KnowledgeBase::new();

    // Rule: if Sqrt(Area) > 5.0, set Dimension = Sqrt(Area)
    kb.add_rule(RuleEntry::new(
        "ComputeDimension",
        "Computes dimension from area",
        ExpressionNode::Binary {
            left: Box::new(ExpressionNode::FunctionCall {
                name: "Sqrt".into(),
                arguments: vec![ExpressionNode::Variable(vec![PathStep::Member(
                    "Area".into(),
                )])],
            }),
            op: BinaryOp::GreaterThan,
            right: Box::new(ExpressionNode::Literal(FactValue::Real(5.0))),
        },
        vec![ActionNode::Assign {
            target: vec![PathStep::Member("Dimension".into())],
            value: ExpressionNode::FunctionCall {
                name: "Sqrt".into(),
                arguments: vec![ExpressionNode::Variable(vec![PathStep::Member(
                    "Area".into(),
                )])],
            },
        }],
    ));

    let mut ctx = DataContext::new();
    ctx.insert("Area", 36.0);

    let engine = RuleEngine::new();
    let report = engine.execute(&kb, &mut ctx).unwrap();

    assert_eq!(report.total_cycles, 1);
    assert_eq!(ctx.get("Dimension"), Some(&FactValue::Real(6.0)));
}

#[test]
fn string_builtins_and_receiver_methods() {
    let mut kb = KnowledgeBase::new();

    // Rule: if Upper(Name) == "ALICE", set Validated = true
    kb.add_rule(RuleEntry::new(
        "ValidateAlice",
        "Checks normalized name",
        ExpressionNode::Binary {
            left: Box::new(ExpressionNode::FunctionCall {
                name: "Upper".into(),
                arguments: vec![ExpressionNode::Variable(vec![PathStep::Member(
                    "Name".into(),
                )])],
            }),
            op: BinaryOp::Equal,
            right: Box::new(ExpressionNode::Literal("ALICE".into())),
        },
        vec![ActionNode::Assign {
            target: vec![PathStep::Member("Validated".into())],
            value: ExpressionNode::Literal(FactValue::Boolean(true)),
        }],
    ));

    let mut ctx = DataContext::new();
    ctx.insert("Name", "alice");

    let engine = RuleEngine::new();
    let report = engine.execute(&kb, &mut ctx).unwrap();

    assert_eq!(report.total_cycles, 1);
    assert_eq!(ctx.get("Validated"), Some(&FactValue::Boolean(true)));
}

#[test]
fn date_builtins_in_rule_evaluation() {
    let mut kb = KnowledgeBase::new();

    let past_date = FactValue::Date(1_000_000_000_000);
    let future_date = FactValue::Date(2_000_000_000_000);

    // Rule: if IsBefore(EventDate, Deadline), set OnTime = true
    kb.add_rule(RuleEntry::new(
        "CheckDeadline",
        "Checks event against deadline",
        ExpressionNode::FunctionCall {
            name: "IsBefore".into(),
            arguments: vec![
                ExpressionNode::Variable(vec![PathStep::Member("EventDate".into())]),
                ExpressionNode::Variable(vec![PathStep::Member("Deadline".into())]),
            ],
        },
        vec![ActionNode::Assign {
            target: vec![PathStep::Member("OnTime".into())],
            value: ExpressionNode::Literal(FactValue::Boolean(true)),
        }],
    ));

    let mut ctx = DataContext::new();
    ctx.insert("EventDate", past_date);
    ctx.insert("Deadline", future_date);

    let engine = RuleEngine::new();
    let report = engine.execute(&kb, &mut ctx).unwrap();

    assert_eq!(report.total_cycles, 1);
    assert_eq!(ctx.get("OnTime"), Some(&FactValue::Boolean(true)));
}

#[test]
fn ref_bug_011_elimination_math_overflow_no_panic() {
    use sarita_stream::functions::call_builtin;

    // Abs(i64::MIN) must return EvaluationError without panicking
    let abs_min = call_builtin("Abs", &[FactValue::Integer(i64::MIN)]);
    assert!(matches!(abs_min, Err(StreamError::EvaluationError(_))));

    // Mod(i64::MIN, -1) must return EvaluationError without crashing
    let mod_min = call_builtin(
        "Mod",
        &[FactValue::Integer(i64::MIN), FactValue::Integer(-1)],
    );
    assert!(matches!(mod_min, Err(StreamError::EvaluationError(_))));
}

#[test]
fn extended_math_conversion_and_string_builtins() {
    use sarita_stream::functions::call_builtin;

    assert_eq!(
        call_builtin("IsNil", &[FactValue::Null]).unwrap(),
        FactValue::Boolean(true)
    );
    assert_eq!(
        call_builtin("IsZero", &[FactValue::Integer(0)]).unwrap(),
        FactValue::Boolean(true)
    );
    assert_eq!(
        call_builtin("Sign", &[FactValue::Integer(-99)]).unwrap(),
        FactValue::Integer(-1)
    );
    assert_eq!(
        call_builtin("Log2", &[FactValue::Integer(8)]).unwrap(),
        FactValue::Real(3.0)
    );
    assert_eq!(
        call_builtin(
            "Clamp",
            &[
                FactValue::Integer(150),
                FactValue::Integer(0),
                FactValue::Integer(100)
            ]
        )
        .unwrap(),
        FactValue::Integer(100)
    );
    assert_eq!(
        call_builtin("ToInt", &[FactValue::from("42")]).unwrap(),
        FactValue::Integer(42)
    );
    assert_eq!(
        call_builtin("ToFloat", &[FactValue::from("2.5")]).unwrap(),
        FactValue::Real(2.5)
    );
    assert_eq!(
        call_builtin("ToString", &[FactValue::Integer(77)]).unwrap(),
        FactValue::from("77")
    );
    assert_eq!(
        call_builtin("ToBool", &[FactValue::from("yes")]).unwrap(),
        FactValue::Boolean(true)
    );
    assert_eq!(
        call_builtin(
            "StartsWith",
            &[FactValue::from("sarita-stream"), FactValue::from("sarita")]
        )
        .unwrap(),
        FactValue::Boolean(true)
    );
    assert_eq!(
        call_builtin(
            "EndsWith",
            &[FactValue::from("sarita-stream"), FactValue::from("stream")]
        )
        .unwrap(),
        FactValue::Boolean(true)
    );
    assert_eq!(
        call_builtin(
            "Substring",
            &[
                FactValue::from("SaritaStream"),
                FactValue::Integer(6),
                FactValue::Integer(6)
            ]
        )
        .unwrap(),
        FactValue::from("Stream")
    );
    assert_eq!(
        call_builtin(
            "RegexMatch",
            &[
                FactValue::from("ORD-2026-99"),
                FactValue::from(r"^ORD-\d{4}-\d{2}$")
            ]
        )
        .unwrap(),
        FactValue::Boolean(true)
    );
}

#[test]
fn extended_date_and_utf8_safety_builtins() {
    use sarita_stream::functions::call_builtin;

    let epoch_day = FactValue::Date(0);
    assert_eq!(
        call_builtin(
            "FormatDate",
            &[epoch_day.clone(), FactValue::from("YYYY-MM-DD")]
        )
        .unwrap(),
        FactValue::from("1970-01-01")
    );
    let added = call_builtin(
        "DateAdd",
        &[epoch_day, FactValue::Integer(2), FactValue::from("days")],
    )
    .unwrap();
    assert_eq!(
        call_builtin(
            "FormatDate",
            &[added.clone(), FactValue::from("YYYY-MM-DD")]
        )
        .unwrap(),
        FactValue::from("1970-01-03")
    );
    let subbed = call_builtin(
        "DateSub",
        &[added, FactValue::Integer(1), FactValue::from("days")],
    )
    .unwrap();
    assert_eq!(
        call_builtin("FormatDate", &[subbed, FactValue::from("YYYY-MM-DD")]).unwrap(),
        FactValue::from("1970-01-02")
    );

    // Multi-byte UTF-8 string must return Err cleanly without panicking on byte slicing
    let multibyte = FactValue::from("✨✨✨✨✨✨✨✨✨✨");
    assert!(call_builtin("FormatDate", &[multibyte]).is_err());
}
