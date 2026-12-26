// Copyright (c) 2026 the Sarita project authors

//! Integration tests for keyed event streams, multi-core worker sharding,
//! dynamic window templates, and idle key TTL eviction.

use std::collections::HashMap;
use std::time::{Duration, SystemTime};

use sarita_stream::cep::RuleEvent;
use sarita_stream::cep::keyed::{
    KeyedStream, LateDataPolicy, PartitionRouter, WindowTemplate, deterministic_shard_hash,
    key_by_payload,
};
use sarita_stream::cep::pattern::{Pattern, PatternQuantifier};
use sarita_stream::cep::watermark::Watermark;
use sarita_stream::model::FactValue;

#[test]
fn test_deterministic_shard_hash_invariance_ref_bug_027() {
    let key1 = "account-1001";
    let key2 = "device-sensor-alpha";

    // FNV-1a known hash values must be invariant
    let h1 = deterministic_shard_hash(key1);
    let h2 = deterministic_shard_hash(key2);

    assert_eq!(h1, deterministic_shard_hash(key1));
    assert_eq!(h2, deterministic_shard_hash(key2));
    assert_ne!(h1, h2);

    let router = PartitionRouter::new(4, key_by_payload("symbol"));
    assert_eq!(router.shard_count(), 4);
    assert!(router.shard_index(key1) < 4);
    assert!(router.shard_index(key2) < 4);
}

#[tokio::test]
async fn test_keyed_stream_isolated_window_aggregates() {
    let router = PartitionRouter::new(4, key_by_payload("symbol"));
    let mut stream = KeyedStream::new("trade_stream", router, None);

    // Register a count-sliding window template (capacity: 3)
    let template = WindowTemplate::count_sliding("price_win", "trade_stream", 3);
    stream.register_window_template(template);

    let base = SystemTime::UNIX_EPOCH + Duration::from_secs(100);

    // Ingest events for AAPL
    for (i, price) in [150.0, 155.0, 160.0].into_iter().enumerate() {
        let mut payload = HashMap::new();
        payload.insert("symbol".to_string(), FactValue::String("AAPL".to_string()));
        payload.insert("price".to_string(), FactValue::Real(price));
        let event = RuleEvent::new(format!("aapl-{i}"), "trade_stream", "Trade", base, payload);
        stream.ingest(&event);
    }

    // Ingest events for GOOG
    for (i, price) in [2800.0, 2850.0].into_iter().enumerate() {
        let mut payload = HashMap::new();
        payload.insert("symbol".to_string(), FactValue::String("GOOG".to_string()));
        payload.insert("price".to_string(), FactValue::Real(price));
        let event = RuleEvent::new(format!("goog-{i}"), "trade_stream", "Trade", base, payload);
        stream.ingest(&event);
    }

    // Verify isolated aggregates per key
    assert_eq!(stream.cached_count("price_win", "AAPL"), 3);
    assert_eq!(stream.cached_count("price_win", "GOOG"), 2);

    let aapl_avg = stream.cached_avg("price_win", "AAPL", "price");
    assert!((aapl_avg - 155.0).abs() < 1e-6);

    let goog_avg = stream.cached_avg("price_win", "GOOG", "price");
    assert!((goog_avg - 2825.0).abs() < 1e-6);
}

#[tokio::test]
async fn test_keyed_stream_pattern_matching_per_key() {
    let router = PartitionRouter::new(4, key_by_payload("symbol"));
    let mut stream = KeyedStream::new("crypto_stream", router, None);

    // Pattern: price < 100 then price > 150
    let pattern = Pattern::new("surge")
        .with_name("Price Surge")
        .where_stage(
            "p1",
            PatternQuantifier::Once,
            |e, _| matches!(e.payload.get("price"), Some(FactValue::Real(p)) if *p < 100.0),
        )
        .followed_by(
            "p2",
            PatternQuantifier::Once,
            |e, _| matches!(e.payload.get("price"), Some(FactValue::Real(p)) if *p > 150.0),
        );

    stream.register_pattern(pattern);
    let mut match_rx = stream.subscribe_matches();

    let base = SystemTime::UNIX_EPOCH + Duration::from_secs(10);

    // BTC stage 1
    let mut btc1 = HashMap::new();
    btc1.insert("symbol".to_string(), FactValue::String("BTC".to_string()));
    btc1.insert("price".to_string(), FactValue::Real(90.0));
    stream.ingest(&RuleEvent::new(
        "btc-1",
        "crypto_stream",
        "Tick",
        base,
        btc1,
    ));

    // ETH stage 1
    let mut eth1 = HashMap::new();
    eth1.insert("symbol".to_string(), FactValue::String("ETH".to_string()));
    eth1.insert("price".to_string(), FactValue::Real(95.0));
    stream.ingest(&RuleEvent::new(
        "eth-1",
        "crypto_stream",
        "Tick",
        base,
        eth1,
    ));

    // BTC stage 2 (satisfies pattern for BTC only)
    let mut btc2 = HashMap::new();
    btc2.insert("symbol".to_string(), FactValue::String("BTC".to_string()));
    btc2.insert("price".to_string(), FactValue::Real(160.0));
    let result = stream.ingest(&RuleEvent::new(
        "btc-2",
        "crypto_stream",
        "Tick",
        base + Duration::from_secs(1),
        btc2,
    ));

    assert_eq!(result.matches.len(), 1);
    assert_eq!(result.matches[0].partition_key(), "BTC");

    // Receive broadcast match
    let broadcast_match = match_rx.recv().await.expect("receive match");
    assert_eq!(broadcast_match.partition_key(), "BTC");
}

