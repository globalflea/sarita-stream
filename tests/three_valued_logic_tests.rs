// Copyright (c) 2026 the Sarita project authors

//! Opt-in three-valued (Kleene) logic: a missing value is unknown, not false. Expected values are the Kleene truth
//! tables (as SQL defines them for NULL), written out by hand.

use sarita_stream::ast::action::ActionNode;
use sarita_stream::engine::{KnowledgeBase, RuleEngine, evaluate_expr};
use sarita_stream::error::Result;
use sarita_stream::model::{DataContext, FactValue};
use sarita_stream::parser::parse_rules;
use std::collections::HashMap;

const T: FactValue = FactValue::Boolean(true);
const F: FactValue = FactValue::Boolean(false);
const U: FactValue = FactValue::Null;

/// `Item` with pe = 30 and no `peg`, plus the three truth values as facts.
fn context(three_valued: bool) -> DataContext {
    let mut ctx = DataContext::new();
    ctx.set_three_valued_logic(three_valued);
    let mut item = HashMap::new();
    item.insert("pe".to_string(), FactValue::Real(30.0));
    item.insert("flag".to_string(), FactValue::Null);
    ctx.insert("Item", FactValue::Object(item));
    ctx.insert("Yes", T);
    ctx.insert("No", F);
    ctx.insert("Unknown", U);
    ctx
}

fn eval(expr: &str, three_valued: bool) -> Result<FactValue> {
    let rules = parse_rules(&format!("rule T {{ when true then Out = {expr}; }}"))?;
    let mut ctx = context(three_valued);
    match rules.first().and_then(|r| r.then_scope.first()) {
        Some(ActionNode::Assign { value, .. }) => evaluate_expr(value, &mut ctx),
        other => panic!("unexpected parse of {expr}: {other:?}"),
    }
}

fn kleene(expr: &str) -> FactValue {
    eval(expr, true).unwrap_or_else(|e| panic!("{expr}: {e}"))
}

#[test]
fn and_or_not_follow_the_kleene_tables() {
    let names = [("Yes", T), ("No", F), ("Unknown", U)];
    // AND: false wins; OR: true wins; otherwise unknown with an unknown side.
    let and = |a: &FactValue, b: &FactValue| match (a, b) {
        (FactValue::Boolean(false), _) | (_, FactValue::Boolean(false)) => F,
        (FactValue::Boolean(true), FactValue::Boolean(true)) => T,
        _ => U,
    };
    let or = |a: &FactValue, b: &FactValue| match (a, b) {
        (FactValue::Boolean(true), _) | (_, FactValue::Boolean(true)) => T,
        (FactValue::Boolean(false), FactValue::Boolean(false)) => F,
        _ => U,
    };
    for (ln, lv) in &names {
        for (rn, rv) in &names {
            assert_eq!(
                kleene(&format!("{ln} && {rn}")),
                and(lv, rv),
                "{ln} && {rn}"
            );
            assert_eq!(kleene(&format!("{ln} || {rn}")), or(lv, rv), "{ln} || {rn}");
        }
    }
    assert_eq!(
        (kleene("!Yes"), kleene("!No"), kleene("!Unknown")),
        (F, T, U)
    );
}

#[test]
fn comparisons_and_arithmetic_with_a_missing_value_are_unknown() {
    for expr in [
        "Item.peg <= 20",
        "Item.peg > 20",
        "!(Item.peg > 20)",
        "Item.peg != 5",
        "Item.peg == 5",
        "Item.peg + 1 > 0",
        "-Item.peg < 0",
        "Item.peg in [1, 2]",
    ] {
        assert_eq!(kleene(expr), U, "{expr}");
    }
    // Known values compare as before; a false side decides an AND even when the other is unknown.
    assert_eq!(kleene("Item.pe > 20"), T);
    assert_eq!(kleene("Item.pe > 0 && Item.pe <= 20 && Item.peg <= 1.2"), F);
    assert_eq!(kleene("Item.pe > 0 && Item.peg <= 1.2"), U);
    assert_eq!(kleene("Item.pe > 20 || Item.peg <= 1.2"), T);
    // `== nil` / `!= nil` remain plain tests, so rules can still ask whether a value is known.
    assert_eq!(
        (
            kleene("Item.peg == nil"),
            kleene("Item.peg != nil"),
            kleene("nil == Item.pe")
        ),
        (T, F, F)
    );
    assert_eq!(kleene("Item.flag ? 1 : 2"), U);
}

#[test]
fn the_default_two_valued_logic_is_unchanged() {
    let two = |e: &str| eval(e, false).unwrap_or_else(|err| panic!("{e}: {err}"));
    assert_eq!(two("Item.peg <= 20"), F);
    assert_eq!(
        two("!(Item.peg > 20)"),
        T,
        "the reason three-valued logic exists"
    );
    assert_eq!(two("Item.peg != 5"), T);
    assert_eq!(two("Unknown && Yes"), F);
    assert_eq!(two("Unknown || Yes"), T);
    assert_eq!(two("!Unknown"), T);
}

#[test]
fn rules_fire_only_on_true_and_verdicts_keep_all_three_values() -> Result<()> {
    let script = r#"
rule A "fires on true" { when Item.pe > 20 then Out.a = true; Retract("A"); }
rule B "negated unknown" { when !(Item.peg > 20) then Out.b = true; Retract("B"); }
rule V "verdicts" {
    when true
    then
        Out.pass = Item.pe > 20;
        Out.fail = Item.pe <= 20;
        Out.unknown = Item.pe > 0 && Item.peg <= 1.2;
        Retract("V");
}
"#;
    let mut kb = KnowledgeBase::new();
    for rule in parse_rules(script)? {
        kb.add_rule(rule);
    }
    let mut ctx = context(true);
    ctx.insert("Out", FactValue::Object(HashMap::new()));
    RuleEngine::new().execute(&kb, &mut ctx)?;
    let Some(FactValue::Object(out)) = ctx.get("Out") else {
        panic!("no Out")
    };
    assert_eq!(out.get("a"), Some(&T));
    assert_eq!(out.get("b"), None, "an unknown condition doesn't fire");
    assert_eq!(
        (out.get("pass"), out.get("fail"), out.get("unknown")),
        (Some(&T), Some(&F), Some(&U))
    );
    Ok(())
}
