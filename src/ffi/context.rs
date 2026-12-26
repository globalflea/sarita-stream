// Copyright (c) 2026 the Sarita project authors

//! Working memory `DataContext` operations and fact conversion across the C FFI boundary.

#![allow(unsafe_code)]

use std::ffi::CString;
use std::os::raw::c_char;

use super::error::{catch_ffi_panic, set_last_error};
use super::json_convert::{fact_to_json, json_to_fact};
use super::types::{SaritaContext, SaritaErrorCode, c_str_to_str};
use crate::model::{DataContext, FactValue};

unsafe fn insert_context_value<V: Into<FactValue>>(
    ctx: *mut SaritaContext,
    key: *const c_char,
    val: V,
) -> SaritaErrorCode {
    let res = catch_ffi_panic(SaritaErrorCode::ErrPanic, || {
        if ctx.is_null() {
            set_last_error("Null context pointer");
            return Err(SaritaErrorCode::ErrNullPtr);
        }
        // SAFETY: `key` is checked for null and UTF-8 validity by `c_str_to_str`.
        let k = unsafe { c_str_to_str(key) }?;
        // SAFETY: `ctx` is verified non-null and points to a valid `SaritaContext`.
        unsafe { (*ctx).0.insert(k, val) };
        Ok(())
    });
    res.err().unwrap_or(SaritaErrorCode::Ok)
}

unsafe fn read_context_scalar<T, F>(
    ctx: *const SaritaContext,
    key: *const c_char,
    out_val: *mut T,
    extract: F,
) -> SaritaErrorCode
where
    F: FnOnce(&FactValue) -> Option<T>,
{
    let res = catch_ffi_panic(SaritaErrorCode::ErrPanic, || {
        if ctx.is_null() || out_val.is_null() {
            return Err(SaritaErrorCode::ErrNullPtr);
        }
        // SAFETY: `key` is checked for null and UTF-8 validity by `c_str_to_str`.
        let k = unsafe { c_str_to_str(key) }?;
        // SAFETY: `ctx` is verified non-null and points to a valid `SaritaContext`.
        let fact = unsafe { (*ctx).0.get(k) }.ok_or(SaritaErrorCode::ErrNotFound)?;
        let val = extract(fact).ok_or(SaritaErrorCode::ErrNotFound)?;
        // SAFETY: `out_val` is verified non-null and writable.
        unsafe { *out_val = val };
        Ok(())
    });
    res.err().unwrap_or(SaritaErrorCode::Ok)
}

/// Creates a new, empty [`SaritaContext`] instance.
#[unsafe(no_mangle)]
pub extern "C" fn sarita_context_new() -> *mut SaritaContext {
    catch_ffi_panic(SaritaErrorCode::ErrPanic, || {
        Ok(Box::into_raw(Box::new(SaritaContext(DataContext::new()))))
    })
    .unwrap_or(std::ptr::null_mut())
}

/// Destroys a [`SaritaContext`] previously allocated by [`sarita_context_new`].
///
/// # Safety
/// `ctx` must either be null or a valid pointer returned by [`sarita_context_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sarita_context_free(ctx: *mut SaritaContext) {
    let _ = catch_ffi_panic(SaritaErrorCode::ErrPanic, || {
        if !ctx.is_null() {
            // SAFETY: `ctx` is confirmed non-null and was created via `Box::into_raw`.
            unsafe { drop(Box::from_raw(ctx)) };
        }
        Ok(())
    });
}

/// Frees an owned C string allocated and returned by Sarita FFI functions.
///
/// # Safety
/// `ptr` must either be null or an owned C string returned by [`sarita_context_get_string`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sarita_string_free(ptr: *mut c_char) {
    let _ = catch_ffi_panic(SaritaErrorCode::ErrPanic, || {
        if !ptr.is_null() {
            // SAFETY: `ptr` is confirmed non-null and was allocated via `CString::into_raw`.
            unsafe { drop(CString::from_raw(ptr)) };
        }
        Ok(())
    });
}

