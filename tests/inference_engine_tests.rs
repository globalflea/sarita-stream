// Copyright (c) 2026 the Sarita project authors

//! Integration tests for forward-chaining inference, conflict resolution, and loops.

use sarita_stream::ast::path::PathStep;
use sarita_stream::ast::{ActionNode, BinaryOp, ExpressionNode, RuleEntry};
use sarita_stream::model::fact_value::FactValue;
use sarita_stream::prelude::*;

#[test]
fn multi_cycle_forward_chaining() {
    let mut kb = KnowledgeBase::new();

    // Rule 1: Stage 1 -> Stage 2
    kb.add_rule(RuleEntry::new(
        "R1_Stage1To2",
        "Advance stage 1 to 2",
        ExpressionNode::Binary {
            left: Box::new(ExpressionNode::Variable(vec![PathStep::Member(
                "Stage".into(),
            )])),
            op: BinaryOp::Equal,
            right: Box::new(ExpressionNode::Literal(FactValue::Integer(1))),
        },
        vec![
            ActionNode::Assign {
                target: vec![PathStep::Member("Stage".into())],
                value: ExpressionNode::Literal(FactValue::Integer(2)),
            },
            ActionNode::Assign {
                target: vec![PathStep::Member("Status".into())],
                value: ExpressionNode::Literal("InReview".into()),
            },
        ],
    ));

    // Rule 2: Stage 2 + Score >= 80 -> Stage 3, Approved = true
    kb.add_rule(RuleEntry::new(
        "R2_Stage2To3",
        "Approve and advance stage 2 to 3",
        ExpressionNode::Binary {
            left: Box::new(ExpressionNode::Binary {
                left: Box::new(ExpressionNode::Variable(vec![PathStep::Member(
                    "Stage".into(),
                )])),
                op: BinaryOp::Equal,
                right: Box::new(ExpressionNode::Literal(FactValue::Integer(2))),
            }),
            op: BinaryOp::And,
            right: Box::new(ExpressionNode::Binary {
                left: Box::new(ExpressionNode::Variable(vec![PathStep::Member(
                    "Score".into(),
                )])),
                op: BinaryOp::GreaterThanOrEqual,
                right: Box::new(ExpressionNode::Literal(FactValue::Integer(80))),
            }),
        },
        vec![
            ActionNode::Assign {
                target: vec![PathStep::Member("Stage".into())],
                value: ExpressionNode::Literal(FactValue::Integer(3)),
            },
            ActionNode::Assign {
                target: vec![PathStep::Member("Approved".into())],
                value: ExpressionNode::Literal(FactValue::Boolean(true)),
            },
        ],
    ));

    let mut ctx = DataContext::new();
    ctx.insert("Stage", 1);
    ctx.insert("Score", 88);

    let engine = RuleEngine::new();
    let report = engine.execute(&kb, &mut ctx).unwrap();

    assert_eq!(report.total_cycles, 2);
    assert_eq!(report.fired_rules, vec!["R1_Stage1To2", "R2_Stage2To3"]);
    assert_eq!(ctx.get("Stage"), Some(&FactValue::Integer(3)));
    assert_eq!(ctx.get("Status"), Some(&FactValue::from("InReview")));
    assert_eq!(ctx.get("Approved"), Some(&FactValue::Boolean(true)));
}

#[test]
fn salience_conflict_resolution_and_refraction() {
    let mut kb = KnowledgeBase::new();

    kb.add_rule(
        RuleEntry::new(
            "LowPriority",
            "Fires with salience 10",
            ExpressionNode::Binary {
                left: Box::new(ExpressionNode::Variable(vec![PathStep::Member(
                    "Value".into(),
                )])),
                op: BinaryOp::GreaterThan,
                right: Box::new(ExpressionNode::Literal(FactValue::Integer(0))),
            },
            vec![ActionNode::Assign {
                target: vec![PathStep::Member("Winner".into())],
                value: ExpressionNode::Literal("Low".into()),
            }],
        )
        .with_salience(10),
    );

    kb.add_rule(
        RuleEntry::new(
            "HighPriority",
            "Fires with salience 100",
            ExpressionNode::Binary {
                left: Box::new(ExpressionNode::Variable(vec![PathStep::Member(
                    "Value".into(),
                )])),
                op: BinaryOp::GreaterThan,
                right: Box::new(ExpressionNode::Literal(FactValue::Integer(0))),
            },
            vec![ActionNode::Assign {
                target: vec![PathStep::Member("Winner".into())],
                value: ExpressionNode::Literal("High".into()),
            }],
        )
        .with_salience(100),
    );

    let mut ctx = DataContext::new();
    ctx.insert("Value", 50);

    let engine = RuleEngine::new();
    let report = engine.execute(&kb, &mut ctx).unwrap();

    assert_eq!(report.total_cycles, 2);
    assert_eq!(report.fired_rules, vec!["HighPriority", "LowPriority"]);
    assert_eq!(ctx.get("Winner"), Some(&FactValue::from("Low")));
}

#[test]
fn self_modifying_loop_with_quiescence() {
    let mut kb = KnowledgeBase::new();
    kb.add_rule(RuleEntry::new(
        "IncrementCounter",
        "Increments counter while less than 4",
        ExpressionNode::Binary {
            left: Box::new(ExpressionNode::Variable(vec![PathStep::Member(
                "Count".into(),
            )])),
            op: BinaryOp::LessThan,
            right: Box::new(ExpressionNode::Literal(FactValue::Integer(4))),
        },
        vec![ActionNode::AddAssign {
            target: vec![PathStep::Member("Count".into())],
            value: ExpressionNode::Literal(FactValue::Integer(1)),
        }],
    ));

    let mut ctx = DataContext::new();
    ctx.insert("Count", 0);

    let engine = RuleEngine::new();
    let report = engine.execute(&kb, &mut ctx).unwrap();

    assert_eq!(report.total_cycles, 4);
    assert_eq!(
        report.fired_rules,
        vec![
            "IncrementCounter",
            "IncrementCounter",
            "IncrementCounter",
            "IncrementCounter"
        ]
    );
    assert_eq!(ctx.get("Count"), Some(&FactValue::Integer(4)));
}

#[test]
fn max_cycle_limit_detection() {
    let mut kb = KnowledgeBase::new();
    kb.add_rule(RuleEntry::new(
        "InfiniteLoop",
        "Mutates counter unconditionally",
        ExpressionNode::Binary {
            left: Box::new(ExpressionNode::Variable(vec![PathStep::Member(
                "Counter".into(),
            )])),
            op: BinaryOp::GreaterThanOrEqual,
            right: Box::new(ExpressionNode::Literal(FactValue::Integer(0))),
        },
        vec![ActionNode::AddAssign {
            target: vec![PathStep::Member("Counter".into())],
            value: ExpressionNode::Literal(FactValue::Integer(1)),
        }],
    ));

    let mut ctx = DataContext::new();
    ctx.insert("Counter", 0);

    let engine = RuleEngine::new().with_max_cycles(5);
    let result = engine.execute(&kb, &mut ctx);

    assert!(matches!(result, Err(StreamError::MaxCycleExceeded(5))));
}
