// Copyright (c) 2026 the Sarita project authors

//! Integration test suite verifying `WorkingMemory` and `PathTrie` indexing.

use sarita_stream::ast::{BinaryOp, ExpressionNode, PathStep, RuleEntry};
use sarita_stream::engine::WorkingMemory;
use sarita_stream::model::{DataContext, FactValue};
use std::collections::HashMap;

fn create_test_rule(name: &str, when_expr: ExpressionNode) -> RuleEntry {
    RuleEntry::new(name, format!("Test rule {name}"), when_expr, vec![])
}

#[test]
fn working_memory_exact_and_subtree_invalidation() {
    let mut wm = WorkingMemory::new();

    // R1: Order.Total > 100
    let r1 = create_test_rule(
        "R1_OrderTotal",
        ExpressionNode::Binary {
            op: BinaryOp::GreaterThan,
            left: Box::new(ExpressionNode::Variable(vec![
                PathStep::Member("Order".into()),
                PathStep::Member("Total".into()),
            ])),
            right: Box::new(ExpressionNode::Literal(100.into())),
        },
    );

    // R2: Order.Customer.City == "Seattle"
    let r2 = create_test_rule(
        "R2_CustomerCity",
        ExpressionNode::Binary {
            op: BinaryOp::Equal,
            left: Box::new(ExpressionNode::Variable(vec![
                PathStep::Member("Order".into()),
                PathStep::Member("Customer".into()),
                PathStep::Member("City".into()),
            ])),
            right: Box::new(ExpressionNode::Literal("Seattle".into())),
        },
    );

    // R3: Order.Items[0].Price > 25
    let r3 = create_test_rule(
        "R3_FirstItemPrice",
        ExpressionNode::Binary {
            op: BinaryOp::GreaterThan,
            left: Box::new(ExpressionNode::Variable(vec![
                PathStep::Member("Order".into()),
                PathStep::Member("Items".into()),
                PathStep::Index(Box::new(ExpressionNode::Literal(0.into()))),
                PathStep::Member("Price".into()),
            ])),
            right: Box::new(ExpressionNode::Literal(25.into())),
        },
    );

    // R4: User.IsActive == true (unrelated)
    let r4 = create_test_rule(
        "R4_UserActive",
        ExpressionNode::Binary {
            op: BinaryOp::Equal,
            left: Box::new(ExpressionNode::Variable(vec![
                PathStep::Member("User".into()),
                PathStep::Member("IsActive".into()),
            ])),
            right: Box::new(ExpressionNode::Literal(true.into())),
        },
    );

    wm.index_rules(&[r1.clone(), r2.clone(), r3.clone(), r4.clone()]);

    let dep_index = wm.dependency_index();
    assert!(dep_index.contains_key("Order.Total"));
    assert!(dep_index.contains_key("Order.Customer.City"));
    assert!(dep_index.contains_key("Order.Items[0].Price"));
    assert!(dep_index.contains_key("User.IsActive"));

    // 1. Invalidate exact path "Order.Total": evicts R1 only
    let inv1 = wm.invalidate("Order.Total");
    assert_eq!(inv1.len(), 1);
    assert!(inv1.contains("R1_OrderTotal"));

    // 2. Invalidate parent path "Order.Customer": evicts R2 (child of Order.Customer)
    let inv2 = wm.invalidate("Order.Customer");
    assert_eq!(inv2.len(), 1);
    assert!(inv2.contains("R2_CustomerCity"));

    // 3. Invalidate root object "Order": evicts R1, R2, and R3, but NOT R4
    let inv3 = wm.invalidate("Order");
    assert_eq!(inv3.len(), 3);
    assert!(inv3.contains("R1_OrderTotal"));
    assert!(inv3.contains("R2_CustomerCity"));
    assert!(inv3.contains("R3_FirstItemPrice"));
    assert!(!inv3.contains("R4_UserActive"));
}

