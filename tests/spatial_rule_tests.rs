// Copyright (c) 2026 the Sarita project authors

//! Integration tests for Milestone M17: Spatial Rule Engine & Geofencing.
//!
//! Validates geodesics, `GeoJSON` containment, hole crossing,
//! antimeridian rects, cross-track asin clamp,
//! empty polygon safety, Geohash/QuadKey, and GRL spatial rules.

use sarita_stream::engine::{KnowledgeBase, RuleEngine};
use sarita_stream::model::{DataContext, FactValue};
use sarita_stream::parser::GRLParser;
use sarita_stream::spatial::{
    BingQuadKey, GeofenceTransition, Geohash, Point, Polygon, Rect, SpatialCache, SpatialGeometry,
    cross_track_distance, destination_point, detect_transition, haversine_distance,
    haversine_distance_3d, initial_bearing,
};

#[test]
fn test_geodesic_distance_bearing_and_destination() {
    // London: 51.5074 N, 0.1278 W (-0.1278)
    let london = Point::new(-0.1278, 51.5074);
    // Paris: 48.8566 N, 2.3522 E (2.3522)
    let paris = Point::new(2.3522, 48.8566);

    let dist = haversine_distance(&london, &paris);
    assert!((dist - 343_556.0).abs() < 2_000.0, "London-Paris ~343km");

    let dist_3d = haversine_distance_3d(
        &Point::with_altitude(-0.1278, 51.5074, 100.0),
        &Point::with_altitude(2.3522, 48.8566, 1100.0),
    );
    assert!(dist_3d > dist);

    let bearing = initial_bearing(&london, &paris);
    assert!(
        (bearing - 148.0).abs() < 5.0,
        "London to Paris ~148-150 deg"
    );

    let target_pt = destination_point(&london, dist, bearing);
    assert!((target_pt.latitude() - paris.latitude()).abs() < 0.05);
    assert!((target_pt.longitude() - paris.longitude()).abs() < 0.05);
}

#[test]
fn test_ref_bug_032_cross_track_distance_asin_clamping() {
    // Points along equator: start at (0, 0), end at (10, 0)
    let start = Point::new(0.0, 0.0);
    let end = Point::new(10.0, 0.0);
    // Test point slightly off path
    let p = Point::new(5.0, 1.0);
    let d = cross_track_distance(&p, &start, &end);
    assert!(!d.is_nan(), "REF-BUG-032: distance must not be NaN");
    assert!(d > 100_000.0 && d < 120_000.0);

    // Extreme collinear test where floating-point drift could cause asin(|x| > 1.0)
    let d_collinear = cross_track_distance(&end, &start, &end);
    assert!(
        !d_collinear.is_nan(),
        "Collinear cross track must not be NaN"
    );
    assert!(d_collinear.abs() < 1e-3);
}

#[test]
fn test_ref_bug_035_antimeridian_bounding_box() {
    // Bounding box crossing antimeridian: min_lon 170.0 > max_lon -170.0 (equivalent to 190.0)
    let rect = Rect::new(170.0, -10.0, -170.0, 10.0);
    assert!(rect.crosses_antimeridian());

    // Points inside
    assert!(rect.contains_point(&Point::new(175.0, 0.0)));
    assert!(rect.contains_point(&Point::new(-175.0, 0.0)));
    assert!(rect.contains_point(&Point::new(180.0, 0.0)));
    assert!(rect.contains_point(&Point::new(-180.0, 0.0)));

    // Points outside
    assert!(!rect.contains_point(&Point::new(0.0, 0.0)));
    assert!(!rect.contains_point(&Point::new(160.0, 0.0)));
    assert!(!rect.contains_point(&Point::new(-160.0, 0.0)));
}

#[test]
fn test_ref_bug_033_degenerate_polygon_safety() {
    // Degenerate polygon with fewer than 3 vertices returns None
    let degenerate = Polygon::new(vec![Point::new(0.0, 0.0), Point::new(1.0, 1.0)], Vec::new());
    assert!(
        degenerate.is_none(),
        "REF-BUG-033: < 3 vertices rejected safely"
    );
}

#[test]
fn test_ref_bug_034_geofence_hole_crossing() {
    // Outer square: [-10, 10] x [-10, 10], Hole: [-2, 2] x [-2, 2]
    let exterior = vec![
        Point::new(-10.0, -10.0),
        Point::new(10.0, -10.0),
        Point::new(10.0, 10.0),
        Point::new(-10.0, 10.0),
    ];
    let hole = vec![
        Point::new(-2.0, -2.0),
        Point::new(2.0, -2.0),
        Point::new(2.0, 2.0),
        Point::new(-2.0, 2.0),
    ];
    let poly = Polygon::new(exterior, vec![hole]).expect("valid polygon");

    // Inside exterior, but inside hole -> strictly outside polygon
    assert!(!poly.contains_point(&Point::new(0.0, 0.0)));
    // Inside exterior and outside hole -> inside polygon
    assert!(poly.contains_point(&Point::new(5.0, 5.0)));

    // Moving from inside valid area into hole traverses hole boundary
    let p_valid = Point::new(5.0, 0.0);
    let p_hole = Point::new(0.0, 0.0);
    assert_eq!(
        detect_transition(&p_valid, &p_hole, &poly),
        GeofenceTransition::Exit,
        "Exiting into hole must register Exit"
    );
    assert_eq!(
        detect_transition(&p_hole, &p_valid, &poly),
        GeofenceTransition::Enter,
        "Entering from hole must register Enter"
    );
}

