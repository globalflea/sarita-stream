// Copyright (c) 2026 the Sarita project authors

//! Integration tests for agenda group sequencing and re-evaluation of suppressed rules.

use sarita_stream::ast::path::PathStep;
use sarita_stream::ast::{ActionNode, BinaryOp, ExpressionNode, RuleEntry};
use sarita_stream::model::fact_value::FactValue;
use sarita_stream::parser::parse_rules;
use sarita_stream::prelude::*;
use std::collections::HashMap;

#[test]
fn agenda_group_sequential_pipeline() {
    let mut kb = KnowledgeBase::new();

    // Stage 1: Validation
    kb.add_rule(
        RuleEntry::new(
            "ValidateAge",
            "Validates user age",
            ExpressionNode::Binary {
                left: Box::new(ExpressionNode::Variable(vec![PathStep::Member(
                    "Age".into(),
                )])),
                op: BinaryOp::GreaterThanOrEqual,
                right: Box::new(ExpressionNode::Literal(FactValue::Integer(18))),
            },
            vec![ActionNode::Assign {
                target: vec![PathStep::Member("Valid".into())],
                value: ExpressionNode::Literal(FactValue::Boolean(true)),
            }],
        )
        .with_agenda_group("Validation"),
    );

    // Stage 2: Processing
    kb.add_rule(
        RuleEntry::new(
            "ProcessDiscount",
            "Applies discount for valid users",
            ExpressionNode::Binary {
                left: Box::new(ExpressionNode::Variable(vec![PathStep::Member(
                    "Valid".into(),
                )])),
                op: BinaryOp::Equal,
                right: Box::new(ExpressionNode::Literal(FactValue::Boolean(true))),
            },
            vec![ActionNode::Assign {
                target: vec![PathStep::Member("Discount".into())],
                value: ExpressionNode::Literal(FactValue::Integer(15)),
            }],
        )
        .with_agenda_group("Processing"),
    );

    let mut ctx = DataContext::new();
    ctx.insert("Age", 22);

    let engine = RuleEngine::new();
    let report = engine
        .execute_agenda(&kb, &mut ctx, &["Validation", "Processing"])
        .unwrap();

    assert_eq!(report.total_cycles, 2);
    assert_eq!(report.fired_rules, vec!["ValidateAge", "ProcessDiscount"]);
    assert_eq!(ctx.get("Valid"), Some(&FactValue::Boolean(true)));
    assert_eq!(ctx.get("Discount"), Some(&FactValue::Integer(15)));
}

#[test]
fn ref_bug_010_bracketed_array_mutation_unrefracts_rule() {
    let mut kb = KnowledgeBase::new();

    // Rule 1: Checks Order.Items[0].Price > 100
    kb.add_rule(
        RuleEntry::new(
            "CheckItemPrice",
            "Evaluates price of first item",
            ExpressionNode::Binary {
                left: Box::new(ExpressionNode::Variable(vec![
                    PathStep::Member("Order".into()),
                    PathStep::Member("Items".into()),
                    PathStep::Index(Box::new(ExpressionNode::Literal(FactValue::Integer(0)))),
                    PathStep::Member("Price".into()),
                ])),
                op: BinaryOp::GreaterThan,
                right: Box::new(ExpressionNode::Literal(FactValue::Integer(100))),
            },
            vec![
                ActionNode::Assign {
                    target: vec![PathStep::Member("Alert".into())],
                    value: ExpressionNode::Literal("Expensive".into()),
                },
                ActionNode::AddAssign {
                    target: vec![PathStep::Member("AlertCount".into())],
                    value: ExpressionNode::Literal(FactValue::Integer(1)),
                },
            ],
        )
        .with_salience(50),
    );

    // Rule 2: Mutates Order.Items directly
    kb.add_rule(
        RuleEntry::new(
            "UpdateOrderItems",
            "Replaces order items array",
            ExpressionNode::Binary {
                left: Box::new(ExpressionNode::Variable(vec![PathStep::Member(
                    "Trigger".into(),
                )])),
                op: BinaryOp::Equal,
                right: Box::new(ExpressionNode::Literal(FactValue::Boolean(true))),
            },
            vec![
                ActionNode::Assign {
                    target: vec![
                        PathStep::Member("Order".into()),
                        PathStep::Member("Items".into()),
                    ],
                    value: ExpressionNode::Literal(FactValue::Array(vec![FactValue::Object({
                        let mut item = HashMap::new();
                        item.insert("Price".into(), FactValue::Integer(250));
                        item
                    })])),
                },
                ActionNode::Assign {
                    target: vec![PathStep::Member("Trigger".into())],
                    value: ExpressionNode::Literal(FactValue::Boolean(false)),
                },
            ],
        )
        .with_salience(10),
    );

    let mut ctx = DataContext::new();
    let mut initial_order = HashMap::new();
    let initial_item = {
        let mut item = HashMap::new();
        item.insert("Price".into(), FactValue::Integer(150));
        FactValue::Object(item)
    };
    initial_order.insert("Items".into(), FactValue::Array(vec![initial_item]));
    ctx.insert("Order", FactValue::Object(initial_order));
    ctx.insert("Trigger", true);
    ctx.insert("AlertCount", 0);

    let engine = RuleEngine::new();
    let report = engine.execute(&kb, &mut ctx).unwrap();

    // Cycle 1: CheckItemPrice fires (salience 50) -> AlertCount = 1
    // Cycle 2: UpdateOrderItems fires (salience 10) -> Mutates Order.Items
    // CheckItemPrice must not stay suppressed:
    // PathTrie invalidation removes CheckItemPrice from executed_rules.
    // Cycle 3: CheckItemPrice re-fires on new array! -> AlertCount = 2
    assert_eq!(report.total_cycles, 3);
    assert_eq!(
        report.fired_rules,
        vec!["CheckItemPrice", "UpdateOrderItems", "CheckItemPrice"]
    );
    assert_eq!(ctx.get("AlertCount"), Some(&FactValue::Integer(2)));
}

