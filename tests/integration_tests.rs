// Copyright (c) 2026 the Sarita project authors

//! Integration tests verifying public crate API and end-to-end rule execution.

use sarita_stream::prelude::*;

#[test]
fn engine_smoke_test() {
    let mut context = DataContext::new();
    context.insert("Score", 95);

    let kb = KnowledgeBase::new();
    let engine = RuleEngine::new();

    let result = engine.execute(&kb, &mut context);
    assert!(result.is_ok());
    assert_eq!(context.get("Score"), Some(&FactValue::Integer(95)));
}
