// Copyright (c) 2026 the Sarita project authors

//! Comprehensive integration tests for temporal clocks, schedulers, and guarded FSMs.

use sarita_stream::parser::parse_rules;
use sarita_stream::prelude::*;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

#[test]
fn virtual_clock_deterministic_advancement() {
    let clock = VirtualClock::new();
    let baseline = clock.now();

    clock.advance(Duration::from_secs(60));
    assert_eq!(clock.now(), baseline + Duration::from_secs(60));

    clock.advance(Duration::from_millis(500));
    assert_eq!(
        clock.now(),
        baseline + Duration::from_secs(60) + Duration::from_millis(500)
    );
}

#[test]
fn scheduler_one_shot_timer_fires_with_virtual_clock() {
    let clock = Arc::new(VirtualClock::new());
    let scheduler = RuleTimerScheduler::new(clock.clone());

    let fire_count = Arc::new(AtomicUsize::new(0));
    let count_clone = Arc::clone(&fire_count);

    scheduler.set_on_timer_fired(move |entry| {
        if entry.id == "HeartbeatAlarm" {
            count_clone.fetch_add(1, Ordering::SeqCst);
        }
    });

    scheduler.set_timer(
        "HeartbeatAlarm",
        Duration::from_secs(10),
        "HeartbeatTimeout",
    );
    assert!(scheduler.is_timer_active("HeartbeatAlarm"));
    assert_eq!(scheduler.active_timer_ids(), vec!["HeartbeatAlarm"]);

    // Ensure spawned timer task has registered its waiter on the virtual clock
    while clock.pending_waiters() == 0 {
        std::thread::yield_now();
    }

    // Advance time before deadline
    clock.advance(Duration::from_secs(5));
    assert_eq!(fire_count.load(Ordering::SeqCst), 0);
    assert!(scheduler.is_timer_active("HeartbeatAlarm"));

    // Advance time past deadline
    clock.advance(Duration::from_secs(5));
    let mut spins = 0;
    while fire_count.load(Ordering::SeqCst) == 0 && spins < 500 {
        std::thread::sleep(Duration::from_millis(1));
        spins += 1;
    }

    assert_eq!(fire_count.load(Ordering::SeqCst), 1);
    assert!(!scheduler.is_timer_active("HeartbeatAlarm"));
}

#[test]
fn scheduler_timer_cancellation() {
    let clock = Arc::new(VirtualClock::new());
    let scheduler = RuleTimerScheduler::new(clock.clone());

    let fire_count = Arc::new(AtomicUsize::new(0));
    let count_clone = Arc::clone(&fire_count);

    scheduler.set_on_timer_fired(move |_| {
        count_clone.fetch_add(1, Ordering::SeqCst);
    });

    scheduler.set_timer("CancelMe", Duration::from_secs(20), "Alert");
    assert!(scheduler.is_timer_active("CancelMe"));

    while clock.pending_waiters() == 0 {
        std::thread::yield_now();
    }

    let cancelled = scheduler.cancel_timer("CancelMe");
    assert!(cancelled);
    assert!(!scheduler.is_timer_active("CancelMe"));

    // Advance clock past expiration
    clock.advance(Duration::from_secs(30));
    std::thread::sleep(Duration::from_millis(10));

    assert_eq!(fire_count.load(Ordering::SeqCst), 0);
}

#[test]
fn scheduler_ref_bug_017_zero_interval_rejected() {
    let clock = Arc::new(VirtualClock::new());
    let scheduler = RuleTimerScheduler::new(clock);

    let result = scheduler.set_interval("ZeroTicker", Duration::ZERO, "Tick");
    assert!(result.is_err());
    let err = result.err().unwrap().to_string();
    assert!(err.contains("must be strictly positive"));
}

#[test]
fn scheduler_context_integration() {
    let clock = Arc::new(VirtualClock::new());
    let scheduler = RuleTimerScheduler::new(clock);

    scheduler.set_timer("ActiveAlarm", Duration::from_secs(100), "Alarm");
    assert!(scheduler.is_timer_active("ActiveAlarm"));
    assert!(!scheduler.is_timer_active("Unknown"));

    let entry = scheduler.get_entry("ActiveAlarm").expect("entry present");
    let mut context = DataContext::new();
    scheduler.assert_into_context(&entry, &mut context);

    let event_fact = context.get("Event").expect("Event fact asserted");
    if let FactValue::Object(map) = event_fact {
        assert_eq!(map.get("Type"), Some(&FactValue::String("Alarm".into())));
        assert_eq!(
            map.get("TimerId"),
            Some(&FactValue::String("ActiveAlarm".into()))
        );
        assert_eq!(map.get("Handled"), Some(&FactValue::Boolean(false)));
    } else {
        panic!("Expected Object FactValue for Event");
    }

    let _ = scheduler.cancel_timer("ActiveAlarm");
    assert!(!scheduler.is_timer_active("ActiveAlarm"));
}

