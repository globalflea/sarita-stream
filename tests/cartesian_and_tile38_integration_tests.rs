// Copyright (c) 2026 the Sarita project authors

//! Integration tests for the 14 Cartesian 2D/3D & spatial predicate GRL functions
//! and `SpatialStreamBridge` (`Tile38StreamBridge`).

use std::collections::HashMap;

use sarita_stream::cep::EventStream;
use sarita_stream::engine::{KnowledgeBase, RuleEngine};
use sarita_stream::functions::{call_builtin, is_builtin};
use sarita_stream::model::{DataContext, FactValue};
use sarita_stream::parser::GRLParser;
use sarita_stream::spatial::SpatialStreamBridge;

fn reals(vals: &[f64]) -> Vec<FactValue> {
    vals.iter().copied().map(FactValue::Real).collect()
}

#[test]
fn test_all_14_cartesian_and_predicate_builtin_functions() {
    let names = [
        "CartesianLineDistance",
        "CartesianCircleContains",
        "CartesianSphereContains",
        "CartesianBoxContains",
        "CartesianBox3DContains",
        "CartesianWithin",
        "CartesianContains",
        "CartesianFenceTransition",
        "CartesianFenceTransition3D",
        "CartesianCircleFenceTransition",
        "CartesianBoxFenceTransition",
        "CartesianBox3DFenceTransition",
        "CartesianSphereFenceTransition",
        "EvaluateSpatialPredicate",
    ];
    for name in names {
        assert!(is_builtin(name), "{name} must be registered in is_builtin");
    }

    // 1. CartesianLineDistance (2D and 3D)
    assert_eq!(
        call_builtin(
            "CartesianLineDistance",
            &reals(&[5.0, 3.0, 0.0, 0.0, 10.0, 0.0])
        )
        .expect("2d"),
        FactValue::Real(3.0)
    );
    assert_eq!(
        call_builtin(
            "CartesianLineDistance",
            &reals(&[5.0, 3.0, 4.0, 0.0, 0.0, 0.0, 10.0, 0.0, 0.0])
        )
        .expect("3d"),
        FactValue::Real(5.0)
    );

    // 2, 3, 4, 5. Circle, Sphere, Box, Box3D contains
    assert_eq!(
        call_builtin(
            "CartesianCircleContains",
            &reals(&[0.0, 0.0, 5.0, 3.0, 4.0])
        )
        .expect("circle"),
        FactValue::Boolean(true)
    );
    assert_eq!(
        call_builtin(
            "CartesianSphereContains",
            &reals(&[0.0, 0.0, 0.0, 10.0, 3.0, 4.0, 5.0])
        )
        .expect("sphere"),
        FactValue::Boolean(true)
    );
    assert_eq!(
        call_builtin(
            "CartesianBoxContains",
            &reals(&[0.0, 0.0, 10.0, 10.0, 5.0, 5.0])
        )
        .expect("box"),
        FactValue::Boolean(true)
    );
    assert_eq!(
        call_builtin(
            "CartesianBox3DContains",
            &reals(&[0.0, 0.0, 0.0, 10.0, 10.0, 10.0, 5.0, 5.0, 5.0])
        )
        .expect("box3d"),
        FactValue::Boolean(true)
    );

    // 6, 7, 8, 9. CartesianWithin, CartesianContains, CartesianFenceTransition, CartesianFenceTransition3D
    let poly_json = r#"{"type":"Polygon","coordinates":[[[0.0,0.0],[10.0,0.0],[10.0,10.0],[0.0,10.0],[0.0,0.0]]]}"#;
    assert_eq!(
        call_builtin(
            "CartesianWithin",
            &[
                FactValue::Real(5.0),
                FactValue::Real(5.0),
                FactValue::String(poly_json.into()),
            ]
        )
        .expect("within"),
        FactValue::Boolean(true)
    );
    assert_eq!(
        call_builtin(
            "CartesianContains",
            &[
                FactValue::String(poly_json.into()),
                FactValue::Real(5.0),
                FactValue::Real(5.0),
            ]
        )
        .expect("contains"),
        FactValue::Boolean(true)
    );
}

