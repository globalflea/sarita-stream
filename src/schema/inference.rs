// Copyright (c) 2026 the Sarita project authors

//! Automated AST schema inference for GRL rules.

use crate::ast::expr::{BinaryOp, ExpressionNode, UnaryOp};
use crate::ast::path::{PathStep, format_path};
use crate::ast::rule::RuleEntry;
use crate::model::fact_value::FactValue;
use crate::schema::contract::PropertyContract;
use crate::schema::types::PropertyType;
use std::collections::{HashMap, HashSet};

/// Infers a baseline [`PropertyContract`] map from rule condition ASTs.
#[must_use]
pub fn infer_contracts_from_rules(rules: &[RuleEntry]) -> HashMap<String, PropertyContract> {
    let mut contracts = HashMap::new();
    let scoped_vars = HashSet::new();

    for rule in rules {
        extract_contracts(&rule.when_scope, &scoped_vars, &mut contracts);
    }

    contracts
}

fn merge_contract(new: PropertyContract, contracts: &mut HashMap<String, PropertyContract>) {
    if let Some(existing) = contracts.get_mut(&new.path) {
        let resolved_type = match (&existing.expected_type, &new.expected_type) {
            (PropertyType::Any, other) | (other, PropertyType::Any) => other.clone(),
            (PropertyType::Integer, PropertyType::Real)
            | (PropertyType::Real, PropertyType::Integer)
            | (PropertyType::Number, _)
            | (_, PropertyType::Number) => PropertyType::Number,
            (PropertyType::Array(None), PropertyType::Array(Some(inner)))
            | (PropertyType::Array(Some(inner)), PropertyType::Array(None)) => {
                PropertyType::Array(Some(inner.clone()))
            }
            (a, _) => a.clone(),
        };
        existing.expected_type = resolved_type;
        existing.is_required = existing.is_required || new.is_required;
        if existing.documentation.is_none() {
            existing.documentation = new.documentation;
        }
    } else {
        contracts.insert(new.path.clone(), new);
    }
}

fn extract_var_info(
    steps: &[PathStep],
    scoped_vars: &HashSet<&str>,
) -> Option<(String, Option<String>)> {
    if steps.is_empty() {
        return None;
    }
    let root = match &steps[0] {
        PathStep::Member(m) => m.as_str(),
        PathStep::Call { method, .. } => method.as_str(),
        PathStep::Index(_) => return None,
    };
    // Skip quantifier loop variables
    if scoped_vars.contains(root) {
        return None;
    }
    let full_path = format_path(steps);
    let root_path = if steps.len() > 1 {
        Some(root.to_string())
    } else {
        None
    };
    Some((full_path, root_path))
}

fn record_var(
    steps: &[PathStep],
    expected_type: PropertyType,
    scoped_vars: &HashSet<&str>,
    contracts: &mut HashMap<String, PropertyContract>,
) {
    if let Some((path_str, root_opt)) = extract_var_info(steps, scoped_vars) {
        merge_contract(
            PropertyContract::required(path_str, expected_type),
            contracts,
        );
        if let Some(root) = root_opt {
            merge_contract(
                PropertyContract::required(root, PropertyType::Object),
                contracts,
            );
        }
    }
}

fn extract_binary_contracts<'a>(
    op: BinaryOp,
    left: &'a ExpressionNode,
    right: &'a ExpressionNode,
    scoped_vars: &HashSet<&'a str>,
    contracts: &mut HashMap<String, PropertyContract>,
) {
    match op {
        BinaryOp::GreaterThan
        | BinaryOp::GreaterThanOrEqual
        | BinaryOp::LessThan
        | BinaryOp::LessThanOrEqual
        | BinaryOp::Add
        | BinaryOp::Subtract
        | BinaryOp::Multiply
        | BinaryOp::Divide
        | BinaryOp::Modulo => {
            if let ExpressionNode::Variable(steps) = left {
                record_var(steps, PropertyType::Number, scoped_vars, contracts);
            }
            if let ExpressionNode::Variable(steps) = right {
                record_var(steps, PropertyType::Number, scoped_vars, contracts);
            }
        }
        BinaryOp::RegexMatch | BinaryOp::NotRegexMatch => {
            if let ExpressionNode::Variable(steps) = left {
                record_var(steps, PropertyType::String, scoped_vars, contracts);
            }
        }
        BinaryOp::In | BinaryOp::NotIn => {
            if let ExpressionNode::Variable(steps) = right {
                record_var(steps, PropertyType::Array(None), scoped_vars, contracts);
            }
        }
        BinaryOp::And | BinaryOp::Or => {
            if let ExpressionNode::Variable(steps) = left {
                record_var(steps, PropertyType::Boolean, scoped_vars, contracts);
            }
            if let ExpressionNode::Variable(steps) = right {
                record_var(steps, PropertyType::Boolean, scoped_vars, contracts);
            }
        }
        BinaryOp::Equal | BinaryOp::NotEqual => {
            check_equality_inference(left, right, scoped_vars, contracts);
            check_equality_inference(right, left, scoped_vars, contracts);
        }
    }
}

