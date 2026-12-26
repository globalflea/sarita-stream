// Copyright (c) 2026 the Sarita project authors

//! Knowledge Base lifecycle and GRL script loading across the C FFI boundary.

#![allow(unsafe_code)]

use std::os::raw::c_char;

use super::error::{catch_ffi_panic, set_last_error};
use super::types::{SaritaErrorCode, SaritaKnowledgeBase, c_str_to_str};
use crate::engine::KnowledgeBase;
use crate::parser::GRLParser;

/// Creates a new, empty [`SaritaKnowledgeBase`] instance.
///
/// Returns an opaque pointer that must eventually be freed with [`sarita_kb_free`].
#[unsafe(no_mangle)]
pub extern "C" fn sarita_kb_new() -> *mut SaritaKnowledgeBase {
    catch_ffi_panic(SaritaErrorCode::ErrPanic, || {
        Ok(Box::into_raw(Box::new(SaritaKnowledgeBase(
            KnowledgeBase::new(),
        ))))
    })
    .unwrap_or(std::ptr::null_mut())
}

/// Destroys a [`SaritaKnowledgeBase`] previously allocated by [`sarita_kb_new`].
///
/// # Safety
/// `kb` must either be null or a valid pointer returned by [`sarita_kb_new`].
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sarita_kb_free(kb: *mut SaritaKnowledgeBase) {
    let _ = catch_ffi_panic(SaritaErrorCode::ErrPanic, || {
        if !kb.is_null() {
            // SAFETY: `kb` is confirmed non-null and was created via `Box::into_raw`.
            unsafe { drop(Box::from_raw(kb)) };
        }
        Ok(())
    });
}

/// Parses and compiles a GRL script into the specified [`SaritaKnowledgeBase`].
///
/// Returns [`SaritaErrorCode::Ok`] on success, or an error code on failure.
///
/// # Safety
/// `kb` must be a valid pointer to [`SaritaKnowledgeBase`].
/// `script` must point to a valid null-terminated UTF-8 string.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sarita_kb_load_grl(
    kb: *mut SaritaKnowledgeBase,
    script: *const c_char,
) -> SaritaErrorCode {
    let res = catch_ffi_panic(SaritaErrorCode::ErrPanic, || {
        if kb.is_null() {
            set_last_error("Null KnowledgeBase pointer provided");
            return Err(SaritaErrorCode::ErrNullPtr);
        }

        // SAFETY: `script` is checked for validity by `c_str_to_str`.
        let script_str = unsafe { c_str_to_str(script) }?;

        let mut parser = match GRLParser::from_script(script_str) {
            Ok(p) => p,
            Err(e) => {
                set_last_error(&format!("GRL lexer error: {e}"));
                return Err(SaritaErrorCode::ErrParse);
            }
        };

        let rules = match parser.parse_rules() {
            Ok(r) => r,
            Err(e) => {
                set_last_error(&format!("GRL parser error: {e}"));
                return Err(SaritaErrorCode::ErrParse);
            }
        };

        // SAFETY: `kb` is verified non-null above.
        let kb_ref = unsafe { &mut *kb };
        for rule in rules {
            kb_ref.0.add_rule(rule);
        }

        Ok(())
    });

    res.err().unwrap_or(SaritaErrorCode::Ok)
}

/// Returns the total number of rules currently loaded in the knowledge base.
///
/// # Safety
/// `kb` must be a valid pointer to [`SaritaKnowledgeBase`] or null (returns 0).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn sarita_kb_rule_count(kb: *const SaritaKnowledgeBase) -> usize {
    catch_ffi_panic(SaritaErrorCode::ErrPanic, || {
        if kb.is_null() {
            return Ok(0);
        }
        // SAFETY: `kb` is verified non-null.
        Ok(unsafe { (&*kb).0.rule_count() })
    })
    .unwrap_or(0)
}
