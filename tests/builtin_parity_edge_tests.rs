// Copyright (c) 2026 the Sarita project authors

//! Edge cases of the built-in library where Swift `Sarita Stream` traps, depends on the host, or returns null
//! silently; the Rust engine reports an error (or a defined value) instead.

use sarita_stream::ast::action::ActionNode;
use sarita_stream::engine::{KnowledgeBase, RuleEngine, evaluate_expr};
use sarita_stream::error::{Result, StreamError};
use sarita_stream::linter::{LintCategory, RuleLinter};
use sarita_stream::model::{DataContext, FactValue};
use sarita_stream::parser::parse_rules;

fn eval(expr: &str) -> Result<FactValue> {
    let rules = parse_rules(&format!("rule T {{ when true then Out = {expr}; }}"))?;
    let mut ctx = DataContext::new();
    match rules.first().and_then(|r| r.then_scope.first()) {
        Some(ActionNode::Assign { value, .. }) => evaluate_expr(value, &mut ctx),
        other => panic!("unexpected parse of {expr}: {other:?}"),
    }
}

fn error_text(expr: &str) -> String {
    match eval(expr) {
        Err(StreamError::EvaluationError(msg)) => msg,
        other => panic!("{expr} should fail with an evaluation error, got {other:?}"),
    }
}

#[test]
fn unknown_functions_and_methods_are_errors() {
    assert!(error_text("NoSuchFn(1)").contains("Undefined function 'NoSuchFn'"));
    assert!(error_text("\"abc\".Frobnicate()").contains("Undefined method 'Frobnicate' on string"));
    // A method on a missing value stays null, as path navigation does.
    assert_eq!(eval("Missing.Trim()").ok(), Some(FactValue::Null));

    let mut kb = KnowledgeBase::new();
    for rule in
        parse_rules("rule A { when true then NoSuchAction(1); Complete(); }").unwrap_or_default()
    {
        kb.add_rule(rule);
    }
    let err = RuleEngine::new()
        .execute(&kb, &mut DataContext::new())
        .err();
    assert!(err.is_some_and(|e| e.to_string().contains("NoSuchAction")));
}

#[test]
fn linter_flags_only_names_the_engine_cannot_call() {
    let report = RuleLinter::new()
        .lint_source("rule A { when Asin(1) > 0 && NoSuch(1) then Out = Erf(1); }");
    let unknown: Vec<_> = report
        .issues
        .iter()
        .filter(|i| i.category == LintCategory::UnknownFunction)
        .map(|i| i.message.clone())
        .collect();
    assert_eq!(unknown.len(), 1, "{unknown:?}");
    assert!(unknown[0].contains("NoSuch"));
}

#[test]
fn conversions_that_trap_in_swift_are_errors() {
    // Swift: Int32(n), Int32(exp), Int(sign), UInt64(r), Int64(count), Int(days) on NaN/∞/huge values trap.
    for expr in [
        "Jn(NaN(), 1)",
        "Jn(Pow(10, 10), 1)",
        "Ldexp(1, Pow(10, 400))",
        "IsInf(1, NaN())",
        "Float64frombits(-1.0)",
        "Float64frombits(Pow(10, 400))",
        "\"ab\".Repeat(Pow(10, 400))",
        "\"ab\".Repeat(100000000)",
        "DateAddDays(0, Pow(10, 400))",
        "DateAddMonths(0, Pow(10, 18))",
        "MakeDate(NaN(), 1, 1)",
        "MakeDate(9223372036854775807, 1, 1)",
        "Sum([9223372036854775807, 1])",
        "ToJSON(NaN())",
        "ToJSON([Pow(10, 400)])",
        "LogFormat(\"%s and %s\", \"a\")",
        "Sqrt(-1)",
    ] {
        let _ = error_text(expr);
    }
    assert_eq!(
        eval("IsInf(Pow(10, 400), Pow(10, 400))").ok(),
        Some(FactValue::Boolean(true))
    );
    assert_eq!(
        eval("\"ab\".Repeat(-1)").ok(),
        Some(FactValue::String(String::new()))
    );
    assert_eq!(
        eval("DateAddDays(0, 1.9)").ok(),
        Some(FactValue::Date(86_400_000))
    );
    assert_eq!(eval("Ldexp(1, -1074)").ok(), Some(FactValue::Real(5e-324)));
    assert_eq!(
        eval("IsNaN(Float64frombits(-1))").ok(),
        Some(FactValue::Boolean(true))
    );
}

