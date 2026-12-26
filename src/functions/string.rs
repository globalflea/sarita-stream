// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! String functions for GRL expressions.

use crate::error::Result;
use crate::functions::args::{BuiltinEntry, count, invalid, require, text};
use crate::model::fact_value::FactValue;

/// String built-ins by GRL name.
pub(crate) const FUNCTIONS: &[BuiltinEntry] = &[
    ("ToUpper", |a| {
        Ok(FactValue::String(text(a, 0, "ToUpper")?.to_uppercase()))
    }),
    ("Upper", |a| {
        Ok(FactValue::String(text(a, 0, "Upper")?.to_uppercase()))
    }),
    ("ToLower", |a| {
        Ok(FactValue::String(text(a, 0, "ToLower")?.to_lowercase()))
    }),
    ("Lower", |a| {
        Ok(FactValue::String(text(a, 0, "Lower")?.to_lowercase()))
    }),
    ("StringTrim", |a| {
        Ok(FactValue::String(
            text(a, 0, "StringTrim")?.trim().to_owned(),
        ))
    }),
    ("Trim", |a| {
        Ok(FactValue::String(text(a, 0, "Trim")?.trim().to_owned()))
    }),
    ("StringStartsWith", |a| {
        two(a, "StringStartsWith", |s, p| s.starts_with(p))
    }),
    ("HasPrefix", |a| {
        two(a, "HasPrefix", |s, p| s.starts_with(p))
    }),
    ("StartsWith", |a| {
        two(a, "StartsWith", |s, p| s.starts_with(p))
    }),
    ("StringEndsWith", |a| {
        two(a, "StringEndsWith", |s, p| s.ends_with(p))
    }),
    ("HasSuffix", |a| two(a, "HasSuffix", |s, p| s.ends_with(p))),
    ("EndsWith", |a| two(a, "EndsWith", |s, p| s.ends_with(p))),
    ("StringContains", |a| {
        two(a, "StringContains", |s, p| s.contains(p))
    }),
    ("StringLength", |a| {
        Ok(count(text(a, 0, "StringLength")?.chars().count()))
    }),
    ("StringReplace", |a| replace_fn(a, "StringReplace")),
    ("Replace", |a| replace_fn(a, "Replace")),
    ("Split", split),
    ("Join", join),
    ("Substring", substring),
    ("Len", len),
    ("Length", len),
];

/// Applies a two-string predicate such as `starts_with` to `(text, other)`.
fn two(args: &[FactValue], function: &str, f: fn(&str, &str) -> bool) -> Result<FactValue> {
    require(args, 2, function, "2 string arguments")?;
    Ok(FactValue::Boolean(f(
        text(args, 0, function)?,
        text(args, 1, function)?,
    )))
}

/// Replaces every occurrence of `old` with `new`. An empty `old` leaves the text unchanged, as Foundation's
/// `replacingOccurrences(of: "")` does (Rust's `str::replace("")` would insert `new` between every character).
pub(crate) fn replace_all(s: &str, old: &str, new: &str) -> String {
    if old.is_empty() {
        s.to_owned()
    } else {
        s.replace(old, new)
    }
}

fn replace_fn(args: &[FactValue], function: &str) -> Result<FactValue> {
    require(args, 3, function, "3 string arguments: (text, old, new)")?;
    let (s, old, new) = (
        text(args, 0, function)?,
        text(args, 1, function)?,
        text(args, 2, function)?,
    );
    Ok(FactValue::String(replace_all(s, old, new)))
}

/// Splits on every occurrence of `sep`; an empty separator gives the whole string, as Foundation's
/// `components(separatedBy: "")`.
pub(crate) fn split_on(s: &str, sep: &str) -> FactValue {
    if sep.is_empty() {
        return FactValue::Array(vec![FactValue::String(s.to_owned())]);
    }
    FactValue::Array(
        s.split(sep)
            .map(|p| FactValue::String(p.to_owned()))
            .collect(),
    )
}

fn split(args: &[FactValue]) -> Result<FactValue> {
    require(args, 2, "Split", "2 arguments: (text, separator)")?;
    Ok(split_on(text(args, 0, "Split")?, text(args, 1, "Split")?))
}

/// `Join(array, separator)`: strings as they are, other values in their display form.
fn join(args: &[FactValue]) -> Result<FactValue> {
    require(args, 2, "Join", "2 arguments: (array, separator)")?;
    let FactValue::Array(items) = &args[0] else {
        return Err(invalid("Join", "argument 1 must be an array"));
    };
    let sep = text(args, 1, "Join")?;
    let mut out = String::new();
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push_str(sep);
        }
        match item {
            FactValue::String(s) => out.push_str(s),
            other => out.push_str(&other.to_string()),
        }
    }
    Ok(FactValue::String(out))
}

/// `Substring(text, start[, length])` by character; out-of-range bounds are clipped.
fn substring(args: &[FactValue]) -> Result<FactValue> {
    require(
        args,
        2,
        "Substring",
        "2 or 3 arguments: (text, start[, length])",
    )?;
    let s = text(args, 0, "Substring")?;
    let FactValue::Integer(start) = args[1] else {
        return Err(invalid("Substring", "start index must be an integer"));
    };
    let skip = usize::try_from(start.max(0)).unwrap_or(usize::MAX);
    let take = match args.get(2) {
        Some(FactValue::Integer(n)) => usize::try_from((*n).max(0)).unwrap_or(usize::MAX),
        _ => usize::MAX,
    };
    Ok(FactValue::String(s.chars().skip(skip).take(take).collect()))
}

/// `Len(x)`: characters of a string, elements of an array, keys of an object.
fn len(args: &[FactValue]) -> Result<FactValue> {
    match args.first() {
        Some(FactValue::String(s)) => Ok(count(s.chars().count())),
        Some(FactValue::Array(a)) => Ok(count(a.len())),
        Some(FactValue::Object(m)) => Ok(count(m.len())),
        _ => Err(invalid("Len", "expects a string, array or object")),
    }
}
