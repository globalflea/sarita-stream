// Copyright (c) 2026 the Sarita project authors

//! Storage format declarations, synchronization policies, and WAL error types.

use std::fmt;
use std::time::Duration;

pub use sarita_core::storage::{
    WALError as CoreWALError, WALFormat, WALInspector, WALSyncPolicy as CoreWALSyncPolicy, iso8601,
};

/// Magic 4-byte header distinguishing `Sarita Stream` binary WAL files ("RWAL", rule engine write-ahead log).
pub const WAL_BINARY_MAGIC: [u8; 4] = *b"RWAL";

/// Current version for binary WAL format framing.
pub const WAL_BINARY_VERSION: u16 = 1;

/// Files written before 2026-12-25 begin with these markers (log, then snapshot) in place of the current ones. They are
/// read, never written; everything after the marker is the same. Files of other software that begin with `GRUL` but have
/// no version after it are not of this format, and are refused by their version.
pub(super) const LEGACY_WAL_MARKER: [u8; 4] = *b"GRUL";
pub(super) const LEGACY_SNAPSHOT_MARKER: [u8; 4] = *b"GRUS";

/// Extension methods equipping [`WALFormat`] with `Sarita Stream` file extensions.
pub trait WALFormatExt {
    /// Returns the standard file extension for log files in this format.
    #[must_use]
    fn file_extension(&self) -> &'static str;

    /// Returns the standard file extension for snapshot files in this format.
    #[must_use]
    fn snapshot_extension(&self) -> &'static str;
}

impl WALFormatExt for WALFormat {
    fn file_extension(&self) -> &'static str {
        match self {
            Self::Json => "wal",
            Self::Binary => "binwal",
        }
    }

    fn snapshot_extension(&self) -> &'static str {
        match self {
            Self::Json => "snap",
            Self::Binary => "binsnap",
        }
    }
}

/// Disk persistence synchronization strategy for WAL append operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WALSyncPolicy {
    /// Synchronize (fsync) to disk immediately after every written record.
    #[default]
    Immediate,
    /// Synchronize to disk after accumulating the specified number of records.
    Batch(usize),
    /// Synchronize periodically using a background interval timer.
    Periodic(Duration),
}

impl From<CoreWALSyncPolicy> for WALSyncPolicy {
    fn from(policy: CoreWALSyncPolicy) -> Self {
        match policy {
            CoreWALSyncPolicy::Always => Self::Immediate,
            CoreWALSyncPolicy::EverySecond => Self::Periodic(Duration::from_secs(1)),
            CoreWALSyncPolicy::No => Self::Batch(usize::MAX),
        }
    }
}

/// Errors that can occur during WAL serialization, file I/O, or recovery.
#[derive(Debug)]
pub enum WALError {
    /// Standard input/output filesystem error.
    Io(std::io::Error),
    /// JSON serialization or deserialization error.
    Json(serde_json::Error),
    /// The binary file begins neither with the current marker of its kind (`b"RWAL"` for a log, `b"RSNP"` for a
    /// snapshot) nor with the one used before 2026-12-25.
    InvalidMagicHeader {
        /// The four bytes the file begins with.
        found: [u8; 4],
        /// The current marker of a file of this kind.
        expected: [u8; 4],
    },
    /// Binary format version is unsupported by this engine.
    UnsupportedVersion(u16),
    /// A binary record length prefix indicated a payload exceeding the buffer limit.
    RecordTooLarge(u32),
    /// Record checksum (CRC32) mismatch indicating corruption.
    ChecksumMismatch {
        /// Expected checksum stored in header.
        expected: u32,
        /// Actual computed checksum of payload.
        actual: u32,
    },
    /// Truncated record encountered before expected payload end.
    TruncatedRecord,
}

/// A marker as hex and, if all of it is printable, as text: `0x5257414C ("RWAL")`.
fn describe_marker(marker: [u8; 4]) -> String {
    let hex = format!("0x{:08X}", u32::from_be_bytes(marker));
    if marker.iter().all(u8::is_ascii_graphic) {
        format!("{hex} (\"{}\")", String::from_utf8_lossy(&marker))
    } else {
        hex
    }
}

impl fmt::Display for WALError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "WAL I/O error: {e}"),
            Self::Json(e) => write!(f, "WAL JSON error: {e}"),
            Self::InvalidMagicHeader { found, expected } => write!(
                f,
                "Invalid WAL magic header: found {}, expected {}",
                describe_marker(*found),
                describe_marker(*expected)
            ),
            Self::UnsupportedVersion(v) => write!(f, "Unsupported WAL format version: {v}"),
            Self::RecordTooLarge(len) => write!(f, "WAL record length too large: {len} bytes"),
            Self::ChecksumMismatch { expected, actual } => {
                write!(
                    f,
                    "WAL record checksum mismatch: expected {expected:#x}, got {actual:#x}"
                )
            }
            Self::TruncatedRecord => write!(f, "Unexpected end of file in WAL record"),
        }
    }
}

impl std::error::Error for WALError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            Self::Json(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for WALError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

impl From<serde_json::Error> for WALError {
    fn from(e: serde_json::Error) -> Self {
        Self::Json(e)
    }
}

impl From<CoreWALError> for WALError {
    fn from(err: CoreWALError) -> Self {
        match err {
            CoreWALError::FileNotFound(msg) => {
                Self::Io(std::io::Error::new(std::io::ErrorKind::NotFound, msg))
            }
            CoreWALError::IoError(msg) => Self::Io(std::io::Error::other(msg)),
            CoreWALError::InvalidMagic { expected, found } => Self::InvalidMagicHeader {
                found: found.to_be_bytes(),
                expected: expected.to_be_bytes(),
            },
            CoreWALError::TruncatedLog(_) => Self::TruncatedRecord,
            CoreWALError::ChecksumMismatch { expected, actual } => Self::ChecksumMismatch {
                #[allow(clippy::cast_possible_truncation)]
                expected: expected as u32,
                #[allow(clippy::cast_possible_truncation)]
                actual: actual as u32,
            },
            other => Self::Io(std::io::Error::other(other.to_string())),
        }
    }
}
