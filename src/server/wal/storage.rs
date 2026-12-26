// Copyright (c) 2026 the Sarita project authors

//! Storage engine managing append-only Write-Ahead Log files and snapshot compaction.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use super::binary_codec::BinaryWALCodec;
use super::format::{WALError, WALFormat, WALFormatExt, WALSyncPolicy};
use super::json_codec::JsonWALCodec;
use super::record::{SessionSnapshot, SessionWALRecord};

/// Recovered session snapshot and trailing Write-Ahead Log records.
pub type RecoveredSessionData = (Option<SessionSnapshot>, Vec<SessionWALRecord>);

/// Filesystem-backed Write-Ahead Log manager maintaining active writers and log compaction.
///
/// Retains long-lived buffered writers to avoid file handle churn.
/// Guarantees snapshot compaction preserves subsequent mutations.
pub struct FileSessionWALStorage {
    directory: PathBuf,
    format: WALFormat,
    snapshot_interval: usize,
    sync_policy: WALSyncPolicy,
    writers: Mutex<HashMap<String, BufWriter<File>>>,
    operation_counts: Mutex<HashMap<String, usize>>,
}

impl FileSessionWALStorage {
    /// Creates a new Write-Ahead Log storage manager in the specified directory.
    ///
    /// # Errors
    /// Returns [`WALError::Io`] if the directory cannot be created.
    pub fn new<P: AsRef<Path>>(
        directory: P,
        format: WALFormat,
        snapshot_interval: usize,
        sync_policy: WALSyncPolicy,
    ) -> Result<Self, WALError> {
        let path = directory.as_ref().to_path_buf();
        fs::create_dir_all(&path)?;
        Ok(Self {
            directory: path,
            format,
            snapshot_interval,
            sync_policy,
            writers: Mutex::new(HashMap::new()),
            operation_counts: Mutex::new(HashMap::new()),
        })
    }

