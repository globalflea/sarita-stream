// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Unit tests for [`DataContext`](crate::model::data_context::DataContext).

#[cfg(test)]
mod tests {
    use crate::model::data_context::{DataContext, FactListenerHandle};
    use crate::model::fact_value::FactValue;
    use crate::telemetry::FactChangeEvent;
    use std::sync::{Arc, Mutex};

    #[test]
    fn lexical_scoping_resolves_ref_bug_001() {
        let mut ctx = DataContext::new();
        ctx.insert("GlobalFact", 100);

        // Frame 0: Outer local scope declares $x
        ctx.push_local_scope();
        ctx.set_local("$x", 10);
        assert_eq!(ctx.get("$x"), Some(&FactValue::Integer(10)));

        // Frame 1: Inner local scope pushes a new frame
        ctx.push_local_scope();
        ctx.set_local("$y", 20);

        assert_eq!(ctx.get("$x"), Some(&FactValue::Integer(10)));
        assert_eq!(ctx.get("$y"), Some(&FactValue::Integer(20)));

        let before_change_count = ctx.change_count();
        ctx.set("$x", 99);
        assert_eq!(ctx.get("$x"), Some(&FactValue::Integer(99)));
        assert_eq!(ctx.change_count(), before_change_count);
        assert!(!ctx.all_facts().contains_key("$x"));

        ctx.pop_local_scope();
        assert_eq!(ctx.get("$x"), Some(&FactValue::Integer(99)));
        assert_eq!(ctx.get("$y"), None);

        ctx.pop_local_scope();
        assert_eq!(ctx.get("$x"), None);
        assert_eq!(ctx.get("GlobalFact"), Some(&FactValue::Integer(100)));
    }

    #[test]
    fn retractions_and_change_tracking() {
        let mut ctx = DataContext::new();
        ctx.insert("Status", "Active");
        assert_eq!(ctx.change_count(), 1);
        assert!(ctx.modified_keys().contains("Status"));

        ctx.reset_change_count();
        assert_eq!(ctx.change_count(), 0);
        assert!(ctx.modified_keys().is_empty());

        ctx.retract_fact("Status");
        assert!(ctx.is_retracted("Status"));
        assert_eq!(ctx.get("Status"), None);

        ctx.reset_retractions();
        assert!(!ctx.is_retracted("Status"));
        assert_eq!(ctx.get("Status"), Some(&FactValue::from("Active")));
    }

    #[test]
    fn fact_change_listener_notifications() {
        let recorded = Arc::new(Mutex::new(Vec::new()));
        let recorded_clone = Arc::clone(&recorded);

        let mut ctx = DataContext::new();
        ctx.set_change_listener(Some(FactListenerHandle(Arc::new(move |event| {
            recorded_clone.lock().unwrap().push(event.clone());
        }))));

        ctx.insert("Counter", 1);
        ctx.insert("Counter", 2);
        ctx.retract_fact("Counter");

        let events = recorded.lock().unwrap().clone();
        assert_eq!(events.len(), 3);
        assert_eq!(
            events[0],
            FactChangeEvent::Added {
                key: "Counter".to_string(),
                value: FactValue::Integer(1),
            }
        );
        assert_eq!(
            events[1],
            FactChangeEvent::Modified {
                key: "Counter".to_string(),
                old_value: FactValue::Integer(1),
                new_value: FactValue::Integer(2),
            }
        );
        assert_eq!(
            events[2],
            FactChangeEvent::Removed {
                key: "Counter".to_string(),
                value: FactValue::Integer(2),
            }
        );
    }
}
