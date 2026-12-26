// Copyright (c) 2026 the Sarita project authors

//! High-performance binary length-prefixed WAL codec with magic header and CRC32 framing.

use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use super::format::{
    LEGACY_SNAPSHOT_MARKER, LEGACY_WAL_MARKER, WAL_BINARY_MAGIC, WAL_BINARY_VERSION, WALError,
};
use super::record::{SessionSnapshot, SessionWALRecord};

/// Magic 4-byte header distinguishing binary snapshot files ("RSNP", rule engine snapshot).
pub const WAL_SNAPSHOT_MAGIC: [u8; 4] = *b"RSNP";

/// Maximum permitted single record payload size (64 MiB) to prevent OOM on corrupt input.
const MAX_RECORD_SIZE: u32 = 64 * 1024 * 1024;

/// Computes standard IEEE 802.3 32-bit Cyclic Redundancy Check (CRC32).
#[must_use]
pub fn compute_crc32(data: &[u8]) -> u32 {
    sarita_core::hashing::crc32_checksum(data)
}

/// Accepts the current and the legacy marker of a kind of file; any other is an error that names it.
fn check_marker(found: [u8; 4], current: [u8; 4], legacy: [u8; 4]) -> Result<(), WALError> {
    if found == current || found == legacy {
        return Ok(());
    }
    Err(WALError::InvalidMagicHeader {
        found,
        expected: current,
    })
}

/// Binary implementation of the WAL serialization format with data integrity verification.
#[derive(Debug, Default, Clone, Copy)]
pub struct BinaryWALCodec;

impl BinaryWALCodec {
    /// Writes the 6-byte file preamble (magic bytes + format version) to a new binary WAL file.
    ///
    /// # Errors
    /// Returns [`WALError::Io`] if writing fails.
    pub fn write_header<W: Write>(writer: &mut W) -> Result<(), WALError> {
        writer.write_all(&WAL_BINARY_MAGIC)?;
        writer.write_all(&WAL_BINARY_VERSION.to_be_bytes())?;
        Ok(())
    }

    /// Before records are appended to the file at `path`: writes the header if the file is empty, else checks the one
    /// it has, so that records never end up behind a header that no reader accepts. A header with the legacy marker is
    /// kept as it is: both markers introduce the same records.
    ///
    /// # Errors
    /// As [`Self::write_header`] and [`Self::read_and_validate_header`].
    pub fn write_or_check_header<W: Write>(path: &Path, writer: &mut W) -> Result<(), WALError> {
        if std::fs::metadata(path)?.len() == 0 {
            Self::write_header(writer)
        } else {
            Self::read_and_validate_header(&mut File::open(path)?)
        }
    }

    /// Validates the binary header of an open WAL stream; the marker may be the current or the legacy one.
    ///
    /// # Errors
    /// Returns [`WALError::InvalidMagicHeader`] or [`WALError::UnsupportedVersion`].
    pub fn read_and_validate_header<R: Read>(reader: &mut R) -> Result<(), WALError> {
        let mut magic = [0u8; 4];
        reader.read_exact(&mut magic)?;
        check_marker(magic, WAL_BINARY_MAGIC, LEGACY_WAL_MARKER)?;

        let mut version_bytes = [0u8; 2];
        reader.read_exact(&mut version_bytes)?;
        let version = u16::from_be_bytes(version_bytes);
        if version != WAL_BINARY_VERSION {
            return Err(WALError::UnsupportedVersion(version));
        }

        Ok(())
    }

    /// Serializes a WAL record into a framed binary buffer with big-endian length and CRC32.
    ///
    /// Frame layout: `[Length: u32 BE (4B)][CRC32: u32 BE (4B)][Payload: N bytes]`
    ///
    /// # Errors
    /// Returns [`WALError::Json`] or [`WALError::RecordTooLarge`].
    pub fn encode_record(record: &SessionWALRecord) -> Result<Vec<u8>, WALError> {
        let payload = serde_json::to_vec(record)?;
        let len = u32::try_from(payload.len()).map_err(|_| WALError::RecordTooLarge(u32::MAX))?;
        if len > MAX_RECORD_SIZE {
            return Err(WALError::RecordTooLarge(len));
        }

        let checksum = compute_crc32(&payload);
        let mut frame = Vec::with_capacity(8 + payload.len());
        frame.extend_from_slice(&len.to_be_bytes());
        frame.extend_from_slice(&checksum.to_be_bytes());
        frame.extend_from_slice(&payload);
        Ok(frame)
    }