/// Inserts a boolean fact into the data context.
///
/// # Safety
/// `ctx` and `key` must be valid, non-null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sarita_context_set_bool(
    ctx: *mut SaritaContext,
    key: *const c_char,
    val: bool,
) -> SaritaErrorCode {
    // SAFETY: Caller guarantees `ctx` and `key` validity; checked inside `insert_context_value`.
    unsafe { insert_context_value(ctx, key, val) }
}

/// Inserts a 64-bit signed integer fact into the data context.
///
/// # Safety
/// `ctx` and `key` must be valid, non-null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sarita_context_set_int(
    ctx: *mut SaritaContext,
    key: *const c_char,
    val: i64,
) -> SaritaErrorCode {
    // SAFETY: Caller guarantees `ctx` and `key` validity; checked inside `insert_context_value`.
    unsafe { insert_context_value(ctx, key, val) }
}

/// Inserts a 64-bit floating point fact into the data context.
///
/// # Safety
/// `ctx` and `key` must be valid, non-null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sarita_context_set_real(
    ctx: *mut SaritaContext,
    key: *const c_char,
    val: f64,
) -> SaritaErrorCode {
    // SAFETY: Caller guarantees `ctx` and `key` validity; checked inside `insert_context_value`.
    unsafe { insert_context_value(ctx, key, val) }
}

/// Inserts a string fact into the data context.
///
/// # Safety
/// `ctx`, `key`, and `val` must be valid, non-null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sarita_context_set_string(
    ctx: *mut SaritaContext,
    key: *const c_char,
    val: *const c_char,
) -> SaritaErrorCode {
    let res = catch_ffi_panic(SaritaErrorCode::ErrPanic, || {
        if ctx.is_null() {
            set_last_error("Null context pointer");
            return Err(SaritaErrorCode::ErrNullPtr);
        }
        // SAFETY: `key` is checked for null and UTF-8 validity by `c_str_to_str`.
        let k = unsafe { c_str_to_str(key) }?;
        // SAFETY: `val` is checked for null and UTF-8 validity by `c_str_to_str`.
        let v = unsafe { c_str_to_str(val) }?;
        // SAFETY: `ctx` is verified non-null and points to a valid `SaritaContext`.
        unsafe { (*ctx).0.insert(k, v) };
        Ok(())
    });
    res.err().unwrap_or(SaritaErrorCode::Ok)
}

/// Inserts a JSON-encoded fact (object, array, etc.) into the data context.
///
/// # Safety
/// `ctx`, `key`, and `json_str` must be valid, non-null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sarita_context_set_json(
    ctx: *mut SaritaContext,
    key: *const c_char,
    json_str: *const c_char,
) -> SaritaErrorCode {
    let res = catch_ffi_panic(SaritaErrorCode::ErrPanic, || {
        if ctx.is_null() {
            set_last_error("Null context pointer");
            return Err(SaritaErrorCode::ErrNullPtr);
        }
        // SAFETY: `key` is checked for null and UTF-8 validity by `c_str_to_str`.
        let k = unsafe { c_str_to_str(key) }?;
        // SAFETY: `json_str` is checked for null and UTF-8 validity by `c_str_to_str`.
        let j = unsafe { c_str_to_str(json_str) }?;

        let json_val: serde_json::Value = serde_json::from_str(j).map_err(|e| {
            set_last_error(&format!("Invalid JSON: {e}"));
            SaritaErrorCode::ErrParse
        })?;

        let fact_val = json_to_fact(&json_val);
        // SAFETY: `ctx` is verified non-null and points to a valid `SaritaContext`.
        unsafe { (*ctx).0.insert(k, fact_val) };
        Ok(())
    });
    res.err().unwrap_or(SaritaErrorCode::Ok)
}

/// Retrieves a boolean fact from the data context.
///
/// # Safety
/// `ctx`, `key`, and `out_val` must be valid, non-null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sarita_context_get_bool(
    ctx: *const SaritaContext,
    key: *const c_char,
    out_val: *mut bool,
) -> SaritaErrorCode {
    // SAFETY: Caller guarantees pointer validity; verified inside `read_context_scalar`.
    unsafe { read_context_scalar(ctx, key, out_val, FactValue::as_bool) }
}

