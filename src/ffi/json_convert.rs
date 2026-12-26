// Copyright (c) 2026 the Sarita project authors

//! JSON serialization and deserialization helpers for FFI context operations.

use std::collections::HashMap;

use crate::model::FactValue;

/// Converts a [`serde_json::Value`] into a [`FactValue`].
pub(crate) fn json_to_fact(val: &serde_json::Value) -> FactValue {
    match val {
        serde_json::Value::Null => FactValue::Null,
        serde_json::Value::Bool(b) => FactValue::Boolean(*b),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                FactValue::Integer(i)
            } else if let Some(f) = n.as_f64() {
                FactValue::Real(f)
            } else {
                FactValue::Null
            }
        }
        serde_json::Value::String(s) => FactValue::String(s.clone()),
        serde_json::Value::Array(arr) => FactValue::Array(arr.iter().map(json_to_fact).collect()),
        serde_json::Value::Object(map) => {
            let mut h = HashMap::new();
            for (k, v) in map {
                h.insert(k.clone(), json_to_fact(v));
            }
            FactValue::Object(h)
        }
    }
}

/// Converts a [`FactValue`] into a [`serde_json::Value`].
pub(crate) fn fact_to_json(val: &FactValue) -> serde_json::Value {
    match val {
        FactValue::Null => serde_json::Value::Null,
        FactValue::Boolean(b) => serde_json::Value::Bool(*b),
        FactValue::Integer(i) => serde_json::json!(*i),
        FactValue::Real(r) => serde_json::json!(*r),
        FactValue::String(s) => serde_json::Value::String(s.clone()),
        FactValue::Date(ms) => serde_json::json!(*ms),
        FactValue::Array(arr) => serde_json::Value::Array(arr.iter().map(fact_to_json).collect()),
        FactValue::Object(map) => {
            let mut obj = serde_json::Map::new();
            for (k, v) in map {
                obj.insert(k.clone(), fact_to_json(v));
            }
            serde_json::Value::Object(obj)
        }
    }
}
