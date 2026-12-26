// Copyright (c) 2026 the Sarita project authors

//! Integration tests for intra-cycle parallel candidate evaluation across concurrent tasks.

use std::sync::Arc;

use sarita_stream::parser::GRLParser;
use sarita_stream::prelude::*;
use sarita_stream::telemetry::{MetricsEventListener, TelemetryDispatcher};

fn build_ruleset() -> KnowledgeBase {
    let grl = r#"
    rule Rule1 salience 100 {
        when
            metric.val > 10 && metric.val < 50
        then
            metric.matched = true;
    }

    rule Rule2 salience 200 {
        when
            metric.val >= 50
        then
            metric.matched = true;
    }

    rule Rule3 salience 300 {
        when
            metric.tag == "ALPHA"
        then
            metric.matched = true;
    }

    rule Rule4 salience 400 {
        when
            metric.tag == "BETA"
        then
            metric.matched = true;
    }
    "#;

    let mut parser = GRLParser::from_script(grl).expect("parser init");
    let rules = parser.parse_rules().expect("parse rules");
    let mut kb = KnowledgeBase::new();
    for rule in rules {
        kb.add_rule(rule);
    }
    kb
}

#[tokio::test]
async fn test_evaluate_candidates_parallel_matches_sequential() {
    let kb = build_ruleset();
    let rules = kb.rules();

    let mut context = DataContext::new();
    let mut metric_map = std::collections::HashMap::new();
    metric_map.insert("val".to_string(), FactValue::Integer(25));
    metric_map.insert("tag".to_string(), FactValue::String("ALPHA".to_string()));
    context.insert("metric", FactValue::Object(metric_map));

    let engine = RuleEngine::new();
    let mut wm_seq = WorkingMemory::new();
    let mut wm_par = WorkingMemory::new();

    // 1. Sequential evaluation
    let mut seq_matched = Vec::new();
    for rule in rules {
        if wm_seq.evaluate(rule, &mut context).expect("eval") {
            seq_matched.push(rule.name.clone());
        }
    }

    // 2. Parallel evaluation
    let par_candidates = engine
        .evaluate_candidates_parallel(rules, &mut wm_par, &context)
        .await
        .expect("parallel eval");
    let mut par_matched: Vec<String> = par_candidates.into_iter().map(|r| r.name).collect();

    seq_matched.sort();
    par_matched.sort();

    // Both Rule1 (25 is in (10, 50)) and Rule3 (tag == "ALPHA") must match
    assert_eq!(seq_matched, vec!["Rule1", "Rule3"]);
    assert_eq!(par_matched, seq_matched);
}

#[tokio::test]
async fn test_evaluate_candidates_parallel_working_memory_cache_coherence() {
    let kb = build_ruleset();
    let rules = kb.rules();

    let mut context = DataContext::new();
    let mut metric_map = std::collections::HashMap::new();
    metric_map.insert("val".to_string(), FactValue::Integer(25));
    metric_map.insert("tag".to_string(), FactValue::String("BETA".to_string()));
    context.insert("metric", FactValue::Object(metric_map));

    let engine = RuleEngine::new();
    let mut wm = WorkingMemory::new();

    // First call: uncomputed, evaluates in parallel and populates cache
    let candidates1 = engine
        .evaluate_candidates_parallel(rules, &mut wm, &context)
        .await
        .expect("eval 1");
    let names1: Vec<String> = candidates1.into_iter().map(|r| r.name).collect();
    assert!(names1.contains(&"Rule1".to_string()));
    assert!(names1.contains(&"Rule4".to_string()));

    // Second call: must hit cache for all 4 rules
    let candidates2 = engine
        .evaluate_candidates_parallel(rules, &mut wm, &context)
        .await
        .expect("eval 2");
    let names2: Vec<String> = candidates2.into_iter().map(|r| r.name).collect();
    assert_eq!(names1.len(), names2.len());

    // Invalidate Rule1 and re-evaluate
    wm.invalidate("metric.val");
    let candidates3 = engine
        .evaluate_candidates_parallel(rules, &mut wm, &context)
        .await
        .expect("eval 3");
    assert_eq!(candidates3.len(), names1.len());
}

#[tokio::test]
async fn test_evaluate_candidates_parallel_telemetry_dispatching() {
    let kb = build_ruleset();
    let rules = kb.rules();

    let mut context = DataContext::new();
    let mut metric_map = std::collections::HashMap::new();
    metric_map.insert("val".to_string(), FactValue::Integer(100));
    metric_map.insert("tag".to_string(), FactValue::String("NONE".to_string()));
    context.insert("metric", FactValue::Object(metric_map));

    let metrics_listener = Arc::new(MetricsEventListener::new());
    let dispatcher = Arc::new(TelemetryDispatcher::new());
    dispatcher.add_listener(Arc::clone(&metrics_listener) as Arc<dyn RuleEventListener>);

    let mut wm = WorkingMemory::new();
    let candidates = sarita_stream::engine::engine_parallel::evaluate_candidates_parallel(
        rules,
        &mut wm,
        &context,
        &dispatcher,
    )
    .await
    .expect("parallel eval");

    // Only Rule2 (val >= 50) matches
    assert_eq!(candidates.len(), 1);
    assert_eq!(candidates[0].name, "Rule2");

    // Telemetry must have recorded 4 rule evaluations
    assert_eq!(metrics_listener.evaluations(), 4);
}
