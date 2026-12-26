// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Dynamic value representation for working memory facts and expression evaluation.

use std::collections::HashMap;
use std::fmt;

/// Universal dynamic value type supporting primitives, dates, arrays, and nested maps.
#[derive(Debug, Clone, PartialEq)]
pub enum FactValue {
    /// Integer numeric value (64-bit signed).
    Integer(i64),
    /// Real numeric value (64-bit IEEE floating point).
    Real(f64),
    /// UTF-8 string text.
    String(String),
    /// Boolean flag.
    Boolean(bool),
    /// UTC timestamp represented as milliseconds since the Unix epoch.
    Date(i64),
    /// Ordered sequence of dynamic values.
    Array(Vec<FactValue>),
    /// Key-value map representing nested objects, structs, or dictionaries.
    Object(HashMap<String, FactValue>),
    /// Explicit null/nil sentinel.
    Null,
}

impl FactValue {
    /// Returns true if this value represents null/nil.
    #[must_use]
    pub const fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }

    /// Evaluates the truthiness of this value according to GRL conditional semantics.
    ///
    /// Non-zero numbers, non-empty strings, non-empty collections, and `true` are truthy.
    /// `Null`, `false`, `0`, `0.0`, empty strings, and empty collections are falsy.
    #[must_use]
    pub fn is_truthy(&self) -> bool {
        match self {
            Self::Boolean(b) => *b,
            Self::Integer(i) => *i != 0,
            Self::Real(r) => *r != 0.0 && !r.is_nan(),
            Self::String(s) => !s.is_empty(),
            Self::Array(a) => !a.is_empty(),
            Self::Object(o) => !o.is_empty(),
            Self::Date(_) | Self::Null => false,
        }
    }

    /// Returns the canonical type name string of this fact payload.
    #[must_use]
    pub const fn type_name(&self) -> &'static str {
        match self {
            Self::Integer(_) => "integer",
            Self::Real(_) => "real",
            Self::String(_) => "string",
            Self::Boolean(_) => "boolean",
            Self::Date(_) => "date",
            Self::Array(_) => "array",
            Self::Object(_) => "object",
            Self::Null => "null",
        }
    }

    /// Returns the unwrapped 64-bit integer if this value is an [`FactValue::Integer`].
    #[must_use]
    pub const fn as_i64(&self) -> Option<i64> {
        if let Self::Integer(i) = self {
            Some(*i)
        } else {
            None
        }
    }

    /// Returns numerical value as `f64`, coercing both [`FactValue::Real`] and [`FactValue::Integer`].
    #[must_use]
    #[allow(clippy::cast_precision_loss)]
    pub const fn as_f64(&self) -> Option<f64> {
        match self {
            Self::Real(r) => Some(*r),
            Self::Integer(i) => Some(*i as f64),
            _ => None,
        }
    }

    /// Returns borrowed string slice if this value is an [`FactValue::String`].
    #[must_use]
    pub fn as_str(&self) -> Option<&str> {
        if let Self::String(s) = self {
            Some(s.as_str())
        } else {
            None
        }
    }

    /// Returns boolean flag if this value is an [`FactValue::Boolean`].
    #[must_use]
    pub const fn as_bool(&self) -> Option<bool> {
        if let Self::Boolean(b) = self {
            Some(*b)
        } else {
            None
        }
    }

    /// Returns a slice of elements if this value is an [`FactValue::Array`].
    #[must_use]
    pub fn as_slice(&self) -> Option<&[FactValue]> {
        if let Self::Array(a) = self {
            Some(a.as_slice())
        } else {
            None
        }
    }

    /// Returns a reference to the map if this value is an [`FactValue::Object`].
    #[must_use]
    pub const fn as_object(&self) -> Option<&HashMap<String, FactValue>> {
        if let Self::Object(o) = self {
            Some(o)
        } else {
            None
        }
    }

    /// Subscript accessor reading an object property by key.
    ///
    /// Returns [`FactValue::Null`] if the receiver is not an object or the key is absent.
    #[must_use]
    pub fn get_property(&self, key: &str) -> &FactValue {
        if let Self::Object(map) = self {
            map.get(key).unwrap_or(&Self::Null)
        } else {
            &Self::Null
        }
    }

    /// Subscript accessor reading an array element by zero-based index.
    ///
    /// Returns [`FactValue::Null`] if the receiver is not an array or index is out of bounds.
    #[must_use]
    pub fn get_index(&self, index: usize) -> &FactValue {
        if let Self::Array(arr) = self {
            arr.get(index).unwrap_or(&Self::Null)
        } else {
            &Self::Null
        }
    }

    /// Sets or replaces an object property key.
    pub fn set_property<K: Into<String>, V: Into<FactValue>>(&mut self, key: K, value: V) {
        if let Self::Object(map) = self {
            map.insert(key.into(), value.into());
        }
    }

    /// Removes an object property key if present.
    pub fn remove_property(&mut self, key: &str) {
        if let Self::Object(map) = self {
            map.remove(key);
        }
    }
}

