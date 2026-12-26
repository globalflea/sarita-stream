// Copyright (c) 2026 the Sarita project authors

//! Integration tests for WAL persistence, binary/JSON framing, checksums, and recovery.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use sarita_stream::server::wal::{
    BinaryWALCodec, FileSessionWALStorage, JsonWALCodec, SessionSnapshot, SessionWALRecord,
    WALError, WALFormat, WALSyncPolicy, compute_crc32,
};

fn temp_wal_dir(suffix: &str) -> PathBuf {
    let mut dir = std::env::temp_dir();
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    dir.push(format!("sarita_wal_test_{suffix}_{nanos}"));
    dir
}

#[test]
fn test_json_wal_codec_roundtrip() {
    let mut facts = HashMap::new();
    facts.insert("user".to_string(), serde_json::json!("alice"));
    facts.insert("age".to_string(), serde_json::json!(30));

    let record = SessionWALRecord::FactsUpserted {
        seq: 1,
        facts,
        timestamp_ms: 1_700_000_000,
    };

    let encoded = JsonWALCodec::encode_record(&record).expect("encoding should succeed");
    assert!(encoded.ends_with(b"\n"));

    let mut reader = std::io::BufReader::new(&encoded[..]);
    let records = JsonWALCodec::read_all_records(&mut reader).expect("decoding should succeed");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].sequence_number(), 1);
}

#[test]
fn test_binary_wal_codec_crc32_and_magic_header() {
    let mut facts = HashMap::new();
    facts.insert("status".to_string(), serde_json::json!("active"));
    facts.insert("score".to_string(), serde_json::json!(95.5));

    let record = SessionWALRecord::FactsUpserted {
        seq: 42,
        facts,
        timestamp_ms: 1_700_000_123,
    };

    let mut buffer = Vec::new();
    BinaryWALCodec::write_header(&mut buffer).expect("writing header must succeed");
    assert_eq!(&buffer[0..4], b"RWAL");

    BinaryWALCodec::write_record(&mut buffer, &record).expect("writing record must succeed");

    let mut reader = std::io::BufReader::new(&buffer[..]);
    let records =
        BinaryWALCodec::read_all_records(&mut reader).expect("reading binary records must succeed");
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].sequence_number(), 42);
}

#[test]
fn test_binary_wal_checksum_corruption_detection() {
    let mut facts = HashMap::new();
    facts.insert("temp".to_string(), serde_json::json!(100));

    let record = SessionWALRecord::FactsUpserted {
        seq: 1,
        facts,
        timestamp_ms: 1_700_000_000,
    };

    let mut buffer = Vec::new();
    BinaryWALCodec::write_header(&mut buffer).unwrap();
    BinaryWALCodec::write_record(&mut buffer, &record).unwrap();

    // Corrupt one payload byte
    let last = buffer.len() - 1;
    buffer[last] ^= 0xFF;

    let mut reader = std::io::BufReader::new(&buffer[..]);
    let err = BinaryWALCodec::read_all_records(&mut reader).unwrap_err();
    match err {
        WALError::ChecksumMismatch { .. } => {}
        other => panic!("expected ChecksumMismatch, got: {other:?}"),
    }
}

#[test]
fn test_wal_storage_append_and_recovery_json() {
    let dir = temp_wal_dir("json_recovery");
    let storage =
        FileSessionWALStorage::new(&dir, WALFormat::Json, 50, WALSyncPolicy::Immediate).unwrap();

    let sess_id = "sess-recovery-1";
    let rec1 = SessionWALRecord::SessionCreated {
        session_id: sess_id.to_string(),
        ruleset_name: "CartRules".to_string(),
        timestamp_ms: 1_700_000_000,
    };
    storage.append(&rec1, sess_id).unwrap();

    let mut facts = HashMap::new();
    facts.insert("total".to_string(), serde_json::json!(150.0));
    let rec2 = SessionWALRecord::FactsUpserted {
        seq: 1,
        facts,
        timestamp_ms: 1_700_000_010,
    };
    storage.append(&rec2, sess_id).unwrap();

    let loaded = storage
        .load_session(sess_id)
        .unwrap()
        .expect("session must exist");
    assert!(loaded.0.is_none());
    assert_eq!(loaded.1.len(), 2);
    assert_eq!(loaded.1[1].sequence_number(), 1);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_wal_storage_compaction_retains_tail_records() {
    let dir = temp_wal_dir("compaction_tail");
    let storage =
        FileSessionWALStorage::new(&dir, WALFormat::Binary, 2, WALSyncPolicy::Immediate).unwrap();

    let sess_id = "sess-compact-1";
    storage
        .append(
            &SessionWALRecord::SessionCreated {
                session_id: sess_id.to_string(),
                ruleset_name: "Pricing".to_string(),
                timestamp_ms: 1_000,
            },
            sess_id,
        )
        .unwrap();

    let mut facts1 = HashMap::new();
    facts1.insert("price".to_string(), serde_json::json!(50));
    storage
        .append(
            &SessionWALRecord::FactsUpserted {
                seq: 1,
                facts: facts1.clone(),
                timestamp_ms: 1_010,
            },
            sess_id,
        )
        .unwrap();

    // Snapshot at sequence 1
    let snapshot = SessionSnapshot {
        session_id: sess_id.to_string(),
        ruleset_name: "Pricing".to_string(),
        seq: 1,
        status: "idle".to_string(),
        facts: facts1,
        retracted_keys: Vec::new(),
        created_at_ms: 1_000,
        last_activity_at_ms: 1_010,
    };

    // Before compact is executed, simulate a concurrent record with seq: 2 arriving
    let mut facts2 = HashMap::new();
    facts2.insert("discount".to_string(), serde_json::json!(10));
    storage
        .append(
            &SessionWALRecord::FactsUpserted {
                seq: 2,
                facts: facts2,
                timestamp_ms: 1_020,
            },
            sess_id,
        )
        .unwrap();

    // Now compact at seq: 1 (seq: 2 must NOT be lost!)
    storage.compact(sess_id, &snapshot).unwrap();

    let loaded = storage
        .load_session(sess_id)
        .unwrap()
        .expect("session must exist");
    assert!(loaded.0.is_some());
    let recovered_snap = loaded.0.unwrap();
    assert_eq!(recovered_snap.seq, 1);

    // Records newer than seq 1 must still be present in the re-written WAL!
    assert_eq!(loaded.1.len(), 1);
    assert_eq!(loaded.1[0].sequence_number(), 2);

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn test_crc32_algorithm_known_vectors() {
    // Standard IEEE 802.3 test vectors: "123456789" -> 0xCBF43926
    let vector = b"123456789";
    let crc = compute_crc32(vector);
    assert_eq!(crc, 0xCBF4_3926);
}