#[test]
fn working_memory_memoization_and_cache_hits() {
    let mut wm = WorkingMemory::new();

    let rule = create_test_rule(
        "SpeedLimitRule",
        ExpressionNode::Binary {
            op: BinaryOp::GreaterThan,
            left: Box::new(ExpressionNode::Variable(vec![
                PathStep::Member("Vehicle".into()),
                PathStep::Member("Speed".into()),
            ])),
            right: Box::new(ExpressionNode::Literal(65.into())),
        },
    );

    wm.index_rules(std::slice::from_ref(&rule));

    let mut ctx = DataContext::new();
    let mut vehicle = HashMap::new();
    vehicle.insert("Speed".to_string(), FactValue::Integer(75));
    ctx.insert("Vehicle", FactValue::Object(vehicle));

    // First evaluation: cache miss
    let res1 = wm.evaluate(&rule, &mut ctx).unwrap();
    assert!(res1);
    assert_eq!(wm.cache_hit_count(), 0);

    // Second evaluation: cache hit
    let res2 = wm.evaluate(&rule, &mut ctx).unwrap();
    assert!(res2);
    assert_eq!(wm.cache_hit_count(), 1);

    // Repeated evaluations: successive cache hits
    for _ in 0..5 {
        assert!(wm.evaluate(&rule, &mut ctx).unwrap());
    }
    assert_eq!(wm.cache_hit_count(), 6);

    // Mutating unrelated path does not evict cache
    wm.invalidate("User.Profile");
    assert!(wm.evaluate(&rule, &mut ctx).unwrap());
    assert_eq!(wm.cache_hit_count(), 7);

    // Mutating "Vehicle.Speed" evicts cache
    let evicted = wm.invalidate("Vehicle.Speed");
    assert!(evicted.contains("SpeedLimitRule"));

    // Next evaluation must be a cache miss
    assert!(wm.evaluate(&rule, &mut ctx).unwrap());
    assert_eq!(wm.cache_hit_count(), 7); // cache hit count did not increment

    // Follow-up evaluation is a cache hit again
    assert!(wm.evaluate(&rule, &mut ctx).unwrap());
    assert_eq!(wm.cache_hit_count(), 8);

    // Reset flushes cache
    wm.reset();
    assert_eq!(wm.cache_hit_count(), 0);
    assert!(wm.evaluate(&rule, &mut ctx).unwrap());
    assert_eq!(wm.cache_hit_count(), 0);
}

#[test]
fn working_memory_quantifier_eliminates_ref_bug_002() {
    let mut wm = WorkingMemory::new();

    // Rule with condition: all $item in Order.Items: $item.Price > 0 && $item_count > 0
    let rule = create_test_rule(
        "QuantifierRule",
        ExpressionNode::All {
            item_var: "$item".into(),
            collection: Box::new(ExpressionNode::Variable(vec![
                PathStep::Member("Order".into()),
                PathStep::Member("Items".into()),
            ])),
            predicate: Box::new(ExpressionNode::Binary {
                op: BinaryOp::And,
                left: Box::new(ExpressionNode::Binary {
                    op: BinaryOp::GreaterThan,
                    left: Box::new(ExpressionNode::Variable(vec![
                        PathStep::Member("$item".into()),
                        PathStep::Member("Price".into()),
                    ])),
                    right: Box::new(ExpressionNode::Literal(0.into())),
                }),
                right: Box::new(ExpressionNode::Binary {
                    op: BinaryOp::GreaterThan,
                    left: Box::new(ExpressionNode::Variable(vec![PathStep::Member(
                        "$item_count".into(),
                    )])),
                    right: Box::new(ExpressionNode::Literal(0.into())),
                }),
            }),
        },
    );

    wm.index_rules(std::slice::from_ref(&rule));

    let mut ctx = DataContext::new();
    let mut item1 = HashMap::new();
    item1.insert("Price".to_string(), FactValue::Integer(10));
    let mut order = HashMap::new();
    order.insert(
        "Items".to_string(),
        FactValue::Array(vec![FactValue::Object(item1)]),
    );
    ctx.insert("Order", FactValue::Object(order));
    ctx.insert("$item_count", FactValue::Integer(1));

    // Evaluate once: cached
    assert!(wm.evaluate(&rule, &mut ctx).unwrap());
    assert_eq!(wm.cache_hit_count(), 0);

    // Cache hit
    assert!(wm.evaluate(&rule, &mut ctx).unwrap());
    assert_eq!(wm.cache_hit_count(), 1);

    // "$item_count" is indexed at token boundary (it only begins like "$item"),
    // so invalidating it must evict the rule from the cache.
    let evicted = wm.invalidate("$item_count");
    assert!(
        evicted.contains("QuantifierRule"),
        "REF-BUG-002 regression: $item_count must evict QuantifierRule"
    );

    // Next evaluation must be a cache miss
    assert!(wm.evaluate(&rule, &mut ctx).unwrap());
    assert_eq!(wm.cache_hit_count(), 1); // did not increment
}

#[test]
fn working_memory_reset_and_dependency_snapshot() {
    let mut wm = WorkingMemory::new();
    let rule = create_test_rule(
        "SimpleRule",
        ExpressionNode::Binary {
            op: BinaryOp::GreaterThan,
            left: Box::new(ExpressionNode::Variable(vec![PathStep::Member(
                "Count".into(),
            )])),
            right: Box::new(ExpressionNode::Literal(5.into())),
        },
    );

    wm.index_rules(std::slice::from_ref(&rule));
    assert!(wm.dependency_index().contains_key("Count"));

    let mut ctx = DataContext::new();
    ctx.insert("Count", 10);
    assert!(wm.evaluate(&rule, &mut ctx).unwrap());

    wm.reset();
    assert_eq!(wm.cache_hit_count(), 0);
}
