// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Built-in methods on values (`"a,b".Split(",")`, `items.Len()`), as Swift's `ExpressionNode.evaluateMethod`,
//! plus the lower/camel-case aliases the Rust port has always accepted.

use std::borrow::Cow;

use crate::engine::expr_eval::binary::eval_equal;
use crate::engine::expr_eval::pattern::SimpleRegex;
use crate::error::Result;
use crate::functions::args::{count, invalid, trunc_i64};
use crate::functions::string::{replace_all, split_on};
use crate::model::fact_value::FactValue;

/// Longest string `Repeat` may build (16 MiB); Swift's `String(repeating:count:)` has no limit.
pub const MAX_REPEAT_BYTES: usize = 16 << 20;

/// Every method name [`call_method`] knows, for the linter.
pub const METHOD_NAMES: &[&str] = &[
    "ToUpper",
    "Upper",
    "to_uppercase",
    "toUpperCase",
    "ToLower",
    "Lower",
    "to_lowercase",
    "toLowerCase",
    "Trim",
    "trim",
    "Len",
    "Length",
    "len",
    "count",
    "IsEmpty",
    "is_empty",
    "isEmpty",
    "Contains",
    "contains",
    "HasPrefix",
    "StartsWith",
    "startsWith",
    "starts_with",
    "HasSuffix",
    "EndsWith",
    "endsWith",
    "ends_with",
    "In",
    "MatchString",
    "Compare",
    "Count",
    "Index",
    "LastIndex",
    "Repeat",
    "Replace",
    "Split",
    "ContainsKey",
    "containsKey",
    "contains_key",
    "Keys",
    "keys",
];

/// Calls a built-in method; `Ok(None)` when the value's type has no method of that name.
///
/// # Errors
///
/// Returns [`crate::error::StreamError::EvaluationError`] for an invalid regular expression or a `Repeat`
/// count that is not finite or would exceed [`MAX_REPEAT_BYTES`].
pub fn call_method(
    target: &FactValue,
    method: &str,
    args: &[FactValue],
) -> Result<Option<FactValue>> {
    match target {
        FactValue::String(s) => string_method(s, method, args),
        FactValue::Array(items) => Ok(array_method(items, method, args)),
        FactValue::Object(map) => Ok(match method {
            "Len" | "Length" | "len" | "count" => Some(count(map.len())),
            "IsEmpty" | "is_empty" | "isEmpty" => Some(FactValue::Boolean(map.is_empty())),
            "ContainsKey" | "containsKey" | "contains_key" | "Contains" | "contains" => {
                Some(FactValue::Boolean(
                    args.first()
                        .and_then(FactValue::as_str)
                        .is_some_and(|k| map.contains_key(k)),
                ))
            }
            "Keys" | "keys" => {
                let mut keys: Vec<&String> = map.keys().collect();
                keys.sort_unstable();
                Some(FactValue::Array(
                    keys.into_iter()
                        .map(|k| FactValue::String(k.clone()))
                        .collect(),
                ))
            }
            _ => None,
        }),
        _ => Ok(None),
    }
}

/// Swift reads a method's text argument as the string itself, or the value's description, or "".
fn arg_text(args: &[FactValue], idx: usize) -> Cow<'_, str> {
    match args.get(idx) {
        Some(FactValue::String(s)) => Cow::Borrowed(s.as_str()),
        Some(other) => Cow::Owned(other.to_string()),
        None => Cow::Borrowed(""),
    }
}

/// Character offset of a byte offset in `s`.
fn char_index(s: &str, byte: usize) -> FactValue {
    count(s.get(..byte).map_or(0, |head| head.chars().count()))
}