#[tokio::test]
async fn test_keyed_stream_idle_key_ttl_eviction_ref_bug_024_and_028() {
    let router = PartitionRouter::new(2, key_by_payload("device_id"));
    // Configure 100ms idle key TTL
    let mut stream = KeyedStream::new("iot_stream", router, Some(100));

    // Register a time-sliding window of 50ms
    let template = WindowTemplate::time_sliding("sensor_win", "iot_stream", 50, 0);
    stream.register_window_template(template);

    let t0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000);

    let mut p1 = HashMap::new();
    p1.insert(
        "device_id".to_string(),
        FactValue::String("sensor_A".to_string()),
    );
    p1.insert("temp".to_string(), FactValue::Real(22.5));
    stream.ingest(&RuleEvent::new("read-1", "iot_stream", "Reading", t0, p1));

    assert_eq!(stream.cached_count("sensor_win", "sensor_A"), 1);

    // Evict after window duration (60ms) -> events expire, but key is within 100ms TTL
    let report1 = stream.evict_expired(t0 + Duration::from_millis(60));
    assert_eq!(stream.cached_count("sensor_win", "sensor_A"), 0);
    assert!(report1.pruned_keys.is_empty());

    // Evict after 150ms -> idle TTL elapsed and window is empty -> key is pruned
    let report2 = stream.evict_expired(t0 + Duration::from_millis(150));
    assert_eq!(report2.pruned_keys, vec!["sensor_A".to_string()]);

    // read_cache must NOT retain zombie/ghost facts
    assert_eq!(stream.cached_count("sensor_win", "sensor_A"), 0);
    assert!((stream.cached_avg("sensor_win", "sensor_A", "temp") - 0.0).abs() < f64::EPSILON);
}

#[tokio::test]
async fn test_keyed_stream_late_data_and_watermark_ref_bug_026() {
    let router = PartitionRouter::new(2, key_by_payload("account"));
    let mut stream = KeyedStream::new("bank_stream", router, None);
    stream.set_late_data_policy(LateDataPolicy::Drop);

    let template = WindowTemplate::count_sliding("tx_win", "bank_stream", 5);
    stream.register_window_template(template);

    let t1 = SystemTime::UNIX_EPOCH + Duration::from_secs(100);

    let mut p1 = HashMap::new();
    p1.insert(
        "account".to_string(),
        FactValue::String("acc-1".to_string()),
    );
    p1.insert("amount".to_string(), FactValue::Real(50.0));
    stream.ingest(&RuleEvent::new("tx-1", "bank_stream", "Tx", t1, p1));

    assert_eq!(stream.cached_count("tx_win", "acc-1"), 1);
    assert_eq!(stream.late_events_count(), 0);

    // Advance effective watermark across shards
    let wm = Watermark::new(SystemTime::UNIX_EPOCH + Duration::from_secs(110));
    stream.advance_watermark(&wm);

    assert_eq!(stream.effective_watermark(), wm);

    // Ingest late event (timestamp 80 < watermark 90) -> rejected by LateDataPolicy::Drop
    let t_old = SystemTime::UNIX_EPOCH + Duration::from_secs(80);
    let mut p_old = HashMap::new();
    p_old.insert(
        "account".to_string(),
        FactValue::String("acc-1".to_string()),
    );
    p_old.insert("amount".to_string(), FactValue::Real(1000.0));
    let res = stream.ingest(&RuleEvent::new(
        "tx-late",
        "bank_stream",
        "Tx",
        t_old,
        p_old,
    ));

    assert!(res.evicted_by_window.is_empty());
    assert_eq!(stream.late_events_count(), 1);
    // Count unchanged in window
    assert_eq!(stream.cached_count("tx_win", "acc-1"), 1);
}
