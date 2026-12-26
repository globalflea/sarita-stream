// Copyright (c) 2026 the Sarita project authors

//! gRPC wire frame codec, status codes, and HTTP/2 trailer formatting.

#![allow(
    clippy::cast_possible_truncation,
    clippy::missing_errors_doc,
    clippy::no_effect_underscore_binding
)]

use crate::error::{Result, StreamError};
use bytes::{Buf, BufMut, Bytes, BytesMut};
use serde::{Deserialize, Serialize};

/// Maximum permitted payload size of a single gRPC wire frame (16 MiB).
pub const MAX_GRPC_FRAME_BYTES: usize = 16 * 1024 * 1024;

/// Standard gRPC status codes per specification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[repr(i32)]
pub enum GrpcStatusCode {
    /// The operation completed successfully.
    Ok = 0,
    /// The operation was cancelled.
    Cancelled = 1,
    /// Unknown error.
    Unknown = 2,
    /// Client specified an invalid argument.
    InvalidArgument = 3,
    /// Deadline expired before operation could complete.
    DeadlineExceeded = 4,
    /// Some requested entity was not found.
    NotFound = 5,
    /// Some entity that we attempted to create already exists.
    AlreadyExists = 6,
    /// The caller does not have permission to execute the specified operation.
    PermissionDenied = 7,
    /// Some resource has been exhausted.
    ResourceExhausted = 8,
    /// The system is not in a state required for the operation's execution.
    FailedPrecondition = 9,
    /// The operation was aborted.
    Aborted = 10,
    /// Operation was attempted past the valid range.
    OutOfRange = 11,
    /// The operation is not implemented or not supported.
    Unimplemented = 12,
    /// Internal errors.
    Internal = 13,
    /// The service is currently unavailable.
    Unavailable = 14,
    /// Unrecoverable data loss or corruption.
    DataLoss = 15,
    /// The request does not have valid authentication credentials.
    Unauthenticated = 16,
}

/// Standard gRPC status message carrying code and diagnostic error message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GrpcStatus {
    /// Status code.
    pub code: GrpcStatusCode,
    /// Diagnostic description.
    pub message: String,
}

impl GrpcStatus {
    /// Creates an OK status.
    #[must_use]
    pub const fn ok() -> Self {
        Self {
            code: GrpcStatusCode::Ok,
            message: String::new(),
        }
    }

    /// Creates an error status.
    #[must_use]
    pub fn error(code: GrpcStatusCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl From<StreamError> for GrpcStatus {
    fn from(err: StreamError) -> Self {
        match err {
            StreamError::MaxCycleExceeded(_) => {
                Self::error(GrpcStatusCode::ResourceExhausted, err.to_string())
            }
            StreamError::SchemaViolation(_)
            | StreamError::EvaluationError(_)
            | StreamError::SerializationError(_) => {
                Self::error(GrpcStatusCode::InvalidArgument, err.to_string())
            }
            _ => Self::error(GrpcStatusCode::Internal, err.to_string()),
        }
    }
}

/// Decodes a 5-byte framed gRPC wire payload: `[compressed: u8, len: u32_be, payload...]`.
pub fn decode_grpc_frame(src: &mut BytesMut) -> Result<Option<Bytes>> {
    if src.len() < 5 {
        return Ok(None);
    }

    let compressed = src[0];
    if compressed != 0 {
        return Err(StreamError::SerializationError(
            "Compressed gRPC frames are not supported".to_string(),
        ));
    }

    let len = u32::from_be_bytes([src[1], src[2], src[3], src[4]]) as usize;
    if len > MAX_GRPC_FRAME_BYTES {
        return Err(StreamError::SerializationError(
            "gRPC frame exceeds 16 MiB limit".to_string(),
        ));
    }

    if src.len() < 5 + len {
        return Ok(None);
    }

    src.advance(5);
    let payload = src.split_to(len).freeze();
    Ok(Some(payload))
}

/// Encodes a payload into a 5-byte framed gRPC wire buffer.
#[must_use]
pub fn encode_grpc_frame(payload: &[u8]) -> Bytes {
    let mut buf = BytesMut::with_capacity(5 + payload.len());
    buf.put_u8(0); // uncompressed
    buf.put_u32(payload.len() as u32);
    buf.put_slice(payload);
    buf.freeze()
}

/// Serializes a serializable message into a gRPC frame.
pub fn encode_message<T: Serialize>(msg: &T) -> Result<Bytes> {
    let json_bytes = serde_json::to_vec(msg)
        .map_err(|e| StreamError::SerializationError(format!("Serialization failed: {e}")))?;
    if json_bytes.len() > MAX_GRPC_FRAME_BYTES {
        return Err(StreamError::SerializationError(
            "gRPC frame exceeds 16 MiB limit".to_string(),
        ));
    }
    Ok(encode_grpc_frame(&json_bytes))
}

/// Deserializes a message from a gRPC raw frame payload.
pub fn decode_message<T: for<'de> Deserialize<'de>>(payload: &[u8]) -> Result<T> {
    if payload.len() > MAX_GRPC_FRAME_BYTES {
        return Err(StreamError::SerializationError(
            "gRPC frame exceeds 16 MiB limit".to_string(),
        ));
    }
    serde_json::from_slice(payload)
        .map_err(|e| StreamError::SerializationError(format!("Deserialization failed: {e}")))
}