fn string_method(s: &str, method: &str, args: &[FactValue]) -> Result<Option<FactValue>> {
    let b = FactValue::Boolean;
    Ok(Some(match method {
        "ToUpper" | "Upper" | "to_uppercase" | "toUpperCase" => FactValue::String(s.to_uppercase()),
        "ToLower" | "Lower" | "to_lowercase" | "toLowerCase" => FactValue::String(s.to_lowercase()),
        "Trim" | "trim" => FactValue::String(s.trim().to_owned()),
        "Len" | "Length" | "len" | "count" => count(s.chars().count()),
        "IsEmpty" | "is_empty" | "isEmpty" => b(s.is_empty()),
        "Contains" | "contains" => b(s.contains(arg_text(args, 0).as_ref())),
        "HasPrefix" | "StartsWith" | "startsWith" | "starts_with" => {
            b(s.starts_with(arg_text(args, 0).as_ref()))
        }
        "HasSuffix" | "EndsWith" | "endsWith" | "ends_with" => {
            b(s.ends_with(arg_text(args, 0).as_ref()))
        }
        "In" => b(match args.first() {
            Some(FactValue::Array(list)) => list.iter().any(|v| v.as_str() == Some(s)),
            _ => args.iter().any(|v| v.as_str() == Some(s)),
        }),
        "MatchString" => b(SimpleRegex::cached(&arg_text(args, 0))?.is_match(s)),
        "Compare" => FactValue::Integer(match s.cmp(arg_text(args, 0).as_ref()) {
            std::cmp::Ordering::Less => -1,
            std::cmp::Ordering::Equal => 0,
            std::cmp::Ordering::Greater => 1,
        }),
        // Go semantics: an empty needle counts the gaps between characters.
        "Count" => match arg_text(args, 0).as_ref() {
            "" => count(s.chars().count() + 1),
            sub => count(s.matches(sub).count()),
        },
        // Foundation's `range(of: "")` finds nothing, so an empty needle gives −1.
        "Index" => match arg_text(args, 0).as_ref() {
            "" => FactValue::Integer(-1),
            sub => s
                .find(sub)
                .map_or(FactValue::Integer(-1), |i| char_index(s, i)),
        },
        "LastIndex" => match arg_text(args, 0).as_ref() {
            "" => FactValue::Integer(-1),
            sub => s
                .rfind(sub)
                .map_or(FactValue::Integer(-1), |i| char_index(s, i)),
        },
        "Repeat" => repeat(s, args.first())?,
        "Replace" if args.len() >= 2 => {
            FactValue::String(replace_all(s, &arg_text(args, 0), &arg_text(args, 1)))
        }
        "Replace" => FactValue::String(s.to_owned()),
        "Split" => split_on(s, &arg_text(args, 0)),
        _ => return Ok(None),
    }))
}

/// `s.Repeat(n)`: a negative count gives "", a non-numeric one the string unchanged (as Swift). Swift traps
/// on a non-finite real (`Int64(x)`) and exhausts memory on a huge count; both are errors here.
fn repeat(s: &str, n: Option<&FactValue>) -> Result<FactValue> {
    let times = match n {
        Some(FactValue::Integer(i)) => *i,
        Some(FactValue::Real(r)) => trunc_i64(*r, "Repeat")?,
        _ => return Ok(FactValue::String(s.to_owned())),
    };
    let times = usize::try_from(times.max(0)).unwrap_or(usize::MAX);
    match s.len().checked_mul(times) {
        Some(total) if total <= MAX_REPEAT_BYTES => Ok(FactValue::String(s.repeat(times))),
        _ => Err(invalid(
            "Repeat",
            format!("the result would exceed {MAX_REPEAT_BYTES} bytes"),
        )),
    }
}

fn array_method(items: &[FactValue], method: &str, args: &[FactValue]) -> Option<FactValue> {
    Some(match method {
        "Len" | "Length" | "len" | "count" => count(items.len()),
        "IsEmpty" | "is_empty" | "isEmpty" => FactValue::Boolean(items.is_empty()),
        "Contains" | "contains" => FactValue::Boolean(
            args.first()
                .is_some_and(|x| items.iter().any(|e| eval_equal(e, x))),
        ),
        "In" => FactValue::Boolean(args.iter().any(|x| items.iter().any(|e| eval_equal(e, x)))),
        _ => return None,
    })
}