/// Retrieves a 64-bit integer fact from the data context.
///
/// # Safety
/// `ctx`, `key`, and `out_val` must be valid, non-null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sarita_context_get_int(
    ctx: *const SaritaContext,
    key: *const c_char,
    out_val: *mut i64,
) -> SaritaErrorCode {
    // SAFETY: Caller guarantees pointer validity; verified inside `read_context_scalar`.
    unsafe { read_context_scalar(ctx, key, out_val, FactValue::as_i64) }
}

/// Retrieves a 64-bit floating point fact from the data context.
///
/// # Safety
/// `ctx`, `key`, and `out_val` must be valid, non-null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sarita_context_get_real(
    ctx: *const SaritaContext,
    key: *const c_char,
    out_val: *mut f64,
) -> SaritaErrorCode {
    // SAFETY: Caller guarantees pointer validity; verified inside `read_context_scalar`.
    unsafe { read_context_scalar(ctx, key, out_val, FactValue::as_f64) }
}

/// Retrieves a string fact, allocating a new C string that must be freed via [`sarita_string_free`].
///
/// # Safety
/// `ctx`, `key`, and `out_str` must be valid, non-null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sarita_context_get_string(
    ctx: *const SaritaContext,
    key: *const c_char,
    out_str: *mut *mut c_char,
) -> SaritaErrorCode {
    let res = catch_ffi_panic(SaritaErrorCode::ErrPanic, || {
        if ctx.is_null() || out_str.is_null() {
            return Err(SaritaErrorCode::ErrNullPtr);
        }
        // SAFETY: `key` is checked for null and UTF-8 validity by `c_str_to_str`.
        let k = unsafe { c_str_to_str(key) }?;
        // SAFETY: `ctx` is verified non-null and points to a valid `SaritaContext`.
        let fact = unsafe { (*ctx).0.get(k) }.ok_or(SaritaErrorCode::ErrNotFound)?;
        let s = fact.as_str().ok_or(SaritaErrorCode::ErrNotFound)?;

        let c_string = CString::new(s).map_err(|_| SaritaErrorCode::ErrInvalidUtf8)?;
        // SAFETY: `out_str` is verified non-null and writable.
        unsafe { *out_str = c_string.into_raw() };
        Ok(())
    });
    res.err().unwrap_or(SaritaErrorCode::Ok)
}

/// Retrieves a fact serialized as a JSON string, allocated via [`CString::into_raw`].
///
/// Must be freed via [`sarita_string_free`].
///
/// # Safety
/// `ctx`, `key`, and `out_json` must be valid, non-null pointers.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sarita_context_get_json(
    ctx: *const SaritaContext,
    key: *const c_char,
    out_json: *mut *mut c_char,
) -> SaritaErrorCode {
    let res = catch_ffi_panic(SaritaErrorCode::ErrPanic, || {
        if ctx.is_null() || out_json.is_null() {
            return Err(SaritaErrorCode::ErrNullPtr);
        }
        // SAFETY: `key` is checked for null and UTF-8 validity by `c_str_to_str`.
        let k = unsafe { c_str_to_str(key) }?;
        // SAFETY: `ctx` is verified non-null and points to a valid `SaritaContext`.
        let fact = unsafe { (*ctx).0.get(k) }.ok_or(SaritaErrorCode::ErrNotFound)?;
        let json_val = fact_to_json(fact);
        let json_str = serde_json::to_string(&json_val).map_err(|_| SaritaErrorCode::ErrParse)?;

        let c_string = CString::new(json_str).map_err(|_| SaritaErrorCode::ErrInvalidUtf8)?;
        // SAFETY: `out_json` is verified non-null and writable.
        unsafe { *out_json = c_string.into_raw() };
        Ok(())
    });
    res.err().unwrap_or(SaritaErrorCode::Ok)
}
