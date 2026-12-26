// Copyright (c) 2026 the Sarita project authors

//! Protobuf fact value encoding and bidirectional model conversions.

#![allow(
    clippy::implicit_hasher,
    clippy::must_use_candidate,
    clippy::doc_markdown
)]

use crate::model::fact_value::FactValue;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Wire representation of a single typed fact value of the service `sarita.stream.RuleEngineService`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FactValueProto {
    /// 64-bit signed integer.
    IntVal(i64),
    /// 64-bit IEEE 754 floating point number.
    RealVal(f64),
    /// UTF-8 string value.
    StringVal(String),
    /// Boolean flag.
    BoolVal(bool),
    /// Timestamp milliseconds since UNIX epoch.
    DateMillis(i64),
    /// Homogeneous or heterogeneous array of fact values.
    ListVal(Vec<FactValueProto>),
    /// Nested key-value map of properties.
    MapVal(HashMap<String, FactValueProto>),
    /// Explicit null/nil value.
    NullVal,
}

impl From<&FactValue> for FactValueProto {
    fn from(val: &FactValue) -> Self {
        match val {
            FactValue::Integer(i) => Self::IntVal(*i),
            FactValue::Real(r) => Self::RealVal(*r),
            FactValue::String(s) => Self::StringVal(s.clone()),
            FactValue::Boolean(b) => Self::BoolVal(*b),
            FactValue::Date(d) => Self::DateMillis(*d),
            FactValue::Array(arr) => Self::ListVal(arr.iter().map(Into::into).collect()),
            FactValue::Object(obj) => {
                let map = obj.iter().map(|(k, v)| (k.clone(), v.into())).collect();
                Self::MapVal(map)
            }
            FactValue::Null => Self::NullVal,
        }
    }
}

impl From<FactValue> for FactValueProto {
    fn from(val: FactValue) -> Self {
        (&val).into()
    }
}

impl From<&FactValueProto> for FactValue {
    fn from(proto: &FactValueProto) -> Self {
        match proto {
            FactValueProto::IntVal(i) => Self::Integer(*i),
            FactValueProto::RealVal(r) => Self::Real(*r),
            FactValueProto::StringVal(s) => Self::String(s.clone()),
            FactValueProto::BoolVal(b) => Self::Boolean(*b),
            FactValueProto::DateMillis(m) => Self::Date(*m),
            FactValueProto::ListVal(list) => Self::Array(list.iter().map(Into::into).collect()),
            FactValueProto::MapVal(map) => {
                let obj = map.iter().map(|(k, v)| (k.clone(), v.into())).collect();
                Self::Object(obj)
            }
            FactValueProto::NullVal => Self::Null,
        }
    }
}

impl From<FactValueProto> for FactValue {
    fn from(proto: FactValueProto) -> Self {
        (&proto).into()
    }
}

/// Helper mapping a key-value dictionary to and from proto format.
pub fn fact_map_to_proto(map: &HashMap<String, FactValue>) -> HashMap<String, FactValueProto> {
    map.iter().map(|(k, v)| (k.clone(), v.into())).collect()
}

/// Helper converting a proto dictionary back into engine FactValues.
pub fn proto_to_fact_map(map: &HashMap<String, FactValueProto>) -> HashMap<String, FactValue> {
    map.iter().map(|(k, v)| (k.clone(), v.into())).collect()
}
