// Copyright (c) 2026 the Sarita project authors

//! Integration tests for `sarita-spatial` (`SpatialCache` FIFO eviction,
//! `GeoIntersects`, `GeoLength`, `GeohashNeighbors` polar reflection)
//! and `sarita-math` GRL built-in functions.

use std::sync::Arc;

use sarita_stream::functions::{call_builtin, is_builtin};
use sarita_stream::model::FactValue;
use sarita_stream::spatial::{BingQuadKey, Geohash, Point, SpatialCache};

#[test]
fn test_ref_bug_068_spatial_cache_fifo_eviction_and_multi_geojson() {
    let cache = SpatialCache::with_capacity(3);
    assert_eq!(cache.max_capacity(), 3);

    cache.insert("g1", Arc::new(Point::new(1.0, 1.0)));
    cache.insert("g2", Arc::new(Point::new(2.0, 2.0)));
    cache.insert("g3", Arc::new(Point::new(3.0, 3.0)));
    assert_eq!(cache.len(), 3);

    // Updating existing key "g1" does not evict anything
    cache.insert("g1", Arc::new(Point::new(10.0, 10.0)));
    assert_eq!(cache.len(), 3);

    // Inserting 4th distinct key evicts oldest ("g1")
    cache.insert("g4", Arc::new(Point::new(4.0, 4.0)));
    assert_eq!(cache.len(), 3);
    assert!(
        cache.get("g1").is_none(),
        "REF-BUG-068: oldest entry evicted"
    );
    assert!(cache.get("g2").is_some());
    assert!(cache.get("g3").is_some());
    assert!(cache.get("g4").is_some());

    // MultiPoint, MultiLineString, GeometryCollection, Box3D parsing
    let mp =
        SpatialCache::parse_geojson(r#"{"type":"MultiPoint","coordinates":[[0.0,0.0],[5.0,5.0]]}"#)
            .expect("parse MultiPoint");
    assert!(mp.contains_point(&Point::new(5.0, 5.0)));

    let mls = SpatialCache::parse_geojson(
        r#"{"type":"MultiLineString","coordinates":[[[0.0,0.0],[0.0,1.0]],[[0.0,1.0],[0.0,2.0]]]}"#,
    )
    .expect("parse MultiLineString");
    assert!(mls.length_meters() > 200_000.0);

    let box3d = SpatialCache::parse_geojson(
        r#"{
            "type": "Feature",
            "geometry": {
                "type": "Polygon",
                "coordinates": [[[0.0,0.0],[10.0,0.0],[10.0,10.0],[0.0,10.0],[0.0,0.0]]]
            },
            "properties": { "shape": "Box3D", "min_altitude": 100.0, "max_altitude": 500.0 }
        }"#,
    )
    .expect("parse Box3D");
    assert!(box3d.contains_point(&Point::with_altitude(5.0, 5.0, 250.0)));
    assert!(!box3d.contains_point(&Point::with_altitude(5.0, 5.0, 50.0)));
}

#[test]
fn test_ref_bug_012_geo_intersects_and_geo_length() {
    let poly_a = r#"{"type":"Polygon","coordinates":[[[0.0,0.0],[10.0,0.0],[10.0,10.0],[0.0,10.0],[0.0,0.0]]]}"#;
    let poly_b = r#"{"type":"Polygon","coordinates":[[[8.0,8.0],[20.0,8.0],[20.0,20.0],[8.0,20.0],[8.0,8.0]]]}"#;
    let poly_disjoint = r#"{"type":"Polygon","coordinates":[[[30.0,30.0],[40.0,30.0],[40.0,40.0],[30.0,40.0],[30.0,30.0]]]}"#;

    let res_overlap = call_builtin(
        "GeoIntersects",
        &[
            FactValue::String(poly_a.into()),
            FactValue::String(poly_b.into()),
        ],
    )
    .expect("GeoIntersects overlap");
    assert_eq!(
        res_overlap,
        FactValue::Boolean(true),
        "REF-BUG-012: corner overlap without centroid containment must return true"
    );

    let res_disjoint = call_builtin(
        "GeoIntersects",
        &[
            FactValue::String(poly_a.into()),
            FactValue::String(poly_disjoint.into()),
        ],
    )
    .expect("GeoIntersects disjoint");
    assert_eq!(res_disjoint, FactValue::Boolean(false));

    let line_1deg = r#"{"type":"LineString","coordinates":[[0.0,0.0],[1.0,0.0]]}"#;
    let len_val = call_builtin("GeoLength", &[FactValue::String(line_1deg.into())])
        .expect("GeoLength linestring")
        .as_f64()
        .expect("numeric length");
    assert!(
        (len_val - 111_195.0).abs() < 300.0,
        "1 degree along equator should be ~111,195m, got {len_val}"
    );

    let pt_json = r#"{"type":"Point","coordinates":[0.0,0.0]}"#;
    let pt_len = call_builtin("GeoLength", &[FactValue::String(pt_json.into())])
        .expect("GeoLength point")
        .as_f64()
        .expect("numeric length");
    assert!(pt_len.abs() < 1e-9);
}