impl fmt::Display for FactValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Integer(i) => write!(f, "{i}"),
            Self::Real(r) => write!(f, "{r}"),
            Self::String(s) => write!(f, "\"{s}\""),
            Self::Boolean(b) => write!(f, "{b}"),
            Self::Date(ms) => write!(f, "Date({ms})"),
            Self::Array(arr) => {
                write!(f, "[")?;
                for (i, val) in arr.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "{val}")?;
                }
                write!(f, "]")
            }
            Self::Object(map) => {
                write!(f, "{{")?;
                for (i, (k, v)) in map.iter().enumerate() {
                    if i > 0 {
                        write!(f, ", ")?;
                    }
                    write!(f, "\"{k}\": {v}")?;
                }
                write!(f, "}}")
            }
            Self::Null => write!(f, "null"),
        }
    }
}

impl From<i64> for FactValue {
    fn from(val: i64) -> Self {
        Self::Integer(val)
    }
}

impl From<i32> for FactValue {
    fn from(val: i32) -> Self {
        Self::Integer(i64::from(val))
    }
}

impl From<f64> for FactValue {
    fn from(val: f64) -> Self {
        Self::Real(val)
    }
}

impl From<bool> for FactValue {
    fn from(val: bool) -> Self {
        Self::Boolean(val)
    }
}

impl From<String> for FactValue {
    fn from(val: String) -> Self {
        Self::String(val)
    }
}

impl From<&str> for FactValue {
    fn from(val: &str) -> Self {
        Self::String(val.to_string())
    }
}

impl<T: Into<FactValue>> From<Vec<T>> for FactValue {
    fn from(items: Vec<T>) -> Self {
        Self::Array(items.into_iter().map(Into::into).collect())
    }
}

impl<K: Into<String>, V: Into<FactValue>> From<HashMap<K, V>> for FactValue {
    fn from(map: HashMap<K, V>) -> Self {
        Self::Object(map.into_iter().map(|(k, v)| (k.into(), v.into())).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversions_accessors_and_truthiness() {
        let int_val: FactValue = 42i64.into();
        assert_eq!(int_val.as_i64(), Some(42));
        assert!(int_val.is_truthy());
        assert_eq!(int_val.type_name(), "integer");

        let zero_val: FactValue = 0i64.into();
        assert!(!zero_val.is_truthy());

        let null_val = FactValue::Null;
        assert!(null_val.is_null());
        assert!(!null_val.is_truthy());
        assert_eq!(null_val.type_name(), "null");

        let arr_val = FactValue::from(vec![1, 2, 3]);
        assert_eq!(arr_val.get_index(1), &FactValue::Integer(2));
        assert_eq!(arr_val.get_index(99), &FactValue::Null);

        let mut obj = HashMap::new();
        obj.insert("Name", FactValue::from("Alice"));
        let mut obj_val = FactValue::from(obj);
        assert_eq!(obj_val.get_property("Name"), &FactValue::from("Alice"));
        assert_eq!(obj_val.get_property("Missing"), &FactValue::Null);

        obj_val.set_property("Age", 30);
        assert_eq!(obj_val.get_property("Age"), &FactValue::Integer(30));
        obj_val.remove_property("Name");
        assert_eq!(obj_val.get_property("Name"), &FactValue::Null);
    }
}
