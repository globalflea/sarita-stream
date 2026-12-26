// Copyright (c) 2026 the Sarita project authors

//! Opaque type declarations and error code definitions for the C FFI ABI.

#![allow(unsafe_code)]

use std::ffi::CStr;
use std::os::raw::c_char;

use crate::engine::{KnowledgeBase, RuleEngine};
use crate::model::DataContext;

/// Opaque handle to a compiled [`RuleEngine`] instance.
pub struct SaritaEngine(pub(crate) RuleEngine);

/// Opaque handle to a compiled [`KnowledgeBase`] ruleset catalog.
pub struct SaritaKnowledgeBase(pub(crate) KnowledgeBase);

/// Opaque handle to a working memory [`DataContext`].
pub struct SaritaContext(pub(crate) DataContext);

/// Standard C-compatible status codes returned by Sarita FFI functions.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaritaErrorCode {
    /// Operation succeeded without error.
    Ok = 0,
    /// An unexpected null pointer was passed for a mandatory argument.
    ErrNullPtr = 1,
    /// A passed C string did not contain valid UTF-8 sequences.
    ErrInvalidUtf8 = 2,
    /// Failed to parse a GRL rule script or JSON document.
    ErrParse = 3,
    /// Rule evaluation or cycle inference failed.
    ErrExecution = 4,
    /// The requested fact key was not found in the context.
    ErrNotFound = 5,
    /// A panic was safely intercepted at the ABI boundary.
    ErrPanic = 6,
}

/// Safely borrows a C string as a Rust string slice.
///
/// # Safety
/// The caller must ensure `ptr` points to a valid null-terminated C string.
pub(crate) unsafe fn c_str_to_str<'a>(ptr: *const c_char) -> Result<&'a str, SaritaErrorCode> {
    if ptr.is_null() {
        return Err(SaritaErrorCode::ErrNullPtr);
    }
    // SAFETY: The caller guarantees `ptr` is non-null and null-terminated.
    unsafe { CStr::from_ptr(ptr) }
        .to_str()
        .map_err(|_| SaritaErrorCode::ErrInvalidUtf8)
}