    /// Writes an encoded record frame to the destination writer.
    ///
    /// # Errors
    /// Returns [`WALError`] on serialization or write failure.
    pub fn write_record<W: Write>(
        writer: &mut W,
        record: &SessionWALRecord,
    ) -> Result<(), WALError> {
        let frame = Self::encode_record(record)?;
        writer.write_all(&frame)?;
        Ok(())
    }

    /// Reads all framed binary records from a reader. Incomplete trailing records are safely tolerated.
    ///
    /// # Errors
    /// Returns [`WALError`] on file corruption or checksum mismatch.
    pub fn read_all_records<R: Read>(reader: &mut R) -> Result<Vec<SessionWALRecord>, WALError> {
        let mut records = Vec::new();

        // Read and validate file header
        Self::read_and_validate_header(reader)?;

        loop {
            let mut len_buf = [0u8; 4];
            match reader.read_exact(&mut len_buf) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
                Err(e) => return Err(WALError::Io(e)),
            }

            let len = u32::from_be_bytes(len_buf);
            if len > MAX_RECORD_SIZE {
                return Err(WALError::RecordTooLarge(len));
            }

            let mut crc_buf = [0u8; 4];
            if let Err(e) = reader.read_exact(&mut crc_buf) {
                if e.kind() == std::io::ErrorKind::UnexpectedEof {
                    break; // Cleanly tolerate incomplete trailing record
                }
                return Err(WALError::Io(e));
            }
            let expected_crc = u32::from_be_bytes(crc_buf);

            let mut payload = vec![0u8; len as usize];
            if let Err(e) = reader.read_exact(&mut payload) {
                if e.kind() == std::io::ErrorKind::UnexpectedEof {
                    break; // Cleanly tolerate incomplete trailing record
                }
                return Err(WALError::Io(e));
            }

            let actual_crc = compute_crc32(&payload);
            if actual_crc != expected_crc {
                return Err(WALError::ChecksumMismatch {
                    expected: expected_crc,
                    actual: actual_crc,
                });
            }

            let record: SessionWALRecord = serde_json::from_slice(&payload)?;
            records.push(record);
        }

        Ok(records)
    }

    /// Encodes a session snapshot into a binary buffer with magic header and CRC32 checksum.
    ///
    /// # Errors
    /// Returns [`WALError::Json`] or [`WALError::RecordTooLarge`].
    pub fn encode_snapshot(snapshot: &SessionSnapshot) -> Result<Vec<u8>, WALError> {
        let payload = serde_json::to_vec(snapshot)?;
        let len = u32::try_from(payload.len()).map_err(|_| WALError::RecordTooLarge(u32::MAX))?;
        let checksum = compute_crc32(&payload);

        let mut buf = Vec::with_capacity(14 + payload.len());
        buf.extend_from_slice(&WAL_SNAPSHOT_MAGIC);
        buf.extend_from_slice(&WAL_BINARY_VERSION.to_be_bytes());
        buf.extend_from_slice(&len.to_be_bytes());
        buf.extend_from_slice(&checksum.to_be_bytes());
        buf.extend_from_slice(&payload);
        Ok(buf)
    }

    /// Decodes a session snapshot from a binary slice; the marker may be the current or the legacy one.
    ///
    /// # Errors
    /// Returns [`WALError`] on invalid magic header or checksum mismatch.
    pub fn decode_snapshot(bytes: &[u8]) -> Result<SessionSnapshot, WALError> {
        if bytes.len() < 14 {
            return Err(WALError::TruncatedRecord);
        }

        let magic = [bytes[0], bytes[1], bytes[2], bytes[3]];
        check_marker(magic, WAL_SNAPSHOT_MAGIC, LEGACY_SNAPSHOT_MARKER)?;

        let version = u16::from_be_bytes([bytes[4], bytes[5]]);
        if version != WAL_BINARY_VERSION {
            return Err(WALError::UnsupportedVersion(version));
        }

        let len = u32::from_be_bytes([bytes[6], bytes[7], bytes[8], bytes[9]]) as usize;
        let expected_crc = u32::from_be_bytes([bytes[10], bytes[11], bytes[12], bytes[13]]);

        if bytes.len() < 14 + len {
            return Err(WALError::TruncatedRecord);
        }

        let payload = &bytes[14..14 + len];
        let actual_crc = compute_crc32(payload);
        if actual_crc != expected_crc {
            return Err(WALError::ChecksumMismatch {
                expected: expected_crc,
                actual: actual_crc,
            });
        }

        Ok(serde_json::from_slice(payload)?)
    }
}
