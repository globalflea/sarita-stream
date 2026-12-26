// Copyright (c) 2026 the Sarita project authors

//! Bidirectional conversion utilities between Serde JSON values and working memory facts.

#![allow(clippy::implicit_hasher)]

use std::collections::HashMap;

use crate::model::{DataContext, FactValue};

/// Converts a [`serde_json::Value`] into the engine's internal [`FactValue`].
#[must_use]
pub fn json_to_fact_value(value: &serde_json::Value) -> FactValue {
    match value {
        serde_json::Value::Null => FactValue::Null,
        serde_json::Value::Bool(b) => FactValue::Boolean(*b),
        serde_json::Value::Number(num) => {
            if let Some(i) = num.as_i64() {
                FactValue::Integer(i)
            } else if let Some(u) = num.as_u64() {
                FactValue::Integer(i64::try_from(u).unwrap_or(i64::MAX))
            } else if let Some(f) = num.as_f64() {
                FactValue::Real(f)
            } else {
                FactValue::Null
            }
        }
        serde_json::Value::String(s) => FactValue::String(s.clone()),
        serde_json::Value::Array(arr) => {
            FactValue::Array(arr.iter().map(json_to_fact_value).collect())
        }
        serde_json::Value::Object(map) => {
            let mut dict = HashMap::new();
            for (k, v) in map {
                dict.insert(k.clone(), json_to_fact_value(v));
            }
            FactValue::Object(dict)
        }
    }
}

/// Converts an internal [`FactValue`] into a [`serde_json::Value`].
#[must_use]
pub fn fact_value_to_json(value: &FactValue) -> serde_json::Value {
    match value {
        FactValue::Null => serde_json::Value::Null,
        FactValue::Boolean(b) => serde_json::Value::Bool(*b),
        FactValue::Integer(i) => serde_json::Value::Number((*i).into()),
        FactValue::Real(r) => {
            if let Some(num) = serde_json::Number::from_f64(*r) {
                serde_json::Value::Number(num)
            } else {
                serde_json::Value::Null
            }
        }
        FactValue::String(s) => serde_json::Value::String(s.clone()),
        FactValue::Date(ms) => serde_json::Value::Number((*ms).into()),
        FactValue::Array(arr) => {
            serde_json::Value::Array(arr.iter().map(fact_value_to_json).collect())
        }
        FactValue::Object(map) => {
            let mut obj = serde_json::Map::new();
            for (k, v) in map {
                obj.insert(k.clone(), fact_value_to_json(v));
            }
            serde_json::Value::Object(obj)
        }
    }
}

/// Converts a map of JSON key-values to internal [`FactValue`]s.
#[must_use]
pub fn json_map_to_facts(map: &HashMap<String, serde_json::Value>) -> HashMap<String, FactValue> {
    map.iter()
        .map(|(k, v)| (k.clone(), json_to_fact_value(v)))
        .collect()
}

/// Converts internal working memory facts to a map of JSON values.
#[must_use]
pub fn facts_to_json_map(facts: &HashMap<String, FactValue>) -> HashMap<String, serde_json::Value> {
    facts
        .iter()
        .map(|(k, v)| (k.clone(), fact_value_to_json(v)))
        .collect()
}

/// Populates a [`DataContext`] with a map of JSON fact values.
pub fn apply_json_facts_to_context(
    facts: &HashMap<String, serde_json::Value>,
    context: &mut DataContext,
) {
    for (k, v) in facts {
        context.insert(k, json_to_fact_value(v));
    }
}

/// Extracts all top-level facts from a [`DataContext`] into a JSON map.
#[must_use]
pub fn extract_facts_from_context(context: &DataContext) -> HashMap<String, serde_json::Value> {
    let mut map = HashMap::new();
    for (k, v) in context.all_facts() {
        map.insert(k, fact_value_to_json(&v));
    }
    map
}
