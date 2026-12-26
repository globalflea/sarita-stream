// Copyright (c) 2026 the Sarita project authors

//! High-performance C Foreign Function Interface (FFI) and language bindings.
//!
//! Exposes a stable C ABI (`extern "C"`) with opaque handles, panic isolation,
//! thread-local error messaging, and full memory ownership semantics.

pub mod context;
pub mod engine;
pub mod error;
pub(crate) mod json_convert;
pub mod kb;
pub mod types;

pub use context::*;
pub use engine::*;
pub use error::*;
pub use kb::*;
pub use types::*;
