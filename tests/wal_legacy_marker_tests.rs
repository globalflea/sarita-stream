// Copyright (c) 2026 the Sarita project authors

//! Log and snapshot files that begin with the markers used before 2026-12-25: read, exported and appended to like
//! current ones. New files get the current markers; any other marker is refused.

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

use sarita_stream::server::wal::{
    BinaryWALCodec, FileSessionWALStorage, SessionSnapshot, SessionWALRecord, WALError, WALFormat,
    WALSyncPolicy, WalExporter,
};

// Marker and version, written out here so that a change of the constants in the crate is noticed.
const OLD_LOG: &[u8] = b"GRUL\x00\x01";
const NEW_LOG: &[u8] = b"RWAL\x00\x01";
const OLD_SNAPSHOT: &[u8] = b"GRUS\x00\x01";
const NEW_SNAPSHOT: &[u8] = b"RSNP\x00\x01";

/// A storage in a folder of its own, which is removed at the end.
struct Fixture {
    dir: PathBuf,
    storage: FileSessionWALStorage,
}

impl Fixture {
    fn new(name: &str) -> Self {
        let dir =
            std::env::temp_dir().join(format!("wal_legacy_marker_{name}_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let storage = open(&dir);
        Self { dir, storage }
    }

    fn log(&self, session: &str) -> PathBuf {
        self.storage.segment_path(session).unwrap()
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

fn open(dir: &PathBuf) -> FileSessionWALStorage {
    FileSessionWALStorage::new(dir, WALFormat::Binary, 50, WALSyncPolicy::Immediate).unwrap()
}

fn upsert(seq: u64) -> SessionWALRecord {
    SessionWALRecord::FactsUpserted {
        seq,
        facts: HashMap::from([("total".to_string(), serde_json::json!(seq * 10))]),
        timestamp_ms: 1_000 + i64::try_from(seq).unwrap(),
    }
}

fn records() -> Vec<SessionWALRecord> {
    vec![upsert(1), upsert(2), upsert(3)]
}

fn log_file(header: &[u8], records: &[SessionWALRecord]) -> Vec<u8> {
    let mut bytes = header.to_vec();
    for record in records {
        BinaryWALCodec::write_record(&mut bytes, record).unwrap();
    }
    bytes
}

fn snapshot(seq: u64) -> SessionSnapshot {
    SessionSnapshot {
        session_id: "old".to_string(),
        ruleset_name: "Pricing".to_string(),
        seq,
        status: "idle".to_string(),
        facts: HashMap::from([("total".to_string(), serde_json::json!(seq * 10))]),
        retracted_keys: Vec::new(),
        created_at_ms: 1_000,
        last_activity_at_ms: 1_010,
    }
}

fn old_snapshot_file(snapshot: &SessionSnapshot) -> Vec<u8> {
    let current = BinaryWALCodec::encode_snapshot(snapshot).unwrap();
    assert_eq!(&current[..6], NEW_SNAPSHOT);
    [OLD_SNAPSHOT, &current[6..]].concat()
}

#[test]
fn test_old_marker_log_loads_the_same_records_as_a_new_one() {
    let fx = Fixture::new("load");
    fs::write(fx.log("old"), log_file(OLD_LOG, &records())).unwrap();
    fs::write(fx.log("new"), log_file(NEW_LOG, &records())).unwrap();
    let old = fx.storage.load_session("old").unwrap().unwrap();
    assert_eq!(old, (None, records()));
    assert_eq!(old, fx.storage.load_session("new").unwrap().unwrap());
}

#[test]
fn test_old_marker_log_is_still_verified_by_checksum() {
    let mut bytes = log_file(OLD_LOG, &records());
    *bytes.last_mut().unwrap() ^= 0xFF;
    let error = BinaryWALCodec::read_all_records(&mut &bytes[..]).unwrap_err();
    assert!(matches!(error, WALError::ChecksumMismatch { .. }));
}

#[test]
fn test_old_marker_snapshot_loads_like_a_new_one() {
    let fx = Fixture::new("snapshot");
    let bytes = old_snapshot_file(&snapshot(2));
    assert_eq!(
        BinaryWALCodec::decode_snapshot(&bytes).unwrap(),
        snapshot(2)
    );
    fs::write(fx.dir.join("old.binsnap"), bytes).unwrap();
    fs::write(fx.log("old"), log_file(OLD_LOG, &[upsert(3)])).unwrap();
    let loaded = fx.storage.load_session("old").unwrap().unwrap();
    assert_eq!(loaded, (Some(snapshot(2)), vec![upsert(3)]));
}

#[test]
fn test_old_marker_log_is_exported_under_either_extension() {
    let fx = Fixture::new("export");
    // `.wal` is tried as JSON first, then as binary.
    for name in ["old.binwal", "old_too.wal"] {
        let path = fx.dir.join(name);
        fs::write(&path, log_file(OLD_LOG, &records())).unwrap();
        let csv = path.with_extension("csv");
        let count = WalExporter::new()
            .export_single_file(&path, &csv, false)
            .unwrap();
        assert_eq!(count, 3);
        assert_eq!(
            fs::read_to_string(&csv).unwrap(),
            WalExporter::format_csv(&records(), false)
        );
    }
}

#[test]
fn test_append_to_an_old_marker_log_keeps_its_marker() {
    let fx = Fixture::new("append");
    fs::write(fx.log("old"), log_file(OLD_LOG, &records())).unwrap();
    fx.storage.append(&upsert(4), "old").unwrap();
    fx.storage.append(&upsert(5), "old").unwrap();

    let all: Vec<_> = (1..=5).map(upsert).collect();
    assert_eq!(fs::read(fx.log("old")).unwrap(), log_file(OLD_LOG, &all));
    let reloaded = open(&fx.dir).load_session("old").unwrap().unwrap();
    assert_eq!(reloaded, (None, all));
}

#[test]
fn test_new_files_get_the_new_markers() {
    let fx = Fixture::new("new");
    fx.storage.append(&upsert(1), "old").unwrap();
    assert_eq!(
        fs::read(fx.log("old")).unwrap(),
        log_file(NEW_LOG, &[upsert(1)])
    );
    fx.storage.compact("old", &snapshot(1)).unwrap();
    let written = fs::read(fx.dir.join("old.binsnap")).unwrap();
    assert_eq!(&written[..6], NEW_SNAPSHOT);
}

#[test]
fn test_compaction_of_old_marker_files_writes_the_new_markers() {
    let fx = Fixture::new("compact");
    let snapshot_path = fx.dir.join("old.binsnap");
    fs::write(&snapshot_path, old_snapshot_file(&snapshot(0))).unwrap();
    fs::write(fx.log("old"), log_file(OLD_LOG, &records())).unwrap();

    // The snapshot covers none of the records, so all of them stay in the log.
    fx.storage.compact("old", &snapshot(0)).unwrap();
    assert_eq!(
        fs::read(fx.log("old")).unwrap(),
        log_file(NEW_LOG, &records())
    );
    assert_eq!(&fs::read(&snapshot_path).unwrap()[..6], NEW_SNAPSHOT);
    let loaded = fx.storage.load_session("old").unwrap().unwrap();
    assert_eq!(loaded, (Some(snapshot(0)), records()));
}

#[test]
fn test_unknown_markers_are_refused_by_name() {
    let fx = Fixture::new("unknown");
    let bytes = log_file(b"NOPE\x00\x01", &records());
    fs::write(fx.log("other"), &bytes).unwrap();
    let message =
        "Invalid WAL magic header: found 0x4E4F5045 (\"NOPE\"), expected 0x5257414C (\"RWAL\")";
    let refused = |error: WALError| assert_eq!(error.to_string(), message);
    refused(fx.storage.load_session("other").unwrap_err());
    refused(fx.storage.append(&upsert(4), "other").unwrap_err());
    refused(WalExporter::read_records_from_file(fx.log("other")).unwrap_err());
    assert_eq!(fs::read(fx.log("other")).unwrap(), bytes, "left untouched");

    // Bytes that cannot be printed are shown as hex only. A log's marker does not make a snapshot.
    for (marker, found) in [
        (*b"\x00\xFF\x01\x02", "0x00FF0102"),
        (*b"GRUL", "0x4752554C (\"GRUL\")"),
    ] {
        let file = [&marker[..], &[0; 10]].concat();
        let error = BinaryWALCodec::decode_snapshot(&file).unwrap_err();
        assert_eq!(
            error.to_string(),
            format!("Invalid WAL magic header: found {found}, expected 0x52534E50 (\"RSNP\")")
        );
    }
}

/// The marker alone does not make a file one of ours: other software begins its logs with `GRUL` too, but goes on with
/// the length of the first record, without a version. Such a file is refused, and appending leaves it alone.
#[test]
fn test_old_marker_without_a_version_is_refused() {
    let fx = Fixture::new("no_version");
    let bytes = b"GRUL\x00\x00\x00\x03abc".to_vec();
    fs::write(fx.log("other"), &bytes).unwrap();
    let error = fx.storage.load_session("other").unwrap_err();
    assert!(matches!(error, WALError::UnsupportedVersion(0)));
    let error = fx.storage.append(&upsert(1), "other").unwrap_err();
    assert!(matches!(error, WALError::UnsupportedVersion(0)));
    assert_eq!(fs::read(fx.log("other")).unwrap(), bytes);
}