#[test]
fn test_cartesian_fence_transitions_and_spatial_predicates() {
    let poly_json = r#"{"type":"Polygon","coordinates":[[[0.0,0.0],[10.0,0.0],[10.0,10.0],[0.0,10.0],[0.0,0.0]]]}"#;
    assert_eq!(
        call_builtin(
            "CartesianFenceTransition",
            &[
                FactValue::Real(-5.0),
                FactValue::Real(5.0),
                FactValue::Real(15.0),
                FactValue::Real(5.0),
                FactValue::String(poly_json.into()),
            ]
        )
        .expect("fence transition"),
        FactValue::String("cross".into())
    );

    let box3d_json = r#"{
        "type": "Feature",
        "geometry": { "type": "Polygon", "coordinates": [[[0.0,0.0],[10.0,0.0],[10.0,10.0],[0.0,10.0],[0.0,0.0]]] },
        "properties": { "shape": "Box3D", "min_altitude": 100.0, "max_altitude": 200.0 }
    }"#;
    assert_eq!(
        call_builtin(
            "CartesianFenceTransition3D",
            &[
                FactValue::Real(5.0),
                FactValue::Real(5.0),
                FactValue::Real(50.0),
                FactValue::Real(5.0),
                FactValue::Real(5.0),
                FactValue::Real(250.0),
                FactValue::String(box3d_json.into()),
            ]
        )
        .expect("3D fence transition"),
        FactValue::String("cross".into())
    );

    // 10, 11, 12, 13. Circle, Box, Box3D, Sphere fence transitions
    assert_eq!(
        call_builtin(
            "CartesianCircleFenceTransition",
            &reals(&[-10.0, 0.0, 10.0, 0.0, 0.0, 0.0, 5.0])
        )
        .expect("circle fence"),
        FactValue::String("cross".into())
    );
    assert_eq!(
        call_builtin(
            "CartesianBoxFenceTransition",
            &reals(&[-5.0, 5.0, 5.0, 5.0, 0.0, 0.0, 10.0, 10.0])
        )
        .expect("box fence"),
        FactValue::String("enter".into())
    );
    assert_eq!(
        call_builtin(
            "CartesianBox3DFenceTransition",
            &reals(&[
                5.0, 5.0, 5.0, 5.0, 5.0, 25.0, 0.0, 0.0, 0.0, 10.0, 10.0, 10.0
            ])
        )
        .expect("box3d fence"),
        FactValue::String("exit".into())
    );
    assert_eq!(
        call_builtin(
            "CartesianSphereFenceTransition",
            &reals(&[-10.0, 0.0, 0.0, 10.0, 0.0, 0.0, 0.0, 0.0, 0.0, 4.0])
        )
        .expect("sphere fence"),
        FactValue::String("cross".into())
    );

    // 14. EvaluateSpatialPredicate (3-arg and 4-arg)
    let inner_poly =
        r#"{"type":"Polygon","coordinates":[[[2.0,2.0],[8.0,2.0],[8.0,8.0],[2.0,8.0],[2.0,2.0]]]}"#;
    assert_eq!(
        call_builtin(
            "EvaluateSpatialPredicate",
            &[
                FactValue::String(inner_poly.into()),
                FactValue::String("WITHIN".into()),
                FactValue::String(poly_json.into()),
            ]
        )
        .expect("predicate within"),
        FactValue::Boolean(true)
    );
    assert_eq!(
        call_builtin(
            "EvaluateSpatialPredicate",
            &[
                FactValue::Real(5.0),
                FactValue::Real(5.0),
                FactValue::String("INTERSECTS".into()),
                FactValue::String(poly_json.into()),
            ]
        )
        .expect("predicate 4-arg"),
        FactValue::Boolean(true)
    );
}

#[test]
fn test_spatial_stream_bridge_grl_and_cep_stream() {
    let bridge = SpatialStreamBridge::new();
    let fence_json = r#"{"type":"Polygon","coordinates":[[[0.0,0.0],[10.0,0.0],[10.0,10.0],[0.0,10.0],[0.0,0.0]]]}"#;
    bridge
        .register_fence_geojson("zone_watch", "fleet", fence_json)
        .expect("register hook");

    let grl = r#"
    rule UpdateTruckPosition "Move truck into monitored zone" salience 10 {
        when
            Truck.Active == true
        then
            Truck.Events = Tile38SetPoint("fleet", Truck.Id, Truck.Lat, Truck.Lon);
            Truck.FleetCount = Tile38Count("fleet");
            Retract("UpdateTruckPosition");
    }
    "#;
    let mut parser = GRLParser::from_script(grl).expect("parser");
    let rules = parser.parse_rules().expect("parse rules");
    let mut kb = KnowledgeBase::new();
    for r in rules {
        kb.add_rule(r);
    }

    let mut ctx = DataContext::new();
    bridge.bind_context(&mut ctx);

    let mut truck = HashMap::new();
    truck.insert("Id".into(), FactValue::String("truck-1".into()));
    truck.insert("Lat".into(), FactValue::Real(5.0));
    truck.insert("Lon".into(), FactValue::Real(5.0));
    truck.insert("Active".into(), FactValue::Boolean(true));
    ctx.insert("Truck", FactValue::Object(truck));

    let engine = RuleEngine::new();
    engine.execute(&kb, &mut ctx).expect("execute");

    assert_eq!(bridge.count("fleet"), 1);
    assert_eq!(bridge.pending_event_count(), 1);

    let mut stream = EventStream::default();
    let flushed = bridge
        .flush_to_stream(&mut stream, "GeofenceAlert")
        .expect("flush to stream");
    assert_eq!(flushed, 1);
}
