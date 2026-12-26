// Copyright (c) 2026 the Sarita project authors

//! Comprehensive integration tests for Hierarchical Ruleflow Pipelines and Knowledge Stratification.

use sarita_stream::parser::GRLParser;
use sarita_stream::prelude::*;
use std::collections::HashMap;

fn build_kb(grl: &str) -> KnowledgeBase {
    let mut parser = GRLParser::from_script(grl).expect("parser initialization should succeed");
    let rules = parser.parse_rules().expect("rules parsing should succeed");
    let mut kb = KnowledgeBase::new();
    for rule in rules {
        kb.add_rule(rule);
    }
    kb
}

#[test]
fn test_three_stage_pipeline_executes_sequentially() {
    let grl1 = r"
    rule NormalizeSpeed salience 950 {
        when
            speed_mph > 0.0
        then
            speed_kmh = speed_mph * 1.60934;
    }
    ";
    let kb1 = build_kb(grl1);

    let grl2 = r"
    rule ExtractSpeedingFeature salience 800 {
        when
            speed_kmh > 100.0
        then
            is_speeding = true;
    }
    ";
    let kb2 = build_kb(grl2);

    let grl3 = r#"
    rule EnactIntervention salience 200 {
        when
            is_speeding == true
        then
            alert_dispatched = true;
            dispatch_priority = "HIGH";
    }
    "#;
    let kb3 = build_kb(grl3);

    let pipeline = RuleflowPipeline::new()
        .with_stage(
            PipelineStage::new("Normalization", kb1).with_postcondition(|ctx| {
                let speed_kmh = ctx
                    .get("speed_kmh")
                    .and_then(FactValue::as_f64)
                    .unwrap_or(0.0);
                if speed_kmh > 100.0 {
                    Ok(true)
                } else {
                    Err("speed_kmh not computed above 100.0".to_string())
                }
            }),
        )
        .with_stage(
            PipelineStage::new("FeatureExtraction", kb2).with_postcondition(|ctx| {
                if ctx.get("is_speeding").and_then(FactValue::as_bool) == Some(true) {
                    Ok(true)
                } else {
                    Err("is_speeding not asserted".to_string())
                }
            }),
        )
        .with_stage(
            PipelineStage::new("Directives", kb3).with_postcondition(|ctx| {
                if ctx.get("alert_dispatched").and_then(FactValue::as_bool) == Some(true) {
                    Ok(true)
                } else {
                    Err("alert_dispatched not asserted".to_string())
                }
            }),
        );

    let mut context = DataContext::new();
    context.insert("speed_mph", 75.0);

    let engine = RuleEngine::new();
    let result = pipeline.execute_sync(&mut context, &engine);
    assert!(result.is_ok(), "pipeline execution should succeed");

    assert_eq!(
        context.get("is_speeding").and_then(FactValue::as_bool),
        Some(true)
    );
    assert_eq!(
        context.get("alert_dispatched").and_then(FactValue::as_bool),
        Some(true)
    );
    assert_eq!(
        context.get("dispatch_priority").and_then(FactValue::as_str),
        Some("HIGH")
    );
}

#[test]
fn test_postcondition_invariant_failure_halts_pipeline() {
    let grl = r"
    rule CheckSpeed salience 800 {
        when
            speed < 50.0
        then
            is_safe = true;
    }
    ";
    let kb = build_kb(grl);

    let pipeline = RuleflowPipeline::new().with_stage(
        PipelineStage::new("SpeedSafety", kb).with_postcondition(|ctx| {
            if ctx.get("is_safe").and_then(FactValue::as_bool) == Some(true) {
                Ok(true)
            } else {
                Err("Speed exceeds safe threshold".to_string())
            }
        }),
    );

    let mut context = DataContext::new();
    context.insert("speed", 85.0); // Does not fire rule!

    let engine = RuleEngine::new();
    let result = pipeline.execute_sync(&mut context, &engine);

    match result {
        Err(RuleflowError::InvariantFailed {
            stage_index,
            stage_name,
            reason,
        }) => {
            assert_eq!(stage_index, 0);
            assert_eq!(stage_name, "SpeedSafety");
            assert!(reason.contains("Speed exceeds safe threshold"));
        }
        other => panic!("expected InvariantFailed, got {other:?}"),
    }
}