fn extract_contracts<'a>(
    node: &'a ExpressionNode,
    scoped_vars: &HashSet<&'a str>,
    contracts: &mut HashMap<String, PropertyContract>,
) {
    match node {
        ExpressionNode::Variable(steps) => {
            record_var(steps, PropertyType::Any, scoped_vars, contracts);
        }
        ExpressionNode::Binary { op, left, right } => {
            extract_binary_contracts(*op, left, right, scoped_vars, contracts);
            extract_contracts(left, scoped_vars, contracts);
            extract_contracts(right, scoped_vars, contracts);
        }
        ExpressionNode::Unary { op, operand } => {
            match op {
                UnaryOp::Not => {
                    if let ExpressionNode::Variable(steps) = operand.as_ref() {
                        record_var(steps, PropertyType::Boolean, scoped_vars, contracts);
                    }
                }
                UnaryOp::Negate | UnaryOp::Plus => {
                    if let ExpressionNode::Variable(steps) = operand.as_ref() {
                        record_var(steps, PropertyType::Number, scoped_vars, contracts);
                    }
                }
            }
            extract_contracts(operand, scoped_vars, contracts);
        }
        ExpressionNode::All {
            item_var,
            collection,
            predicate,
        }
        | ExpressionNode::Any {
            item_var,
            collection,
            predicate,
        } => {
            extract_contracts(collection, scoped_vars, contracts);
            let mut inner_scoped = scoped_vars.clone();
            inner_scoped.insert(item_var.as_str());
            extract_contracts(predicate, &inner_scoped, contracts);
        }
        ExpressionNode::Ternary {
            condition,
            true_branch,
            false_branch,
        } => {
            extract_contracts(condition, scoped_vars, contracts);
            extract_contracts(true_branch, scoped_vars, contracts);
            extract_contracts(false_branch, scoped_vars, contracts);
        }
        ExpressionNode::FunctionCall { arguments, .. } => {
            for arg in arguments {
                extract_contracts(arg, scoped_vars, contracts);
            }
        }
        ExpressionNode::MethodCall {
            target, arguments, ..
        } => {
            extract_contracts(target, scoped_vars, contracts);
            for arg in arguments {
                extract_contracts(arg, scoped_vars, contracts);
            }
        }
        ExpressionNode::ArrayLiteral(elements) => {
            for elem in elements {
                extract_contracts(elem, scoped_vars, contracts);
            }
        }
        ExpressionNode::ObjectLiteral(props) => {
            for (_, expr) in props {
                extract_contracts(expr, scoped_vars, contracts);
            }
        }
        ExpressionNode::Literal(_) => {}
    }
}

fn check_equality_inference(
    var_expr: &ExpressionNode,
    const_expr: &ExpressionNode,
    scoped_vars: &HashSet<&str>,
    contracts: &mut HashMap<String, PropertyContract>,
) {
    if let (ExpressionNode::Variable(steps), ExpressionNode::Literal(c)) = (var_expr, const_expr) {
        let expected = match c {
            FactValue::Integer(_) => PropertyType::Integer,
            FactValue::Real(_) => PropertyType::Real,
            FactValue::String(_) => PropertyType::String,
            FactValue::Boolean(_) => PropertyType::Boolean,
            FactValue::Date(_) => PropertyType::Date,
            FactValue::Array(_) => PropertyType::Array(None),
            FactValue::Object(_) => PropertyType::Object,
            FactValue::Null => PropertyType::Any,
        };
        record_var(steps, expected, scoped_vars, contracts);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse_rules;

    #[test]
    fn infers_contracts_from_simple_rule() {
        let grl = r#"
            rule TestRule {
                when
                    User.Age >= 18 && User.Name == "Alice"
                then
                    User.Approved = true;
            }
        "#;
        let rules = parse_rules(grl).expect("rule parsing");
        let contracts = infer_contracts_from_rules(&rules);

        assert_eq!(contracts["User.Age"].expected_type, PropertyType::Number);
        assert_eq!(contracts["User.Name"].expected_type, PropertyType::String);
        assert_eq!(contracts["User"].expected_type, PropertyType::Object);
    }

    #[test]
    fn resolves_ref_bug_012_quantifier_exclusion() {
        let grl = r"
            rule AllVipOrders {
                when
                    all item in Cart.items: item.price > 100
                then
                    Cart.allVip = true;
            }
        ";
        let rules = parse_rules(grl).expect("rule parsing");
        let contracts = infer_contracts_from_rules(&rules);

        // Cart and Cart.items must be inferred
        assert!(contracts.contains_key("Cart"));
        assert!(contracts.contains_key("Cart.items"));

        // item and item.price must NOT be inferred as global contracts
        assert!(!contracts.contains_key("item"));
        assert!(!contracts.contains_key("item.price"));
    }
}
