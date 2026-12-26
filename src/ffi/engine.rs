// Copyright (c) 2026 the Sarita project authors

//! `RuleEngine` lifecycle and inference execution across the C FFI boundary.

#![allow(unsafe_code)]

use super::error::{catch_ffi_panic, set_last_error};
use super::types::{SaritaContext, SaritaEngine, SaritaErrorCode, SaritaKnowledgeBase};
use crate::engine::RuleEngine;

/// Creates a new [`SaritaEngine`] instance.
///
/// Must eventually be freed with [`sarita_engine_free`].
#[unsafe(no_mangle)]
pub extern "C" fn sarita_engine_new() -> *mut SaritaEngine {
    catch_ffi_panic(SaritaErrorCode::ErrPanic, || {
        Ok(Box::into_raw(Box::new(SaritaEngine(RuleEngine::new()))))
    })
    .unwrap_or(std::ptr::null_mut())
}

/// Creates a new [`SaritaEngine`] with a specified maximum inference cycle limit.
#[unsafe(no_mangle)]
pub extern "C" fn sarita_engine_new_with_max_cycles(max_cycles: u64) -> *mut SaritaEngine {
    catch_ffi_panic(SaritaErrorCode::ErrPanic, || {
        #[allow(clippy::cast_possible_truncation)]
        let cycles = usize::try_from(max_cycles).unwrap_or(usize::MAX);
        Ok(Box::into_raw(Box::new(SaritaEngine(
            RuleEngine::new().with_max_cycles(cycles),
        ))))
    })
    .unwrap_or(std::ptr::null_mut())
}

/// Destroys a [`SaritaEngine`] previously allocated by [`sarita_engine_new`].
///
/// # Safety
/// `engine` must either be null or a valid pointer returned by [`sarita_engine_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sarita_engine_free(engine: *mut SaritaEngine) {
    let _ = catch_ffi_panic(SaritaErrorCode::ErrPanic, || {
        if !engine.is_null() {
            // SAFETY: `engine` is confirmed non-null and was created via `Box::into_raw`.
            unsafe { drop(Box::from_raw(engine)) };
        }
        Ok(())
    });
}

/// Executes forward-chaining inference on `ctx` using the compiled rules in `kb`.
///
/// Returns [`SaritaErrorCode::Ok`] on success, or an error code on failure.
///
/// # Safety
/// All pointers (`engine`, `kb`, `ctx`) must be valid and non-null.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sarita_engine_execute(
    engine: *mut SaritaEngine,
    kb: *const SaritaKnowledgeBase,
    ctx: *mut SaritaContext,
) -> SaritaErrorCode {
    let res = catch_ffi_panic(SaritaErrorCode::ErrPanic, || {
        if engine.is_null() || kb.is_null() || ctx.is_null() {
            set_last_error("Null engine, kb, or context pointer provided");
            return Err(SaritaErrorCode::ErrNullPtr);
        }

        // SAFETY: `engine` is verified non-null above and points to a valid `SaritaEngine`.
        let engine_ref = unsafe { &mut (*engine).0 };
        // SAFETY: `kb` is verified non-null above and points to a valid `SaritaKnowledgeBase`.
        let kb_ref = unsafe { &(*kb).0 };
        // SAFETY: `ctx` is verified non-null above and points to a valid `SaritaContext`.
        let ctx_ref = unsafe { &mut (*ctx).0 };

        match engine_ref.execute(kb_ref, ctx_ref) {
            Ok(_) => Ok(()),
            Err(e) => {
                set_last_error(&format!("Engine execution error: {e}"));
                Err(SaritaErrorCode::ErrExecution)
            }
        }
    });

    res.err().unwrap_or(SaritaErrorCode::Ok)
}
