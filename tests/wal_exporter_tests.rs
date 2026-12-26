// Copyright (c) 2026 the Sarita project authors

//! Integration tests for WAL to RFC 4180 CSV export and diagnostics.

use std::collections::HashMap;
use std::fs;

use sarita_stream::server::wal::{
    FileSessionWALStorage, SessionWALRecord, WALFormat, WALSyncPolicy, WalExporter,
};

#[test]
fn test_wal_exporter_single_file_json_and_binary() {
    let temp_dir = std::env::temp_dir().join(format!("test_wal_exp_single_{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).expect("temp dir creation should succeed");

    let storage =
        FileSessionWALStorage::new(&temp_dir, WALFormat::Binary, 1000, WALSyncPolicy::Immediate)
            .expect("storage init should succeed");

    let session_id = "session-test-1";
    storage
        .append(
            &SessionWALRecord::SessionCreated {
                session_id: session_id.to_string(),
                ruleset_name: "TestRules".to_string(),
                timestamp_ms: 1_700_000_000_000,
            },
            session_id,
        )
        .expect("append should succeed");

    let mut facts = HashMap::new();
    facts.insert("status".to_string(), serde_json::json!("ACTIVE"));
    storage
        .append(
            &SessionWALRecord::FactsUpserted {
                seq: 1,
                facts,
                timestamp_ms: 1_700_000_001_000,
            },
            session_id,
        )
        .expect("append should succeed");

    let exporter = WalExporter::new();
    let wal_file = temp_dir.join(format!("{session_id}.binwal"));
    let csv_file = temp_dir.join(format!("{session_id}.csv"));

    let count = exporter
        .export_single_file(&wal_file, &csv_file, false)
        .expect("export should succeed");
    assert_eq!(count, 2);

    let csv_content = fs::read_to_string(&csv_file).expect("read csv should succeed");
    let lines: Vec<&str> = csv_content
        .split("\r\n")
        .filter(|l| !l.is_empty())
        .collect();

    assert_eq!(lines.len(), 3); // Header + 2 rows
    assert!(lines[0].starts_with("sequence_number,timestamp_ms"));
    assert!(lines[1].contains("session_created"));
    assert!(lines[2].contains("facts_upserted"));

    let _ = fs::remove_dir_all(&temp_dir);
}

#[test]
fn test_wal_exporter_rfc_4180_escaping_eliminates_ref_bug_050() {
    let unescaped_text = "Alert: \"High Temperature\", severity: CRITICAL\r\nAction: Cooling";
    let escaped = WalExporter::escape_csv_field(unescaped_text);

    // Must double internal quotes and wrap in outer quotes
    assert!(escaped.starts_with('"'));
    assert!(escaped.ends_with('"'));
    assert!(escaped.contains("\"\"High Temperature\"\""));
    assert!(!escaped.contains('\r')); // Carriage returns normalized to \n

    // Simple string without special chars needs no quotes
    let simple = WalExporter::escape_csv_field("NormalStatus");
    assert_eq!(simple, "NormalStatus");
}

#[test]
fn test_wal_exporter_unified_multi_file_eliminates_ref_bug_051() {
    let temp_dir =
        std::env::temp_dir().join(format!("test_wal_exp_unified_{}", std::process::id()));
    let _ = fs::remove_dir_all(&temp_dir);
    fs::create_dir_all(&temp_dir).expect("temp dir creation should succeed");

    let storage =
        FileSessionWALStorage::new(&temp_dir, WALFormat::Binary, 1000, WALSyncPolicy::Immediate)
            .expect("storage init should succeed");

    // Session 1: ts = 1000, seq = 1
    let session_1 = "session-alpha";
    storage
        .append(
            &SessionWALRecord::FactsUpserted {
                seq: 1,
                facts: HashMap::new(),
                timestamp_ms: 1_700_000_000_000,
            },
            session_1,
        )
        .expect("append should succeed");

    // Session 2: ts = 1000 (IDENTICAL timestamp), seq = 1
    // These must not collide
    let session_2 = "session-beta";
    storage
        .append(
            &SessionWALRecord::FactsUpserted {
                seq: 1,
                facts: HashMap::new(),
                timestamp_ms: 1_700_000_000_000,
            },
            session_2,
        )
        .expect("append should succeed");

    let exporter = WalExporter::new();
    let unified_csv = temp_dir.join("unified.csv");

    let count = exporter
        .export_unified(&temp_dir, &unified_csv, false)
        .expect("unified export should succeed");
    assert_eq!(count, 2);

    let csv_content = fs::read_to_string(&unified_csv).expect("read csv should succeed");
    let lines: Vec<&str> = csv_content
        .split("\r\n")
        .filter(|l| !l.is_empty())
        .collect();
    assert_eq!(lines.len(), 3); // Header + 2 records

    let _ = fs::remove_dir_all(&temp_dir);
}
