// Copyright (c) 2026 the Sarita project authors

//! JSON functions (`ToJSON`, `ParseJSON`, `MergeJSON`) for GRL expressions.

use std::collections::HashMap;

use serde_json::{Map, Number, Value};

use crate::error::Result;
use crate::functions::args::{BuiltinEntry, invalid, require, text};
use crate::functions::date;
use crate::model::fact_value::FactValue;

/// JSON built-ins by GRL name.
pub(crate) const FUNCTIONS: &[BuiltinEntry] = &[
    ("ToJSON", to_json),
    ("ParseJSON", parse_json),
    ("MergeJSON", merge_json),
];

/// `ToJSON(value, [pretty])`: compact JSON with object keys sorted (pretty-printed when `pretty` is true).
///
/// Unlike Swift, strings are escaped, keys are always sorted (Swift sorts only when pretty-printing), and a
/// NaN or infinite number is an error (Swift writes `nan` at top level and crashes in `JSONSerialization`
/// inside a collection). Dates become ISO 8601 strings in UTC, as in Swift.
fn to_json(args: &[FactValue]) -> Result<FactValue> {
    let value = args.first().ok_or_else(|| {
        invalid(
            "ToJSON",
            "requires at least 1 argument: ToJSON(value, [prettyPrint])",
        )
    })?;
    let json = to_value(value)?;
    let pretty = args.get(1).and_then(FactValue::as_bool).unwrap_or(false);
    let out = if pretty {
        serde_json::to_string_pretty(&json)
    } else {
        serde_json::to_string(&json)
    };
    out.map(FactValue::String).map_err(|e| invalid("ToJSON", e))
}

fn to_value(value: &FactValue) -> Result<Value> {
    Ok(match value {
        FactValue::Null => Value::Null,
        FactValue::Boolean(b) => Value::Bool(*b),
        FactValue::Integer(i) => Value::Number((*i).into()),
        FactValue::Real(r) => Value::Number(
            Number::from_f64(*r)
                .ok_or_else(|| invalid("ToJSON", format!("{r} has no JSON representation")))?,
        ),
        FactValue::String(s) => Value::String(s.clone()),
        FactValue::Date(ms) => Value::String(date::iso8601(*ms)?),
        FactValue::Array(items) => Value::Array(items.iter().map(to_value).collect::<Result<_>>()?),
        FactValue::Object(map) => Value::Object(
            map.iter()
                .map(|(k, v)| Ok((k.clone(), to_value(v)?)))
                .collect::<Result<Map<_, _>>>()?,
        ),
    })
}

/// `ParseJSON(text)`: any JSON value (fragments allowed). Invalid JSON is an error; nesting is limited to
/// `serde_json`'s 128 levels. Integers beyond `i64` become reals.
fn parse_json(args: &[FactValue]) -> Result<FactValue> {
    let s = text(args, 0, "ParseJSON")?;
    let json: Value =
        serde_json::from_str(s).map_err(|e| invalid("ParseJSON", format!("invalid JSON: {e}")))?;
    Ok(from_value(json))
}

fn from_value(json: Value) -> FactValue {
    match json {
        Value::Null => FactValue::Null,
        Value::Bool(b) => FactValue::Boolean(b),
        Value::Number(n) => n
            .as_i64()
            .map(FactValue::Integer)
            .or_else(|| n.as_f64().map(FactValue::Real))
            .unwrap_or(FactValue::Null),
        Value::String(s) => FactValue::String(s),
        Value::Array(items) => FactValue::Array(items.into_iter().map(from_value).collect()),
        Value::Object(map) => FactValue::Object(
            map.into_iter()
                .map(|(k, v)| (k, from_value(v)))
                .collect::<HashMap<_, _>>(),
        ),
    }
}

/// `MergeJSON(target, source)`: a shallow merge, the source's keys replacing the target's.
fn merge_json(args: &[FactValue]) -> Result<FactValue> {
    require(
        args,
        2,
        "MergeJSON",
        "2 object arguments: MergeJSON(target, source)",
    )?;
    let (FactValue::Object(target), FactValue::Object(source)) = (&args[0], &args[1]) else {
        return Err(invalid("MergeJSON", "both arguments must be objects"));
    };
    let mut merged = target.clone();
    merged.extend(source.iter().map(|(k, v)| (k.clone(), v.clone())));
    Ok(FactValue::Object(merged))
}
