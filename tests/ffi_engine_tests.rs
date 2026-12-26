// Copyright (c) 2026 the Sarita project authors

//! Integration tests for the C Foreign Function Interface (FFI) ABI.

#![allow(unsafe_code)]

use std::ffi::{CStr, CString, c_char};
use std::ptr;

use sarita_stream::ffi::*;

#[test]
fn test_ffi_lifecycle_and_grl_execution() {
    let grl_script = CString::new(
        r#"
        rule HighTemperatureAlert salience 100 {
            when
                Sensor.temperature > 75.0 && Sensor.alarm_active == false
            then
                Sensor.alarm_active = true;
                Sensor.severity = "CRITICAL";
        }
        "#,
    )
    .expect("valid cstring");

    let kb = sarita_kb_new();
    assert!(!kb.is_null());

    let code = unsafe { sarita_kb_load_grl(kb, grl_script.as_ptr()) };
    assert_eq!(code, SaritaErrorCode::Ok);

    let count = unsafe { sarita_kb_rule_count(kb) };
    assert_eq!(count, 1);

    let ctx = sarita_context_new();
    assert!(!ctx.is_null());

    let sensor_json =
        CString::new(r#"{"temperature": 82.5, "alarm_active": false}"#).expect("valid cstring");
    let sensor_key = CString::new("Sensor").expect("valid cstring");

    let set_code =
        unsafe { sarita_context_set_json(ctx, sensor_key.as_ptr(), sensor_json.as_ptr()) };
    assert_eq!(set_code, SaritaErrorCode::Ok);

    let engine = sarita_engine_new();
    assert!(!engine.is_null());

    let exec_code = unsafe { sarita_engine_execute(engine, kb, ctx) };
    assert_eq!(exec_code, SaritaErrorCode::Ok);

    // Retrieve modified JSON
    let mut out_json = ptr::null_mut();
    let get_code = unsafe { sarita_context_get_json(ctx, sensor_key.as_ptr(), &raw mut out_json) };
    assert_eq!(get_code, SaritaErrorCode::Ok);
    assert!(!out_json.is_null());

    let json_slice = unsafe { CStr::from_ptr(out_json) }
        .to_str()
        .expect("valid utf8");
    let parsed: serde_json::Value = serde_json::from_str(json_slice).expect("valid json");

    assert_eq!(parsed["alarm_active"], true);
    assert_eq!(parsed["severity"], "CRITICAL");

    // Clean up
    unsafe {
        sarita_string_free(out_json);
        sarita_context_free(ctx);
        sarita_kb_free(kb);
        sarita_engine_free(engine);
    }
}

#[test]
fn test_ffi_null_pointer_safety() {
    let dummy_key = CString::new("dummy").expect("valid cstring");

    // Context calls with null ctx
    let set_res = unsafe { sarita_context_set_bool(ptr::null_mut(), dummy_key.as_ptr(), true) };
    assert_eq!(set_res, SaritaErrorCode::ErrNullPtr);

    // Context calls with null key
    let ctx = sarita_context_new();
    let null_key_res = unsafe { sarita_context_set_bool(ctx, ptr::null(), true) };
    assert_eq!(null_key_res, SaritaErrorCode::ErrNullPtr);

    // KB load with null script
    let kb = sarita_kb_new();
    let load_res = unsafe { sarita_kb_load_grl(kb, ptr::null()) };
    assert_eq!(load_res, SaritaErrorCode::ErrNullPtr);

    // Engine execute with nulls
    let engine = sarita_engine_new();
    let exec_res1 = unsafe { sarita_engine_execute(ptr::null_mut(), kb, ctx) };
    assert_eq!(exec_res1, SaritaErrorCode::ErrNullPtr);

    let exec_res2 = unsafe { sarita_engine_execute(engine, ptr::null(), ctx) };
    assert_eq!(exec_res2, SaritaErrorCode::ErrNullPtr);

    let exec_res3 = unsafe { sarita_engine_execute(engine, kb, ptr::null_mut()) };
    assert_eq!(exec_res3, SaritaErrorCode::ErrNullPtr);

    unsafe {
        sarita_context_free(ctx);
        sarita_kb_free(kb);
        sarita_engine_free(engine);
    }
}

#[test]
fn test_ffi_error_message_retrieval() {
    let kb = sarita_kb_new();
    let invalid_script =
        CString::new("rule InvalidRule { when invalid syntax @!# }").expect("valid cstring");

    let code = unsafe { sarita_kb_load_grl(kb, invalid_script.as_ptr()) };
    assert_ne!(code, SaritaErrorCode::Ok);

    let mut err_buf: [c_char; 512] = [0; 512];
    let written = unsafe { sarita_last_error_message(err_buf.as_mut_ptr(), err_buf.len()) };
    assert!(written > 0);

    let err_str = unsafe { CStr::from_ptr(err_buf.as_ptr()) }
        .to_str()
        .expect("valid utf8");
    assert!(err_str.contains("GRL"));

    // Clear error
    sarita_clear_error();
    let written_after = unsafe { sarita_last_error_message(err_buf.as_mut_ptr(), err_buf.len()) };
    assert_eq!(written_after, 0);

    unsafe { sarita_kb_free(kb) };
}

#[test]
fn test_ffi_primitives_roundtrip() {
    let ctx = sarita_context_new();

    let key_bool = CString::new("flag").expect("valid cstring");
    let key_int = CString::new("count").expect("valid cstring");
    let key_real = CString::new("ratio").expect("valid cstring");
    let key_str = CString::new("title").expect("valid cstring");
    let val_str = CString::new("Project Sarita").expect("valid cstring");

    unsafe {
        assert_eq!(
            sarita_context_set_bool(ctx, key_bool.as_ptr(), true),
            SaritaErrorCode::Ok
        );
        assert_eq!(
            sarita_context_set_int(ctx, key_int.as_ptr(), 12345),
            SaritaErrorCode::Ok
        );
        assert_eq!(
            sarita_context_set_real(ctx, key_real.as_ptr(), 99.75),
            SaritaErrorCode::Ok
        );
        assert_eq!(
            sarita_context_set_string(ctx, key_str.as_ptr(), val_str.as_ptr()),
            SaritaErrorCode::Ok
        );

        let mut out_bool = false;
        assert_eq!(
            sarita_context_get_bool(ctx, key_bool.as_ptr(), &raw mut out_bool),
            SaritaErrorCode::Ok
        );
        assert!(out_bool);

        let mut out_int = 0i64;
        assert_eq!(
            sarita_context_get_int(ctx, key_int.as_ptr(), &raw mut out_int),
            SaritaErrorCode::Ok
        );
        assert_eq!(out_int, 12345);

        let mut out_real = 0.0f64;
        assert_eq!(
            sarita_context_get_real(ctx, key_real.as_ptr(), &raw mut out_real),
            SaritaErrorCode::Ok
        );
        assert!((out_real - 99.75).abs() < 1e-6);

        let mut out_str_ptr = ptr::null_mut();
        assert_eq!(
            sarita_context_get_string(ctx, key_str.as_ptr(), &raw mut out_str_ptr),
            SaritaErrorCode::Ok
        );
        assert!(!out_str_ptr.is_null());
        let read_str = CStr::from_ptr(out_str_ptr).to_str().expect("valid utf8");
        assert_eq!(read_str, "Project Sarita");
        sarita_string_free(out_str_ptr);

        // Missing key returns ErrNotFound
        let missing_key = CString::new("non_existent").expect("valid cstring");
        assert_eq!(
            sarita_context_get_bool(ctx, missing_key.as_ptr(), &raw mut out_bool),
            SaritaErrorCode::ErrNotFound
        );

        sarita_context_free(ctx);
    }
}
