// Copyright (c) 2026 the Sarita project authors

//! Integration tests for GRL rule headers, salience priority, actions, and diagnostics.

use sarita_stream::ast::action::ActionNode;
use sarita_stream::ast::path::PathStep;
use sarita_stream::parser::rule_parser::GRLParser;

#[test]
fn parse_rule_metadata_and_salience() {
    let script = r#"
    rule SpeedAlert "Triggers when speed exceeds safe limit" salience +15 agenda "SAFETY" {
        when
            Car.Speed > 100
        then
            Alerts.Trigger("Overspeed");
    }
    "#;
    let mut parser = GRLParser::from_script(script).expect("valid script");
    let rules = parser.parse_rules().expect("parse success");
    assert_eq!(rules.len(), 1);
    let rule = &rules[0];
    assert_eq!(rule.name, "SpeedAlert");
    assert_eq!(rule.description, "Triggers when speed exceeds safe limit");
    assert_eq!(rule.salience, 15);
    assert_eq!(rule.agenda_group, "SAFETY");

    // Negative salience
    let neg_script = r"
    rule LowPriority salience -50 {
        when
            true
        then
            Complete();
    }
    ";
    let mut p2 = GRLParser::from_script(neg_script).expect("valid script");
    let r2 = p2.parse_rules().expect("parse success");
    assert_eq!(r2[0].salience, -50);
    assert_eq!(r2[0].agenda_group, "MAIN");
}

#[test]
fn all_action_node_variants_parsed() {
    let script = r#"
    rule ActionVariants {
        when
            true
        then
            Order.Total = 100;
            Order.Count += 1;
            Order.Discount -= 5;
            local $tax = 0.08;
            delete(Order.Temp);
            delete Order.Old;
            Log("Order processed");
            Cart.Checkout(1, 2);
            for $item in Order.Items {
                $item.Status = "Shipped";
            }
            Retract("OldRule");
            Complete();
    }
    "#;
    let mut parser = GRLParser::from_script(script).expect("valid script");
    let rules = parser.parse_rules().expect("parse success");
    let actions = &rules[0].then_scope;
    assert_eq!(actions.len(), 11);

    assert!(matches!(&actions[0], ActionNode::Assign { .. }));
    assert!(matches!(&actions[1], ActionNode::AddAssign { .. }));
    assert!(matches!(&actions[2], ActionNode::SubAssign { .. }));
    assert!(matches!(&actions[3], ActionNode::LocalAssign { .. }));
    assert!(matches!(&actions[4], ActionNode::Delete(p) if p.len() == 2));
    assert!(matches!(&actions[5], ActionNode::Delete(p) if p.len() == 2));
    assert!(matches!(&actions[6], ActionNode::FunctionCall { name, .. } if name == "Log"));
    assert!(
        matches!(&actions[7], ActionNode::MethodCall(p) if matches!(p.last(), Some(PathStep::Call { .. })))
    );
    assert!(matches!(&actions[8], ActionNode::ForEach { item_var, .. } if item_var == "$item"));
    assert!(matches!(&actions[9], ActionNode::Retract(r) if r == "OldRule"));
    assert!(matches!(&actions[10], ActionNode::Complete));
}

#[test]
fn parser_multi_error_recovery_diagnostics() {
    let script = r"
    rule BrokenRule {
        when
            Total +
        then
            Complete();
    }

    rule ValidRule {
        when
            Valid.Flag == true
        then
            Complete();
    }
    ";
    let mut parser = GRLParser::from_script(script).expect("valid script");
    let (rules, errors) = parser.parse_with_diagnostics();
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].name, "ValidRule");
    assert_eq!(errors.len(), 1);
}

#[test]
fn salience_overflow_rejection() {
    let script = r"
    rule HugeSalience salience 3000000000 {
        when
            true
        then
            Complete();
    }
    ";
    let mut parser = GRLParser::from_script(script).expect("valid script");
    assert!(parser.parse_rules().is_err());
}
