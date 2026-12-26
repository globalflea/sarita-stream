// Copyright (c) 2026 the Sarita project authors

//! Newline-delimited JSON codec for human-readable Write-Ahead Log files.

use std::io::{BufRead, Write};

use super::format::WALError;
use super::record::{SessionSnapshot, SessionWALRecord};

/// Newline-delimited JSON implementation of the WAL serialization format.
#[derive(Debug, Default, Clone, Copy)]
pub struct JsonWALCodec;

impl JsonWALCodec {
    /// Serializes a WAL record followed by a trailing newline byte.
    ///
    /// # Errors
    /// Returns [`WALError::Json`] if serialization fails.
    pub fn encode_record(record: &SessionWALRecord) -> Result<Vec<u8>, WALError> {
        let mut buffer = serde_json::to_vec(record)?;
        buffer.push(b'\n');
        Ok(buffer)
    }

    /// Writes an encoded record to the destination writer.
    ///
    /// # Errors
    /// Returns [`WALError`] on serialization or write failure.
    pub fn write_record<W: Write>(
        writer: &mut W,
        record: &SessionWALRecord,
    ) -> Result<(), WALError> {
        let bytes = Self::encode_record(record)?;
        writer.write_all(&bytes)?;
        Ok(())
    }

    /// Reads all newline-delimited records from a buffered reader.
    ///
    /// # Errors
    /// Returns [`WALError`] on parse or I/O failure.
    pub fn read_all_records<R: BufRead>(reader: &mut R) -> Result<Vec<SessionWALRecord>, WALError> {
        let mut records = Vec::new();
        let mut line = String::new();

        while reader.read_line(&mut line)? > 0 {
            let trimmed = line.trim();
            if !trimmed.is_empty() {
                let record: SessionWALRecord = serde_json::from_str(trimmed)?;
                records.push(record);
            }
            line.clear();
        }

        Ok(records)
    }

    /// Encodes a session snapshot as pretty or compact JSON.
    ///
    /// # Errors
    /// Returns [`WALError::Json`] if serialization fails.
    pub fn encode_snapshot(snapshot: &SessionSnapshot) -> Result<Vec<u8>, WALError> {
        Ok(serde_json::to_vec(snapshot)?)
    }

    /// Decodes a session snapshot from a slice of JSON bytes.
    ///
    /// # Errors
    /// Returns [`WALError::Json`] if deserialization fails.
    pub fn decode_snapshot(bytes: &[u8]) -> Result<SessionSnapshot, WALError> {
        Ok(serde_json::from_slice(bytes)?)
    }
}