#[test]
fn ref_bug_064_subpath_mutation_does_not_self_loop_on_root_nil_check() {
    let grl = r#"
    rule SetOrderStatus "Sets order status when Order exists" salience 50 {
        when
            Order != nil
        then
            Order.status = "OK";
    }

    rule UnconditionalInit "Fires once when true" salience 10 {
        when
            true
        then
            InitDone = true;
    }
    "#;

    let mut kb = KnowledgeBase::new();
    for rule in parse_rules(grl).expect("valid GRL") {
        kb.add_rule(rule);
    }

    let mut ctx = DataContext::new();
    ctx.insert(
        "Order",
        FactValue::Object(HashMap::from([("id".to_string(), FactValue::Integer(101))])),
    );

    let report = RuleEngine::new()
        .with_max_cycles(20)
        .execute(&kb, &mut ctx)
        .expect("must not hit MaxCycleExceeded");

    assert_eq!(
        report.fired_rules,
        vec!["SetOrderStatus", "UnconditionalInit"]
    );
    assert_eq!(report.total_cycles, 2);
    assert_eq!(
        ctx.get("Order").unwrap().get_property("status"),
        &FactValue::from("OK")
    );
    assert_eq!(ctx.get("InitDone"), Some(&FactValue::Boolean(true)));
}

#[test]
fn ref_bug_052_knowledge_base_replaces_rule_with_same_name_and_ties_break_by_name() {
    let mut kb = KnowledgeBase::new();
    for src in [
        "rule DuplicateName salience 10 { when X == 1 then Out = \"Old\"; }",
        "rule DuplicateName salience 10 { when X == 1 then Out = \"New\"; }",
        "rule BetaRule salience 10 { when X == 1 then BetaFired = true; }",
    ] {
        kb.add_rule(parse_rules(src).unwrap().remove(0));
    }

    assert_eq!(kb.rule_count(), 2);

    let mut ctx = DataContext::new();
    ctx.insert("X", 1);
    let report = RuleEngine::new().execute(&kb, &mut ctx).unwrap();

    // BetaRule < DuplicateName alphabetically on equal salience 10
    assert_eq!(report.fired_rules, vec!["BetaRule", "DuplicateName"]);
    assert_eq!(ctx.get("Out"), Some(&FactValue::from("New")));
}

#[test]
fn nested_delete_collection_methods_and_custom_functions() {
    let grl = r#"
    rule ManipulateUser salience 100 {
        when
            User.tags.len() == 3 && DoubleVal(User.score) == 40
        then
            delete(User.tags[1]);
            delete(User.profile.temp);
            User.tags.Push("vip");
            User.map["role"] = "admin";
            AuditLog("processed", User.name.to_uppercase());
            Retract("ManipulateUser");
    }
    "#;

    let mut kb = KnowledgeBase::new();
    for rule in parse_rules(grl).expect("parse GRL") {
        kb.add_rule(rule);
    }

    let mut ctx = DataContext::new();
    let profile = HashMap::from([
        ("temp".to_string(), FactValue::from("discard")),
        ("keep".to_string(), FactValue::from("preserved")),
    ]);
    let user = HashMap::from([
        ("name".to_string(), FactValue::from("alice")),
        ("score".to_string(), FactValue::Integer(20)),
        (
            "tags".to_string(),
            FactValue::Array(vec![
                FactValue::from("t0"),
                FactValue::from("t1"),
                FactValue::from("t2"),
            ]),
        ),
        ("profile".to_string(), FactValue::Object(profile)),
    ]);
    ctx.insert("User", FactValue::Object(user));

    let audit_sink = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let audit_clone = std::sync::Arc::clone(&audit_sink);
    ctx.register_function("DoubleVal", |args| {
        Ok(FactValue::Integer(
            args.first().and_then(FactValue::as_i64).unwrap_or(0) * 2,
        ))
    });
    ctx.register_function("AuditLog", move |args| {
        let joined: Vec<String> = args.iter().map(ToString::to_string).collect();
        audit_clone.lock().unwrap().push(joined.join(":"));
        Ok(FactValue::Null)
    });

    let report = RuleEngine::new().execute(&kb, &mut ctx).expect("execute");
    assert_eq!(report.fired_rules, vec!["ManipulateUser"]);

    let user_after = ctx.get("User").expect("User must remain in context");
    assert_eq!(
        user_after.get_property("tags"),
        &FactValue::Array(vec![
            FactValue::from("t0"),
            FactValue::from("t2"),
            FactValue::from("vip")
        ])
    );
    let profile_after = user_after.get_property("profile");
    assert_eq!(profile_after.get_property("temp"), &FactValue::Null);
    assert_eq!(
        profile_after.get_property("keep"),
        &FactValue::from("preserved")
    );
    assert_eq!(
        user_after.get_property("map").get_property("role"),
        &FactValue::from("admin")
    );
    assert_eq!(*audit_sink.lock().unwrap(), vec!["\"processed\":\"ALICE\""]);
    assert!(ctx.is_rule_retracted("ManipulateUser"));
    assert!(!ctx.is_retracted("ManipulateUser"));
}