#[test]
fn dates_are_parsed_strictly_in_utc() {
    // Two-digit years depend on the current date in ICU; impossible dates are rejected, not rolled over.
    let _ = error_text("DateParse(\"09-11-26\", \"dd-MM-yy\")");
    let _ = error_text("DateParse(\"2026-02-30\")");
    let _ = error_text("DateParse(\"2026-11-09 25:00:00\")");
    let _ = error_text("DateFormat(\"2026-11-09\", \"yyyy Q\")");
    let _ = error_text("DateParse(\"2026-11-09\", \"yyyy-MM-dd 'unterminated\")");
    // An offset is honoured; the host time zone never is.
    assert_eq!(
        eval("DateDiffHours(\"2026-11-09T08:00:00-02:00\", \"2026-11-09T08:00:00Z\")").ok(),
        Some(FactValue::Real(2.0))
    );
    assert_eq!(
        eval("GetDayOfWeek(\"1970-01-01\")").ok(),
        Some(FactValue::Integer(5))
    );
    assert_eq!(
        eval("DateFormat(-1, \"yyyy-MM-dd HH:mm:ss\")").ok(),
        Some(FactValue::from("1969-12-31 23:59:59"))
    );
}

#[test]
fn foundation_semantics_are_kept_where_rust_would_differ() {
    assert_eq!(
        eval("StringReplace(\"abc\", \"\", \"x\")").ok(),
        Some(FactValue::from("abc"))
    );
    assert_eq!(
        eval("ToJSON(\"abc\".Split(\"\"))").ok(),
        Some(FactValue::from("[\"abc\"]"))
    );
    assert_eq!(
        eval("\"abc\".Index(\"\")").ok(),
        Some(FactValue::Integer(-1))
    );
    assert_eq!(
        eval("\"abc\".Count(\"\")").ok(),
        Some(FactValue::Integer(4))
    );
    // Ord::clamp would panic when low > high; Swift's min(max(..)) gives `high`.
    assert_eq!(eval("Clamp(5, 10, 0)").ok(), Some(FactValue::Integer(0)));
    assert_eq!(eval("Contains(1, 1)").ok(), Some(FactValue::Boolean(false)));
    assert_eq!(eval("IsNil()").ok(), Some(FactValue::Boolean(false)));
    assert_eq!(eval("Max(-1, -2.5)").ok(), Some(FactValue::Real(-1.0)));
}

#[test]
fn json_strings_are_escaped_and_logs_are_formatted_safely() {
    assert_eq!(
        eval("ToJSON(\"say \\\"hi\\\"\")").ok(),
        Some(FactValue::from("\"say \\\"hi\\\"\""))
    );
    assert_eq!(
        eval("ToJSON(DateParse(\"2026-11-09T08:30:00.250Z\"))").ok(),
        Some(FactValue::from("\"2026-11-09T08:30:00Z\""))
    );
    let _ = error_text("ParseJSON(\"{\")");
    assert_eq!(
        eval("LogFormat(\"%d items, %.2f%%\", 3, 2.5)").ok(),
        Some(FactValue::from("3 items, 2.50%"))
    );
    assert_eq!(eval("Log(\"n =\", 3)").ok(), Some(FactValue::from("n = 3")));
    let _ = error_text("RegexMatch(\"a\", \"(\")");
}

#[test]
fn bessel_values_match_reference_tables() {
    // Reference values computed with mpmath at 30 digits.
    for (expr, want) in [
        ("J0(10)", -0.245_935_764_451_348_3),
        ("J1(10)", 0.043_472_746_168_861_44),
        ("J0(100)", 0.019_985_850_304_223_122),
        ("J1(-1)", -0.440_050_585_744_933_5),
        ("Jn(5, 10)", -0.234_061_528_186_793_6),
        ("Jn(10, 1)", 2.630_615_123_687_453e-10),
        ("Jn(-3, 2)", -0.128_943_249_474_402_05),
        ("Jn(3, 0.5)", 0.002_563_729_994_587_244),
    ] {
        let got = eval(expr).ok().and_then(|v| v.as_f64()).unwrap_or(f64::NAN);
        assert!(
            (got - want).abs() <= 1e-13_f64.max(1e-11 * want.abs()),
            "{expr} = {got}, want {want}"
        );
    }
}