#[test]
fn test_ref_bug_010_and_ref_bug_011_geohash_polar_and_quadkey_clamp() {
    let north_pole_hash = Geohash::encode(89.99, 10.0, 4);
    let neighbors = Geohash::neighbors(&north_pole_hash).expect("neighbors");
    assert_eq!(neighbors.len(), 8);
    let north_bounds = Geohash::bounds(&neighbors[0]);
    assert!(
        north_bounds.center().x < 0.0,
        "REF-BUG-011: polar reflection across 90N shifts longitude by 180 deg"
    );

    // QuadKey precision clamped to 1..=38
    let qk = BingQuadKey::encode(37.7749, -122.4194, 50);
    assert_eq!(qk.len(), 38);
}

#[test]
fn test_sarita_math_builtin_functions() {
    let math_names = [
        "NormalPDF",
        "NormalCDF",
        "NormalQuantile",
        "PoissonPMF",
        "ExponentialPDF",
        "LinearRegressionR2",
        "LinearRegressionSlope",
        "WaveletEnergy",
        "MatrixRank",
        "MatrixConditionNumber",
    ];
    for name in math_names {
        assert!(is_builtin(name), "{name} must be registered in is_builtin");
    }

    let pdf0 = call_builtin(
        "NormalPDF",
        &[
            FactValue::Real(0.0),
            FactValue::Real(0.0),
            FactValue::Real(1.0),
        ],
    )
    .expect("NormalPDF")
    .as_f64()
    .expect("f64");
    assert!((pdf0 - 0.398_942_280_4).abs() < 1e-6);

    let cdf0 = call_builtin(
        "NormalCDF",
        &[
            FactValue::Real(0.0),
            FactValue::Real(0.0),
            FactValue::Real(1.0),
        ],
    )
    .expect("NormalCDF")
    .as_f64()
    .expect("f64");
    assert!((cdf0 - 0.5).abs() < 1e-7);

    let q50 = call_builtin(
        "NormalQuantile",
        &[
            FactValue::Real(0.5),
            FactValue::Real(10.0),
            FactValue::Real(2.0),
        ],
    )
    .expect("NormalQuantile")
    .as_f64()
    .expect("f64");
    assert!((q50 - 10.0).abs() < 1e-6);

    let pois = call_builtin("PoissonPMF", &[FactValue::Integer(0), FactValue::Real(2.0)])
        .expect("PoissonPMF")
        .as_f64()
        .expect("f64");
    assert!((pois - (-2.0_f64).exp()).abs() < 1e-9);

    let exp_pdf = call_builtin(
        "ExponentialPDF",
        &[FactValue::Real(0.0), FactValue::Real(3.0)],
    )
    .expect("ExponentialPDF")
    .as_f64()
    .expect("f64");
    assert!((exp_pdf - 3.0).abs() < 1e-9);

    let x_arr = FactValue::Array(vec![
        FactValue::Real(1.0),
        FactValue::Real(2.0),
        FactValue::Real(3.0),
        FactValue::Real(4.0),
    ]);
    let y_arr = FactValue::Array(vec![
        FactValue::Real(3.0),
        FactValue::Real(5.0),
        FactValue::Real(7.0),
        FactValue::Real(9.0),
    ]);
    let slope = call_builtin("LinearRegressionSlope", &[x_arr.clone(), y_arr.clone()])
        .expect("slope")
        .as_f64()
        .expect("f64");
    let r2 = call_builtin("LinearRegressionR2", &[x_arr, y_arr])
        .expect("r2")
        .as_f64()
        .expect("f64");
    assert!((slope - 2.0).abs() < 1e-8);
    assert!((r2 - 1.0).abs() < 1e-8);

    let sig = FactValue::Array(vec![
        FactValue::Real(1.0),
        FactValue::Real(-1.0),
        FactValue::Real(1.0),
        FactValue::Real(-1.0),
    ]);
    let energy = call_builtin("WaveletEnergy", &[sig, FactValue::Integer(1)])
        .expect("WaveletEnergy")
        .as_f64()
        .expect("f64");
    assert!((energy - 4.0).abs() < 1e-8);

    let mat = FactValue::Array(vec![
        FactValue::Array(vec![FactValue::Real(2.0), FactValue::Real(0.0)]),
        FactValue::Array(vec![FactValue::Real(0.0), FactValue::Real(4.0)]),
    ]);
    let r = call_builtin("MatrixRank", &[mat.clone(), FactValue::Real(1e-9)]).expect("MatrixRank");
    assert_eq!(r, FactValue::Integer(2));
    let c = call_builtin("MatrixConditionNumber", &[mat])
        .expect("MatrixConditionNumber")
        .as_f64()
        .expect("f64");
    assert!((c - 2.0).abs() < 1e-6);
}
