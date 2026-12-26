// Copyright (c) 2026 the Sarita project authors

//! Integration tests for GRL expression parsing, precedence climbing, and BUG resolutions.

use sarita_stream::ast::expr::{BinaryOp, ExpressionNode, UnaryOp};
use sarita_stream::model::fact_value::FactValue;
use sarita_stream::parser::rule_parser::GRLParser;

#[test]
fn expression_operator_precedence() {
    // a + b * c == d && !e
    let script = r"
    rule PrecedenceCheck {
        when
            a + b * c == d && !e
        then
            Complete();
    }
    ";
    let mut parser = GRLParser::from_script(script).expect("valid script");
    let rules = parser.parse_rules().expect("parse success");
    let when_expr = &rules[0].when_scope;

    // Top operator should be AND (&&)
    if let ExpressionNode::Binary { op, left, right } = when_expr {
        assert_eq!(*op, BinaryOp::And);
        // Left should be EQUAL (==)
        if let ExpressionNode::Binary {
            op: eq_op,
            left: add_expr,
            ..
        } = &**left
        {
            assert_eq!(*eq_op, BinaryOp::Equal);
            // Left of == should be ADD (+)
            if let ExpressionNode::Binary {
                op: add_op,
                right: mul_expr,
                ..
            } = &**add_expr
            {
                assert_eq!(*add_op, BinaryOp::Add);
                // Right of + should be MULTIPLY (*)
                if let ExpressionNode::Binary { op: mul_op, .. } = &**mul_expr {
                    assert_eq!(*mul_op, BinaryOp::Multiply);
                } else {
                    panic!("Expected multiply");
                }
            } else {
                panic!("Expected add");
            }
        } else {
            panic!("Expected equal");
        }
        // Right of AND should be Unary NOT (!)
        if let ExpressionNode::Unary { op: not_op, .. } = &**right {
            assert_eq!(*not_op, UnaryOp::Not);
        } else {
            panic!("Expected not");
        }
    } else {
        panic!("Expected binary and");
    }
}

#[test]
fn ternary_and_regex_and_membership_parsing() {
    let script = r#"
    rule ComplexExpr {
        when
            User.Role in ["admin", "root"] && User.Email =~ "^[a-z]+@corp" ? true : false
        then
            Complete();
    }
    "#;
    let mut parser = GRLParser::from_script(script).expect("valid script");
    let rules = parser.parse_rules().expect("parse success");
    if let ExpressionNode::Ternary {
        condition,
        true_branch,
        false_branch,
    } = &rules[0].when_scope
    {
        assert!(matches!(
            &**condition,
            ExpressionNode::Binary {
                op: BinaryOp::And,
                ..
            }
        ));
        assert_eq!(
            **true_branch,
            ExpressionNode::Literal(FactValue::Boolean(true))
        );
        assert_eq!(
            **false_branch,
            ExpressionNode::Literal(FactValue::Boolean(false))
        );
    } else {
        panic!("Expected ternary expression");
    }
}

#[test]
fn quantifier_compound_predicate_resolves_ref_bug_007() {
    let script = r"
    rule QuantifierCheck {
        when
            all $x in Order.Items: $x.Price > 0 && $x.InStock == true || $x.Freebie == true
        then
            Order.Approved = true;
    }
    ";
    let mut parser = GRLParser::from_script(script).expect("valid script");
    let rules = parser.parse_rules().expect("parse success");
    if let ExpressionNode::All {
        item_var,
        predicate,
        ..
    } = &rules[0].when_scope
    {
        assert_eq!(item_var, "$x");
        // Predicate must include full compound logic (OR at top)
        assert!(matches!(
            &**predicate,
            ExpressionNode::Binary {
                op: BinaryOp::Or,
                ..
            }
        ));
    } else {
        panic!("Expected all quantifier");
    }
}

#[test]
fn postfix_chaining_resolves_ref_bug_008() {
    let script = r#"
    rule PostfixCheck {
        when
            (User.Score + 10).abs() > 50 && "sample".len() == 6
        then
            Complete();
    }
    "#;
    let mut parser = GRLParser::from_script(script).expect("valid script");
    let rules = parser.parse_rules().expect("parse success");
    if let ExpressionNode::Binary { left, right, .. } = &rules[0].when_scope {
        if let ExpressionNode::Binary {
            left: call_expr, ..
        } = &**left
        {
            assert!(
                matches!(&**call_expr, ExpressionNode::MethodCall { method, .. } if method == "abs")
            );
        } else {
            panic!("Expected binary left");
        }
        if let ExpressionNode::Binary { left: str_call, .. } = &**right {
            assert!(
                matches!(&**str_call, ExpressionNode::MethodCall { method, .. } if method == "len")
            );
        } else {
            panic!("Expected binary right");
        }
    } else {
        panic!("Expected binary and");
    }
}

#[test]
fn unary_plus_resolves_ref_bug_009() {
    let script = r"
    rule UnaryPlusCheck {
        when
            +10 > -5
        then
            Complete();
    }
    ";
    let mut parser = GRLParser::from_script(script).expect("valid script");
    let rules = parser.parse_rules().expect("parse success");
    if let ExpressionNode::Binary { left, right, .. } = &rules[0].when_scope {
        assert!(matches!(
            &**left,
            ExpressionNode::Unary {
                op: UnaryOp::Plus,
                ..
            }
        ));
        assert!(matches!(
            &**right,
            ExpressionNode::Unary {
                op: UnaryOp::Negate,
                ..
            }
        ));
    } else {
        panic!("Expected binary comparison");
    }
}
