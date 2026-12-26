// Copyright (c) 2026 the Sarita project authors

//! Integration tests for Milestone M20: Telemetry, Execution Tracing & Rule Event Listeners.

use sarita_stream::error::StreamError;
use sarita_stream::parser::GRLParser;
use sarita_stream::prelude::*;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

#[test]
fn test_execution_tracing_and_report_format() {
    let grl = r#"
    rule SetSpeed "Sets vehicle speed" salience 10 {
        when
            Vehicle.Throttle > 50
        then
            Vehicle.Speed = 80;
            retract("SetSpeed");
    }
    "#;

    let rules = GRLParser::from_script(grl).unwrap().parse_rules().unwrap();
    let mut kb = KnowledgeBase::new();
    for rule in rules {
        kb.add_rule(rule);
    }

    let mut context = DataContext::new();
    let mut vehicle: HashMap<String, FactValue> = HashMap::new();
    vehicle.insert("Throttle".into(), FactValue::Integer(70));
    vehicle.insert("Speed".into(), FactValue::Integer(0));
    context.insert("Vehicle", vehicle);

    let engine = RuleEngine::new().with_tracing(true);
    let report = engine.execute(&kb, &mut context).unwrap();

    assert_eq!(report.total_cycles, 1);
    assert_eq!(report.fired_rules, vec!["SetSpeed"]);
    assert_eq!(report.traces.len(), 1);

    let trace = &report.traces[0];
    assert_eq!(trace.rule_name, "SetSpeed");
    assert_eq!(trace.salience, 10);
    assert_eq!(trace.cycle, 1);

    let display_output = format!("{report}");
    assert!(display_output.contains("Sarita Stream Execution Trace"));
    assert!(display_output.contains("Rule Chain: SetSpeed"));
}

#[test]
fn test_audit_logger_listener_lifecycle() {
    let grl = r#"
    rule StepOne "First step" salience 20 {
        when
            Counter == 0
        then
            Counter = 1;
    }
    rule StepTwo "Second step" salience 10 {
        when
            Counter == 1
        then
            Counter = 2;
    }
    "#;

    let rules = GRLParser::from_script(grl).unwrap().parse_rules().unwrap();
    let mut kb = KnowledgeBase::new();
    for rule in rules {
        kb.add_rule(rule);
    }

    let audit_logger = Arc::new(AuditLoggerListener::new());
    let engine =
        RuleEngine::new().with_listener(Arc::clone(&audit_logger) as Arc<dyn RuleEventListener>);

    let mut context = DataContext::new();
    context.insert("Counter", 0);

    let report = engine.execute(&kb, &mut context).unwrap();
    assert_eq!(report.total_cycles, 2);

    let events = audit_logger.events();
    assert!(
        events
            .iter()
            .any(|e| e.starts_with("before_engine_execute"))
    );
    assert!(
        events
            .iter()
            .any(|e| e.contains("before_rule_fired: 'StepOne'"))
    );
    assert!(
        events
            .iter()
            .any(|e| e.contains("after_rule_fired: 'StepOne'"))
    );
    assert!(
        events
            .iter()
            .any(|e| e.contains("before_rule_fired: 'StepTwo'"))
    );
    assert!(
        events
            .iter()
            .any(|e| e.contains("after_rule_fired: 'StepTwo'"))
    );
    assert!(
        events
            .iter()
            .any(|e| e.starts_with("after_engine_execute: 2 cycles"))
    );
}

#[test]
fn test_metrics_event_listener_counts() {
    let grl = r#"
    rule Match1 "First rule" salience 10 {
        when
            Value > 10
        then
            Value = 5;
    }
    "#;

    let rules = GRLParser::from_script(grl).unwrap().parse_rules().unwrap();
    let mut kb = KnowledgeBase::new();
    for rule in rules {
        kb.add_rule(rule);
    }

    let metrics = Arc::new(MetricsEventListener::new());
    let engine =
        RuleEngine::new().with_listener(Arc::clone(&metrics) as Arc<dyn RuleEventListener>);

    let mut context = DataContext::new();
    context.insert("Value", 20);

    engine.execute(&kb, &mut context).unwrap();

    assert!(metrics.evaluations() >= 1);
    assert_eq!(metrics.matches(), 1);
    assert_eq!(metrics.firings(), 1);
    assert!(metrics.fact_changes() >= 1);
    assert_eq!(metrics.errors(), 0);
}

/// Verifies that when max cycles is exceeded, `on_engine_error` is
/// guaranteed to be dispatched, closing open telemetry spans and timers.
#[test]
fn test_ref_bug_042_elimination_guaranteed_error_hook_on_max_cycles() {
    struct ErrorSpyListener {
        error_called: AtomicBool,
        last_error: Mutex<Option<String>>,
    }

    impl RuleEventListener for ErrorSpyListener {
        fn on_engine_error(&self, err: &StreamError, _context: &DataContext) {
            self.error_called.store(true, Ordering::SeqCst);
            *self.last_error.lock().unwrap() = Some(format!("{err:?}"));
        }
    }

    let grl = r#"
    rule InfinitePing "Infinite ping" salience 10 {
        when
            Flag == true
        then
            Flag = true;
    }
    "#;

    let rules = GRLParser::from_script(grl).unwrap().parse_rules().unwrap();
    let mut kb = KnowledgeBase::new();
    for rule in rules {
        kb.add_rule(rule);
    }

    let spy = Arc::new(ErrorSpyListener {
        error_called: AtomicBool::new(false),
        last_error: Mutex::new(None),
    });

    let engine = RuleEngine::new()
        .with_max_cycles(5)
        .with_listener(Arc::clone(&spy) as Arc<dyn RuleEventListener>);

    let mut context = DataContext::new();
    context.insert("Flag", true);

    let result = engine.execute(&kb, &mut context);
    assert!(result.is_err());
    assert!(matches!(
        result.unwrap_err(),
        StreamError::MaxCycleExceeded(5)
    ));

    assert!(
        spy.error_called.load(Ordering::SeqCst),
        "on_engine_error MUST be called on MaxCycleExceeded, eliminating REF-BUG-042"
    );
    let captured_err = spy.last_error.lock().unwrap().clone();
    assert!(captured_err.unwrap().contains("MaxCycleExceeded"));
}

/// Verifies that reentrant fact mutations inside an observer hook
/// do NOT cause infinite recursive loop and stack overflow.
#[test]
fn test_ref_bug_044_elimination_reentrancy_guard_prevents_stack_overflow() {
    struct ReentrantMutatingListener {
        mutations_attempted: AtomicU64,
        dispatcher_ref: Arc<TelemetryDispatcher>,
    }

    impl RuleEventListener for ReentrantMutatingListener {
        fn on_fact_added(&self, _key: &str, value: &FactValue) {
            self.mutations_attempted.fetch_add(1, Ordering::SeqCst);
            // Reentrantly trigger fact addition - this MUST be suppressed by the reentrancy barrier!
            self.dispatcher_ref
                .dispatch_fact_added("ReentrantKey", value);
        }
    }

    let dispatcher = Arc::new(TelemetryDispatcher::new());
    let listener = Arc::new(ReentrantMutatingListener {
        mutations_attempted: AtomicU64::new(0),
        dispatcher_ref: Arc::clone(&dispatcher),
    });

    dispatcher.add_listener(listener.clone());

    // Dispatch a fact added event
    dispatcher.dispatch_fact_added("InitialKey", &FactValue::Integer(42));

    // The listener should have executed its hook once; the reentrant attempt was safely suppressed!
    assert_eq!(listener.mutations_attempted.load(Ordering::SeqCst), 1);
}