#[test]
fn test_spatial_cache_and_geojson_parser() {
    let geojson = r#"{
        "type": "Polygon",
        "coordinates": [
            [[100.0, 0.0], [101.0, 0.0], [101.0, 1.0], [100.0, 1.0], [100.0, 0.0]]
        ]
    }"#;
    let cache = SpatialCache::shared();
    cache
        .load_geojson("zone_alpha", geojson)
        .expect("load success");

    let geom = cache.get("zone_alpha").expect("must exist");
    assert!(geom.contains_point(&Point::new(100.5, 0.5)));
    assert!(!geom.contains_point(&Point::new(99.0, 0.5)));

    let ls_json = r#"{
        "type": "LineString",
        "coordinates": [[0.0, 0.0], [0.0, 1.0], [0.0, 2.0]]
    }"#;
    let ls = SpatialCache::parse_geojson(ls_json).expect("parse linestring");
    assert!(ls.bbox().max_y >= 2.0);
}

#[test]
fn test_geohash_and_bing_quadkey_encodings() {
    // San Francisco coordinate
    let lat = 37.7749;
    let lon = -122.4194;

    let hash = Geohash::encode(lat, lon, 8);
    assert_eq!(hash.len(), 8);
    let neighbors = Geohash::neighbors(&hash).expect("neighbors");
    assert_eq!(neighbors.len(), 8);

    let quadkey = BingQuadKey::encode(lat, lon, 14);
    assert_eq!(quadkey.len(), 14);
    let (tx, ty, lod) = BingQuadKey::decode(&quadkey).expect("decode quadkey");
    assert_eq!(lod, 14);
    assert!(tx > 0 && ty > 0);
}

#[test]
fn test_spatial_rule_forward_chaining_execution() {
    // Define a geofence in SpatialCache
    let cache = SpatialCache::shared();
    let geofence_geojson = r#"{
        "type": "Polygon",
        "coordinates": [
            [[10.0, 10.0], [20.0, 10.0], [20.0, 20.0], [10.0, 20.0], [10.0, 10.0]]
        ]
    }"#;
    cache
        .load_geojson("delivery_zone", geofence_geojson)
        .expect("load geofence");

    let grl = r#"
    rule CheckDeliveryZone "Check if courier is within authorized delivery zone" salience 10 {
        when
            GeoWithin(Courier.Lat, Courier.Lon, "delivery_zone") == true
        then
            Courier.Status = "Authorized";
            Retract("CheckDeliveryZone");
    }

    rule CheckProximity "Alert if courier is within 500m of customer" salience 5 {
        when
            GeoDistance(Courier.Lat, Courier.Lon, Customer.Lat, Customer.Lon) < 500.0
        then
            Courier.Alert = "ArrivingSoon";
            Retract("CheckProximity");
    }
    "#;

    let mut parser = GRLParser::from_script(grl).expect("create parser");
    let rules = parser.parse_rules().expect("parse spatial rules");

    let mut kb = KnowledgeBase::new();
    for rule in rules {
        kb.add_rule(rule);
    }

    let mut context = DataContext::new();
    let mut courier = std::collections::HashMap::new();
    courier.insert("Lat".into(), FactValue::Real(15.0));
    courier.insert("Lon".into(), FactValue::Real(15.0));
    courier.insert("Status".into(), FactValue::String("Pending".into()));
    courier.insert("Alert".into(), FactValue::String("None".into()));

    let mut customer = std::collections::HashMap::new();
    // Customer at coordinate ~100m away
    courier.insert("Lat".into(), FactValue::Real(15.0001));
    courier.insert("Lon".into(), FactValue::Real(15.0001));
    customer.insert("Lat".into(), FactValue::Real(15.0005));
    customer.insert("Lon".into(), FactValue::Real(15.0005));

    context.insert("Courier", FactValue::Object(courier));
    context.insert("Customer", FactValue::Object(customer));

    let engine = RuleEngine::new();
    let report = engine.execute(&kb, &mut context).expect("execution");
    assert!(
        !report.fired_rules.is_empty(),
        "At least one spatial rule must fire"
    );

    let courier_fact = context.get("Courier").expect("courier exists");
    if let FactValue::Object(map) = courier_fact {
        assert_eq!(
            map.get("Status"),
            Some(&FactValue::String("Authorized".into()))
        );
    } else {
        panic!("Courier is not an Object");
    }
}