    /// Validates that `session_id` is safe for filesystem path construction (prevents path traversal).
    ///
    /// # Errors
    /// Returns [`WALError::Io`] with [`std::io::ErrorKind::InvalidInput`] if `session_id` is invalid.
    pub fn validate_session_id(session_id: &str) -> Result<(), WALError> {
        if session_id.is_empty()
            || session_id == "."
            || session_id == ".."
            || !session_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
        {
            return Err(WALError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                format!("Invalid or unsafe session_id: '{session_id}'"),
            )));
        }
        Ok(())
    }

    /// Returns the validated WAL segment path for `session_id`.
    ///
    /// # Errors
    /// Returns [`WALError::Io`] if `session_id` contains path traversal characters.
    pub fn segment_path(&self, session_id: &str) -> Result<PathBuf, WALError> {
        Self::validate_session_id(session_id)?;
        Ok(self.wal_path(session_id))
    }

    fn wal_path(&self, session_id: &str) -> PathBuf {
        self.directory
            .join(format!("{session_id}.{}", self.format.file_extension()))
    }

    fn snapshot_path(&self, session_id: &str) -> PathBuf {
        self.directory
            .join(format!("{session_id}.{}", self.format.snapshot_extension()))
    }

    /// Appends a new mutation record to the session's active log.
    ///
    /// # Errors
    /// Returns [`WALError`] on write or serialization failure.
    pub fn append(&self, record: &SessionWALRecord, session_id: &str) -> Result<(), WALError> {
        Self::validate_session_id(session_id)?;
        let mut writers = self.writers.lock().unwrap_or_else(PoisonError::into_inner);
        let path = self.wal_path(session_id);

        if !writers.contains_key(session_id) {
            let file = OpenOptions::new().create(true).append(true).open(&path)?;
            let mut w = BufWriter::new(file);
            if self.format == WALFormat::Binary {
                BinaryWALCodec::write_or_check_header(&path, &mut w)?;
            }
            writers.insert(session_id.to_string(), w);
        }
        let Some(writer) = writers.get_mut(session_id) else {
            return Err(WALError::Io(std::io::Error::other("WAL writer missing")));
        };

        match self.format {
            WALFormat::Json => JsonWALCodec::write_record(writer, record)?,
            WALFormat::Binary => BinaryWALCodec::write_record(writer, record)?,
        }

        let mut counts = self
            .operation_counts
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let count = counts.entry(session_id.to_string()).or_insert(0);
        *count += 1;
        let current_count = *count;

        match self.sync_policy {
            WALSyncPolicy::Immediate => {
                writer.flush()?;
                writer.get_ref().sync_data()?;
            }
            WALSyncPolicy::Batch(limit) if current_count % limit == 0 => {
                writer.flush()?;
                writer.get_ref().sync_data()?;
            }
            _ => {}
        }

        Ok(())
    }

    /// Loads the snapshot and any subsequent transaction records for recovery.
    ///
    /// # Errors
    /// Returns [`WALError`] on decoding or read failure.
    pub fn load_session(&self, session_id: &str) -> Result<Option<RecoveredSessionData>, WALError> {
        Self::validate_session_id(session_id)?;
        if let Some(w) = self
            .writers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get_mut(session_id)
        {
            w.flush()?;
        }

        let snap_path = self.snapshot_path(session_id);
        let wal_path = self.wal_path(session_id);

        let snapshot = if snap_path.exists() {
            let bytes = fs::read(&snap_path)?;
            if bytes.is_empty() {
                None
            } else {
                let snap = match self.format {
                    WALFormat::Json => JsonWALCodec::decode_snapshot(&bytes)?,
                    WALFormat::Binary => BinaryWALCodec::decode_snapshot(&bytes)?,
                };
                Some(snap)
            }
        } else {
            None
        };

        let records = if wal_path.exists() {
            let file = File::open(&wal_path)?;
            let mut reader = BufReader::new(file);
            match self.format {
                WALFormat::Json => JsonWALCodec::read_all_records(&mut reader)?,
                WALFormat::Binary => BinaryWALCodec::read_all_records(&mut reader)?,
            }
        } else {
            Vec::new()
        };

        if snapshot.is_none() && records.is_empty() {
            return Ok(None);
        }

        Ok(Some((snapshot, records)))
    }

    /// Compacts log history by persisting a snapshot and rewriting the active WAL file.
    ///
    /// # Errors
    /// Returns [`WALError`] on write failure.
    pub fn compact(&self, session_id: &str, snapshot: &SessionSnapshot) -> Result<(), WALError> {
        Self::validate_session_id(session_id)?;
        let snap_path = self.snapshot_path(session_id);
        let tmp_snap_path = self.directory.join(format!(
            "{session_id}.{}.tmp",
            self.format.snapshot_extension()
        ));
        let wal_path = self.wal_path(session_id);

        let snap_bytes = match self.format {
            WALFormat::Json => JsonWALCodec::encode_snapshot(snapshot)?,
            WALFormat::Binary => BinaryWALCodec::encode_snapshot(snapshot)?,
        };

        fs::write(&tmp_snap_path, snap_bytes)?;
        fs::rename(&tmp_snap_path, &snap_path)?;

        let mut writers = self.writers.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(mut w) = writers.remove(session_id) {
            let _ = w.flush();
        }

        let remaining_records = if wal_path.exists() {
            let file = File::open(&wal_path)?;
            let mut reader = BufReader::new(file);
            let all = match self.format {
                WALFormat::Json => JsonWALCodec::read_all_records(&mut reader)?,
                WALFormat::Binary => BinaryWALCodec::read_all_records(&mut reader)?,
            };
            all.into_iter()
                .filter(|r| r.sequence_number() > snapshot.seq)
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };

        let file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&wal_path)?;
        let mut new_writer = BufWriter::new(file);
        if self.format == WALFormat::Binary {
            BinaryWALCodec::write_header(&mut new_writer)?;
        }
        for rec in remaining_records {
            match self.format {
                WALFormat::Json => JsonWALCodec::write_record(&mut new_writer, &rec)?,
                WALFormat::Binary => BinaryWALCodec::write_record(&mut new_writer, &rec)?,
            }
        }
        new_writer.flush()?;
        writers.insert(session_id.to_string(), new_writer);

        let mut counts = self
            .operation_counts
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        counts.insert(session_id.to_string(), 0);

        Ok(())
    }

    /// Deletes all logs and snapshots for a terminated session.
    ///
    /// # Errors
    /// Returns [`WALError::Io`] if `session_id` is invalid.
    pub fn delete_session(&self, session_id: &str) -> Result<(), WALError> {
        Self::validate_session_id(session_id)?;
        let mut writers = self.writers.lock().unwrap_or_else(PoisonError::into_inner);
        writers.remove(session_id);

        let mut counts = self
            .operation_counts
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        counts.remove(session_id);

        let snap_path = self.snapshot_path(session_id);
        if snap_path.exists() {
            let _ = fs::remove_file(snap_path);
        }

        let wal_path = self.wal_path(session_id);
        if wal_path.exists() {
            let _ = fs::remove_file(wal_path);
        }

        Ok(())
    }

    /// Checks whether the session has reached the snapshot compaction threshold.
    #[must_use]
    pub fn should_compact(&self, session_id: &str) -> bool {
        let counts = self
            .operation_counts
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let count = counts.get(session_id).copied().unwrap_or(0);
        count >= self.snapshot_interval
    }
}