#[test]
fn typestate_machine_lifecycle() {
    #[derive(Clone, Copy)]
    struct DeviceTelemetry {
        temperature_c: f64,
        voltage_v: f64,
    }

    let device = DeviceTelemetry {
        temperature_c: 42.0,
        voltage_v: 12.4,
    };

    let fsm = TypestateMachine::new(device);
    assert_eq!(fsm.current_state(), "Idle");

    // Guard failing
    let failed = fsm.clone().activate(|d| d.temperature_c > 100.0);
    assert!(failed.is_err());

    // Guard passing
    let active = fsm
        .activate(|d| d.temperature_c <= 50.0 && d.voltage_v >= 12.0)
        .expect("activation guard passes");
    assert_eq!(active.current_state(), "Active");

    let suspended = active.suspend();
    assert_eq!(suspended.current_state(), "Suspended");

    let resumed = suspended.resume();
    assert_eq!(resumed.current_state(), "Active");

    let terminated = resumed.terminate();
    assert_eq!(terminated.current_state(), "Terminated");
    let unwrapped = terminated.into_context();
    assert!((unwrapped.temperature_c - 42.0).abs() < f64::EPSILON);
}

#[test]
fn runtime_guarded_fsm_execution() {
    struct ElevatorContext {
        door_closed: bool,
        floor: u32,
    }

    let mut fsm = RuntimeFsm::new("Stationary");
    fsm.add_transition("Stationary", "MoveUp", "Moving", |ctx: &ElevatorContext| {
        ctx.door_closed && ctx.floor < 10
    });
    fsm.add_transition("Moving", "Arrive", "Stationary", |ctx: &ElevatorContext| {
        ctx.floor > 0
    });

    let mut ctx = ElevatorContext {
        door_closed: false,
        floor: 1,
    };

    // Transition rejected because door is open
    let moved = fsm.dispatch("MoveUp", &ctx).expect("dispatch");
    assert!(!moved);
    assert_eq!(fsm.current_state(), "Stationary");

    // Close door and dispatch again
    ctx.door_closed = true;
    let moved_ok = fsm.dispatch("MoveUp", &ctx).expect("dispatch");
    assert!(moved_ok);
    assert_eq!(fsm.current_state(), "Moving");

    let arrived = fsm.dispatch("Arrive", &ctx).expect("dispatch");
    assert!(arrived);
    assert_eq!(fsm.current_state(), "Stationary");

    assert_eq!(fsm.history().len(), 2);
}

#[test]
fn scheduler_grl_builtin_functions_attached_to_context() {
    let clock = Arc::new(VirtualClock::new());
    let scheduler = RuleTimerScheduler::new(clock);

    let mut ctx = DataContext::new();
    scheduler.attach_to_context(&mut ctx);
    ctx.insert("Trigger", true);

    let grl = r#"
    rule ArmAndCheckTimer salience 100 {
        when
            Trigger == true && !IsTimerActive("OrderTimeout")
        then
            SetTimer("OrderTimeout", 30, "OrderExpired");
            TimerArmed = IsTimerActive("OrderTimeout");
            Trigger = false;
    }
    "#;

    let mut kb = KnowledgeBase::new();
    for rule in parse_rules(grl).expect("parse GRL") {
        kb.add_rule(rule);
    }

    let engine = RuleEngine::new();
    let report = engine.execute(&kb, &mut ctx).expect("execute");
    assert_eq!(report.fired_rules, vec!["ArmAndCheckTimer"]);
    assert_eq!(ctx.get("TimerArmed"), Some(&FactValue::Boolean(true)));
    assert!(scheduler.is_timer_active("OrderTimeout"));

    let cancel_grl = r#"
    rule CancelExistingTimer salience 50 {
        when
            IsTimerActive("OrderTimeout")
        then
            CancelTimer("OrderTimeout");
            TimerCancelled = !IsTimerActive("OrderTimeout");
    }
    "#;
    let mut kb2 = KnowledgeBase::new();
    for rule in parse_rules(cancel_grl).expect("parse GRL") {
        kb2.add_rule(rule);
    }
    let report2 = engine.execute(&kb2, &mut ctx).expect("execute cancel");
    assert_eq!(report2.fired_rules, vec!["CancelExistingTimer"]);
    assert_eq!(ctx.get("TimerCancelled"), Some(&FactValue::Boolean(true)));
    assert!(!scheduler.is_timer_active("OrderTimeout"));
}
