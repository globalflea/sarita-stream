// Copyright (c) 2026 the Sarita project authors

//! Thread-local error reporting and panic-catch helpers for the C FFI ABI.

#![allow(unsafe_code)]

use std::cell::RefCell;
use std::os::raw::c_char;
use std::panic::{AssertUnwindSafe, catch_unwind};

use super::types::SaritaErrorCode;

thread_local! {
    static LAST_ERROR: RefCell<String> = const { RefCell::new(String::new()) };
}

/// Sets the thread-local error message for the calling thread.
pub(crate) fn set_last_error(msg: &str) {
    LAST_ERROR.with(|err| {
        *err.borrow_mut() = msg.to_string();
    });
}

/// Executes a closure safely behind a panic-barrier, catching any unwinding panics.
pub(crate) fn catch_ffi_panic<F, T>(
    default_err: SaritaErrorCode,
    f: F,
) -> Result<T, SaritaErrorCode>
where
    F: FnOnce() -> Result<T, SaritaErrorCode>,
{
    match catch_unwind(AssertUnwindSafe(f)) {
        Ok(res) => res,
        Err(payload) => {
            let msg = if let Some(s) = payload.downcast_ref::<&str>() {
                (*s).to_string()
            } else if let Some(s) = payload.downcast_ref::<String>() {
                s.clone()
            } else {
                "Unknown panic in Sarita Stream FFI".to_string()
            };
            set_last_error(&format!("Rust panic: {msg}"));
            Err(default_err)
        }
    }
}

/// Copies the most recent error message into the caller's buffer.
///
/// Returns the number of bytes written (including null terminator), or 0 if no error.
///
/// # Safety
/// The caller must ensure `buf` points to a writable buffer of at least `max_len` bytes.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sarita_last_error_message(buf: *mut c_char, max_len: usize) -> usize {
    catch_ffi_panic(SaritaErrorCode::ErrPanic, || {
        if buf.is_null() || max_len == 0 {
            return Ok(0);
        }

        Ok(LAST_ERROR.with(|err| {
            let msg = err.borrow();
            if msg.is_empty() {
                return 0;
            }

            let bytes = msg.as_bytes();
            let copy_len = bytes.len().min(max_len - 1);

            // SAFETY: `buf` is verified non-null and `copy_len` is guaranteed < `max_len`.
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr().cast::<c_char>(), buf, copy_len);
                *buf.add(copy_len) = 0; // Null terminator
            }
            copy_len + 1
        }))
    })
    .unwrap_or(0)
}

/// Clears the thread-local error message for the calling thread.
#[unsafe(no_mangle)]
pub extern "C" fn sarita_clear_error() {
    let _ = catch_ffi_panic(SaritaErrorCode::ErrPanic, || {
        LAST_ERROR.with(|err| {
            err.borrow_mut().clear();
        });
        Ok(())
    });
}
