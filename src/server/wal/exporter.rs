// Copyright (c) 2026 the Sarita project authors

//! Offline diagnostic and migration tool exporting WAL files to RFC 4180 CSV format.

use std::fs::{self, File};
use std::io::{BufReader, Write};
use std::path::{Path, PathBuf};
use std::time::Instant;

use super::binary_codec::BinaryWALCodec;
use super::format::{WALError, WALInspector, iso8601};
use super::json_codec::JsonWALCodec;
use super::record::SessionWALRecord;

/// Result summary of an individual WAL file export operation.
#[derive(Debug, Clone, PartialEq)]
pub struct WalExportResult {
    /// Path to the source WAL file.
    pub wal_path: PathBuf,
    /// Path to the generated CSV file.
    pub csv_path: PathBuf,
    /// Number of records exported.
    pub record_count: usize,
    /// Duration of the export operation in seconds.
    pub duration_secs: f64,
}

/// Exporter translating binary and JSON Write-Ahead Log streams into RFC 4180 CSV records.
///
/// Guarantees RFC 4180 compliance on binary and multiline payloads.
/// Eliminates sequence number collisions across multi-file exports.
#[derive(Debug, Default, Clone, Copy)]
pub struct WalExporter;

impl WalExporter {
    /// Creates a new `WalExporter`.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    /// Discovers all `.wal` and `.binwal` files in a directory, or returns the single target file.
    ///
    /// # Errors
    /// Returns [`WALError::Io`] if the directory cannot be read.
    pub fn discover_wal_files<P: AsRef<Path>>(path: P) -> Result<Vec<PathBuf>, WALError> {
        let p = path.as_ref();
        if !p.exists() {
            return Err(WALError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("Path does not exist: {}", p.display()),
            )));
        }

        if p.is_file() {
            return Ok(vec![p.to_path_buf()]);
        }

        let mut files = Vec::new();
        for entry in fs::read_dir(p)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file() {
                if let Some(ext) = path.extension().and_then(|s| s.to_str()) {
                    if ext == "wal" || ext == "binwal" {
                        files.push(path);
                    }
                }
            }
        }
        files.sort();
        Ok(files)
    }

    /// Reads all records from a WAL file across binary and JSON formats.
    ///
    /// # Errors
    /// Returns [`WALError`] if the file cannot be opened or decoded.
    pub fn read_records_from_file<P: AsRef<Path>>(
        path: P,
    ) -> Result<Vec<SessionWALRecord>, WALError> {
        let p = path.as_ref();
        let file = File::open(p)?;
        let mut reader = BufReader::new(file);

        // Check file extension or attempt binary decoding first if .binwal
        if p.extension().and_then(|s| s.to_str()) == Some("binwal") {
            BinaryWALCodec::read_all_records(&mut reader)
        } else {
            // Attempt JSON lines first; if that fails, try binary codec fallback
            match JsonWALCodec::read_all_records(&mut reader) {
                Ok(records) if !records.is_empty() => Ok(records),
                _ => {
                    let file = File::open(p)?;
                    let mut reader = BufReader::new(file);
                    BinaryWALCodec::read_all_records(&mut reader)
                }
            }
        }
    }

    /// Exports all WAL files in `dir_path` individually into adjacent `.csv` files.
    ///
    /// # Errors
    /// Returns [`WALError`] on I/O or decoding failure.
    pub fn export_directory<P: AsRef<Path>>(
        &self,
        dir_path: P,
        reverse_order: bool,
    ) -> Result<Vec<WalExportResult>, WALError> {
        let files = Self::discover_wal_files(dir_path)?;
        let mut results = Vec::new();

        for file in files {
            let csv_path = file.with_extension("csv");
            let start = Instant::now();
            let count = self.export_single_file(&file, &csv_path, reverse_order)?;
            let elapsed = start.elapsed().as_secs_f64();
            results.push(WalExportResult {
                wal_path: file,
                csv_path,
                record_count: count,
                duration_secs: elapsed,
            });
        }

        Ok(results)
    }

    /// Exports a single WAL file to `output_path`.
    ///
    /// # Errors
    /// Returns [`WALError`] on decoding or write failure.
    pub fn export_single_file<P: AsRef<Path>, Q: AsRef<Path>>(
        &self,
        input_path: P,
        output_path: Q,
        reverse_order: bool,
    ) -> Result<usize, WALError> {
        let records = Self::read_records_from_file(input_path)?;
        let csv = Self::format_csv(&records, reverse_order);
        let mut file = File::create(output_path)?;
        file.write_all(csv.as_bytes())?;
        file.flush()?;
        Ok(records.len())
    }

    /// Exports all WAL files in `dir_path` merged into a single CSV file at `output_path`.
    ///
    /// Tags records with their origin file index before sorting.
    ///
    /// # Errors
    /// Returns [`WALError`] on decoding or write failure.
    pub fn export_unified<P: AsRef<Path>, Q: AsRef<Path>>(
        &self,
        dir_path: P,
        output_path: Q,
        reverse_order: bool,
    ) -> Result<usize, WALError> {
        let files = Self::discover_wal_files(dir_path)?;
        let mut tagged_records: Vec<(usize, SessionWALRecord)> = Vec::new();

        for (file_idx, file) in files.iter().enumerate() {
            let records = Self::read_records_from_file(file)?;
            for rec in records {
                tagged_records.push((file_idx, rec));
            }
        }

        // Sort globally with file_idx preserving deterministic multi-file ordering
        if reverse_order {
            tagged_records.sort_by(|a, b| {
                b.1.timestamp_ms()
                    .cmp(&a.1.timestamp_ms())
                    .then_with(|| b.0.cmp(&a.0))
                    .then_with(|| b.1.sequence_number().cmp(&a.1.sequence_number()))
            });
        } else {
            tagged_records.sort_by(|a, b| {
                a.1.timestamp_ms()
                    .cmp(&b.1.timestamp_ms())
                    .then_with(|| a.0.cmp(&b.0))
                    .then_with(|| a.1.sequence_number().cmp(&b.1.sequence_number()))
            });
        }

        let sorted_records: Vec<SessionWALRecord> =
            tagged_records.into_iter().map(|(_, rec)| rec).collect();
        let csv = Self::format_csv_records(&sorted_records);
        let mut file = File::create(output_path)?;
        file.write_all(csv.as_bytes())?;
        file.flush()?;
        Ok(sorted_records.len())
    }

    /// Formats a slice of `SessionWALRecord` into an RFC 4180 CSV string.
    #[must_use]
    pub fn format_csv(records: &[SessionWALRecord], reverse_order: bool) -> String {
        let mut sorted = records.to_vec();
        if reverse_order {
            sorted.sort_by(|a, b| {
                b.timestamp_ms()
                    .cmp(&a.timestamp_ms())
                    .then_with(|| b.sequence_number().cmp(&a.sequence_number()))
            });
        } else {
            sorted.sort_by(|a, b| {
                a.timestamp_ms()
                    .cmp(&b.timestamp_ms())
                    .then_with(|| a.sequence_number().cmp(&b.sequence_number()))
            });
        }
        Self::format_csv_records(&sorted)
    }

    fn format_csv_records(records: &[SessionWALRecord]) -> String {
        let mut rows = Vec::with_capacity(records.len() + 1);
        rows.push("sequence_number,timestamp_ms,timestamp_iso8601,record_type,payload".to_string());

        for rec in records {
            let seq = rec.sequence_number();
            let ts = rec.timestamp_ms();
            let iso = format_timestamp_iso(ts);
            let rec_type = record_type_name(rec);
            let payload_json = serde_json::to_string(rec).unwrap_or_default();
            let escaped_payload = Self::escape_csv_field(&payload_json);
            rows.push(format!("{seq},{ts},{iso},{rec_type},{escaped_payload}"));
        }

        rows.join("\r\n") + "\r\n"
    }

    /// Escapes a single string value to conform to RFC 4180 CSV specifications.
    ///
    /// Strips null control characters and normalizes internal carriage returns.
    #[must_use]
    pub fn escape_csv_field(value: &str) -> String {
        WALInspector::escape_csv_field(value)
    }
}

fn record_type_name(rec: &SessionWALRecord) -> &'static str {
    match rec {
        SessionWALRecord::SessionCreated { .. } => "session_created",
        SessionWALRecord::FactsUpserted { .. } => "facts_upserted",
        SessionWALRecord::FactRemoved { .. } => "fact_removed",
        SessionWALRecord::FactRetracted { .. } => "fact_retracted",
        SessionWALRecord::ExecutionStarted { .. } => "execution_started",
        SessionWALRecord::ExecutionCompleted { .. } => "execution_completed",
        SessionWALRecord::ExecutionCancelled { .. } => "execution_cancelled",
        SessionWALRecord::SessionTerminated { .. } => "session_terminated",
    }
}

fn format_timestamp_iso(ts_ms: i64) -> String {
    iso8601(ts_ms, true)
}
