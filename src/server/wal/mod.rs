// Copyright (c) 2026 the Sarita project authors

//! Transactional Write-Ahead Log (WAL) engine with format codecs and snapshot compaction.

pub mod binary_codec;
pub mod exporter;
pub mod format;
pub mod json_codec;
pub mod record;
pub mod storage;

pub use binary_codec::{BinaryWALCodec, WAL_SNAPSHOT_MAGIC, compute_crc32};
pub use exporter::{WalExportResult, WalExporter};
pub use format::{
    CoreWALError, CoreWALSyncPolicy, WAL_BINARY_MAGIC, WAL_BINARY_VERSION, WALError, WALFormat,
    WALFormatExt, WALInspector, WALSyncPolicy, iso8601,
};
pub use json_codec::JsonWALCodec;
pub use record::{SessionSnapshot, SessionWALRecord};
pub use storage::FileSessionWALStorage;