#[test]
fn test_precondition_skipping_and_failure_propagation() {
    let grl = r"
    rule SetMetric salience 500 {
        when
            true
        then
            executed = true;
    }
    ";
    let kb = build_kb(grl);

    // Test cooperative skipping
    let skipped_pipeline = RuleflowPipeline::new().with_stage(
        PipelineStage::new("OptionalStage", kb.clone()).with_precondition(|ctx| {
            Ok(ctx.get("system_enabled").and_then(FactValue::as_bool) == Some(true))
        }),
    );

    let mut context = DataContext::new();
    context.insert("system_enabled", false);

    let engine = RuleEngine::new();
    assert!(skipped_pipeline.execute_sync(&mut context, &engine).is_ok());
    assert_eq!(context.get("executed"), None);

    // Test error propagation
    let failing_pre_pipeline = RuleflowPipeline::new().with_stage(
        PipelineStage::new("StrictStage", kb)
            .with_precondition(|_ctx| Err("Missing required database connection".to_string())),
    );

    let err = failing_pre_pipeline
        .execute_sync(&mut context, &engine)
        .expect_err("should fail on precondition error");

    match err {
        RuleflowError::PreconditionFailed {
            stage_index,
            stage_name,
            reason,
        } => {
            assert_eq!(stage_index, 0);
            assert_eq!(stage_name, "StrictStage");
            assert!(reason.contains("Missing required database connection"));
        }
        other => panic!("expected PreconditionFailed, got {other:?}"),
    }
}

#[test]
fn test_early_short_circuit_on_complete() {
    let grl1 = r"
    rule EmergencyStop salience 900 {
        when
            alarm_critical == true
        then
            system_halted = true;
            Complete();
    }
    ";
    let kb1 = build_kb(grl1);

    let grl2 = r"
    rule RoutineProcessing salience 500 {
        when
            true
        then
            system_processed = true;
    }
    ";
    let kb2 = build_kb(grl2);

    let pipeline = RuleflowPipeline::new()
        .with_stage(PipelineStage::new("EmergencyStage", kb1))
        .with_stage(PipelineStage::new("RoutineStage", kb2));

    let mut context = DataContext::new();
    context.insert("alarm_critical", true);

    let engine = RuleEngine::new();
    assert!(pipeline.execute_sync(&mut context, &engine).is_ok());

    assert_eq!(
        context.get("system_halted").and_then(FactValue::as_bool),
        Some(true)
    );
    assert_eq!(
        context.get("system_processed"),
        None,
        "Routine stage must be short-circuited when Complete() is invoked"
    );
}

#[tokio::test]
async fn test_async_pipeline_execution_and_nested_objects() {
    let grl1 = r"
    rule AddCountSync salience 500 {
        when
            counter.val >= 0 && counter.val < 11
        then
            counter.val = counter.val + 1;
    }
    ";
    let kb1 = build_kb(grl1);
    let pipeline1 = RuleflowPipeline::new().with_stage(PipelineStage::new("IncrementStage1", kb1));

    let mut context = DataContext::new();
    let mut counter = HashMap::new();
    counter.insert("val".to_string(), FactValue::Integer(10));
    context.insert("counter", FactValue::Object(counter));

    let engine = RuleEngine::new();
    // Test engine helper method
    let sync_res = engine.execute_pipeline(&pipeline1, &mut context);
    assert!(sync_res.is_ok());
    let val1 = context.get("counter").and_then(|c| match c {
        FactValue::Object(m) => m.get("val").and_then(FactValue::as_i64),
        _ => None,
    });
    assert_eq!(val1, Some(11));

    let grl2 = r"
    rule AddCountAsync salience 500 {
        when
            counter.val == 11
        then
            counter.val = counter.val + 1;
    }
    ";
    let kb2 = build_kb(grl2);
    let pipeline2 = RuleflowPipeline::new().with_stage(PipelineStage::new("IncrementStage2", kb2));

    // Test async method
    let async_res = pipeline2.execute(&mut context, &engine).await;
    assert!(async_res.is_ok());
    let val2 = context.get("counter").and_then(|c| match c {
        FactValue::Object(m) => m.get("val").and_then(FactValue::as_i64),
        _ => None,
    });
    assert_eq!(val2, Some(12));
}
