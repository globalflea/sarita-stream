// Copyright (c) 2026 the Sarita project authors

//! Integration tests for fact schema contracts, validation, and AST inference.

use sarita_stream::parser::parse_rules;
use sarita_stream::prelude::*;
use std::collections::HashMap;

#[test]
fn schema_manual_declaration_and_validation() {
    let mut schema = FactSchema::new();
    schema.require(
        "User.Age",
        PropertyType::Number,
        Some("Age in years".into()),
    );
    schema.require("User.Name", PropertyType::String, None);
    schema.optional("User.Discount", PropertyType::Real, None);

    // 1. Valid context
    let mut ctx = DataContext::new();
    ctx.set("User.Age", FactValue::Integer(28));
    ctx.set("User.Name", FactValue::String("Bob".into()));
    let report = schema.validate(&ctx);
    assert!(report.is_valid);
    assert_eq!(report.missing_properties.len(), 0);
    assert_eq!(report.type_mismatches.len(), 0);

    // 2. Missing required property
    let mut incomplete_ctx = DataContext::new();
    incomplete_ctx.set("User.Name", FactValue::String("Bob".into()));
    let report = schema.validate(&incomplete_ctx);
    assert!(!report.is_valid);
    assert_eq!(report.missing_properties, vec!["User.Age"]);

    // 3. Type mismatch
    let mut invalid_ctx = DataContext::new();
    invalid_ctx.set("User.Age", FactValue::String("twenty-eight".into()));
    invalid_ctx.set("User.Name", FactValue::String("Bob".into()));
    let report = schema.validate(&invalid_ctx);
    assert!(!report.is_valid);
    assert_eq!(report.type_mismatches.len(), 1);
    assert_eq!(report.type_mismatches[0].path, "User.Age");
    assert_eq!(report.type_mismatches[0].actual_type, "string");

    // 4. Optional property with invalid type
    let mut bad_opt_ctx = DataContext::new();
    bad_opt_ctx.set("User.Age", FactValue::Integer(28));
    bad_opt_ctx.set("User.Name", FactValue::String("Bob".into()));
    bad_opt_ctx.set("User.Discount", FactValue::String("ten-percent".into()));
    let report = schema.validate(&bad_opt_ctx);
    assert!(!report.is_valid);
    assert_eq!(report.type_mismatches[0].path, "User.Discount");
}

#[test]
fn nested_object_and_array_schema_validation() {
    let mut schema = FactSchema::new();
    schema.require("Order.Customer.City", PropertyType::String, None);
    schema.require("Order.Items[0].Price", PropertyType::Number, None);

    let mut ctx = DataContext::new();
    let mut customer = HashMap::new();
    customer.insert("City".to_string(), FactValue::String("Seattle".into()));

    let mut item0 = HashMap::new();
    item0.insert("Price".to_string(), FactValue::Integer(150));

    let mut order = HashMap::new();
    order.insert("Customer".to_string(), FactValue::Object(customer));
    order.insert(
        "Items".to_string(),
        FactValue::Array(vec![FactValue::Object(item0)]),
    );

    ctx.set("Order", FactValue::Object(order));

    let report = schema.validate(&ctx);
    assert!(report.is_valid);
}

#[test]
fn schema_inference_from_rules() {
    let grl = r#"
        rule DiscountRule salience 10 {
            when
                Customer.Tier == "GOLD" && Customer.Spend > 500 && Customer.Active
            then
                Customer.Discount = 0.15;
        }
    "#;
    let rules = parse_rules(grl).expect("rule parsing");
    let schema = FactSchema::infer_from_rules(&rules);

    assert_eq!(
        schema.get("Customer.Tier").unwrap().expected_type,
        PropertyType::String
    );
    assert_eq!(
        schema.get("Customer.Spend").unwrap().expected_type,
        PropertyType::Number
    );
    assert_eq!(
        schema.get("Customer.Active").unwrap().expected_type,
        PropertyType::Boolean
    );
    assert_eq!(
        schema.get("Customer").unwrap().expected_type,
        PropertyType::Object
    );
}

#[test]
fn ref_bug_012_quantifier_loop_variable_not_leaked() {
    let grl = r"
        rule VerifyCartItems {
            when
                all elem in Cart.Items: elem.Price > 50
            then
                Cart.Valid = true;
        }
    ";
    let rules = parse_rules(grl).expect("rule parsing");
    let schema = FactSchema::infer_from_rules(&rules);

    // Cart and Cart.Items must be required
    assert!(schema.get("Cart").is_some());
    assert!(schema.get("Cart.Items").is_some());

    // elem and elem.Price MUST NOT be required
    assert!(schema.get("elem").is_none());
    assert!(schema.get("elem.Price").is_none());

    // Validate valid context without loop variable
    let mut ctx = DataContext::new();
    let mut item = HashMap::new();
    item.insert("Price".to_string(), FactValue::Integer(99));
    let mut cart = HashMap::new();
    cart.insert(
        "Items".to_string(),
        FactValue::Array(vec![FactValue::Object(item)]),
    );
    ctx.set("Cart", FactValue::Object(cart));

    let report = schema.validate(&ctx);
    assert!(
        report.is_valid,
        "validation should succeed without loop variable: {}",
        report.summary
    );
}

#[test]
fn rule_engine_execute_with_schema() {
    let grl = r"
        rule ApplyVipDiscount {
            when
                Account.Points >= 1000
            then
                Account.Vip = true;
        }
    ";
    let rules = parse_rules(grl).expect("rule parsing");
    let mut kb = KnowledgeBase::new();
    for r in &rules {
        kb.add_rule(r.clone());
    }

    let schema = FactSchema::infer_from_rules(&rules);
    let engine = RuleEngine::new();

    // 1. Invalid context missing Account throws SchemaViolation
    let mut invalid_ctx = DataContext::new();
    invalid_ctx.set("Other", FactValue::String("Sam".into()));
    let err = engine.execute_with_schema(&kb, &mut invalid_ctx, &schema);
    assert!(matches!(err, Err(StreamError::SchemaViolation(_))));

    // 2. Valid context executes successfully
    let mut valid_ctx = DataContext::new();
    let mut account = HashMap::new();
    account.insert("Points".to_string(), FactValue::Integer(1200));
    valid_ctx.set("Account", FactValue::Object(account));

    let result = engine.execute_with_schema(&kb, &mut valid_ctx, &schema);
    assert!(result.is_ok());
    let report = result.unwrap();
    assert_eq!(report.fired_rules, vec!["ApplyVipDiscount"]);
    let updated_account = valid_ctx.get("Account").unwrap();
    if let FactValue::Object(map) = updated_account {
        assert_eq!(map.get("Vip"), Some(&FactValue::Boolean(true)));
    } else {
        panic!("expected Account to be an object");
    }
}
