// Copyright (c) 2026 the Sarita project authors

//! Integration tests for fact watcher callbacks and RAII listener unregistration tokens.

use sarita_stream::engine::{KnowledgeBase, RuleEngine};
use sarita_stream::model::{DataContext, FactValue};
use sarita_stream::parser::GRLParser;
use sarita_stream::telemetry::{AuditLoggerListener, FactWatcherListener, RuleEventListener};
use std::sync::{Arc, Mutex};

#[test]
fn test_fact_watcher_listener_callbacks() {
    let watcher = Arc::new(FactWatcherListener::new());
    let captured_val = Arc::new(Mutex::new(None));
    let captured_clone = Arc::clone(&captured_val);

    watcher.watch("Temperature", move |val| {
        if let FactValue::Real(r) = val {
            *captured_clone.lock().unwrap() = Some(*r);
        }
    });

    let engine =
        RuleEngine::new().with_listener(Arc::clone(&watcher) as Arc<dyn RuleEventListener>);
    let mut kb = KnowledgeBase::new();
    kb.add_rule(
        GRLParser::from_script(
            r#"
        rule UpdateTemp "Sets temperature" salience 10 {
            when
                SensorActive == true
            then
                Temperature = 36.6;
                retract("UpdateTemp");
        }
        "#,
        )
        .unwrap()
        .parse_rules()
        .unwrap()
        .remove(0),
    );

    let mut context = DataContext::new();
    context.insert("SensorActive", true);
    context.insert("Temperature", 20.0);

    engine.execute(&kb, &mut context).unwrap();

    let final_val = *captured_val.lock().unwrap();
    assert_eq!(final_val, Some(36.6));
}

#[test]
fn test_listener_unregistration_via_subscription_token() {
    let logger = Arc::new(AuditLoggerListener::new());
    let engine = RuleEngine::new();
    let token = engine.add_listener(Arc::clone(&logger) as Arc<dyn RuleEventListener>);

    let kb = KnowledgeBase::new();
    let mut context = DataContext::new();
    engine.execute(&kb, &mut context).unwrap();
    assert_eq!(logger.events().len(), 2); // before & after

    // Unregister listener
    let removed = engine.remove_listener(token);
    assert!(removed);

    // Second execution: logger should receive no new events
    engine.execute(&kb, &mut context).unwrap();
    assert_eq!(logger.events().len(), 2);
}
