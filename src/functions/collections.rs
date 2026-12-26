// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Collection functions (`Count`, `Sum`, `Avg`, membership) for GRL expressions.

use crate::engine::expr_eval::binary::eval_equal;
use crate::error::Result;
use crate::functions::args::{BuiltinEntry, count, invalid, require};
use crate::model::fact_value::FactValue;

/// Collection built-ins by GRL name.
pub(crate) const FUNCTIONS: &[BuiltinEntry] = &[
    ("Count", count_fn),
    ("Sum", sum),
    ("Avg", avg),
    ("ArrayContains", array_contains_fn),
    ("Contains", |a| {
        require(a, 2, "Contains", "2 arguments: (collection, item)")?;
        Ok(FactValue::Boolean(contains(&a[0], &a[1])))
    }),
    ("In", |a| {
        require(a, 2, "In", "2 arguments: (item, collection)")?;
        Ok(FactValue::Boolean(contains(&a[1], &a[0])))
    }),
    ("ContainsStr", |a| {
        Ok(FactValue::Boolean(match (a.first(), a.get(1)) {
            (Some(FactValue::Array(items)), Some(s @ FactValue::String(_))) => items.contains(s),
            _ => false,
        }))
    }),
];

/// Membership as Swift's `BuiltInFunctions.contains`: an element of an array, a substring of a string,
/// a key of an object; `false` for any other combination.
pub(crate) fn contains(collection: &FactValue, item: &FactValue) -> bool {
    match (collection, item) {
        (FactValue::Array(items), _) => items.iter().any(|e| eval_equal(e, item)),
        (FactValue::String(s), FactValue::String(sub)) => s.contains(sub.as_str()),
        (FactValue::Object(map), FactValue::String(key)) => map.contains_key(key),
        _ => false,
    }
}

/// `Count(x)`: elements of an array, keys of an object; nil (or no argument) is 0.
fn count_fn(args: &[FactValue]) -> Result<FactValue> {
    match args.first() {
        None | Some(FactValue::Null) => Ok(FactValue::Integer(0)),
        Some(FactValue::Array(items)) => Ok(count(items.len())),
        Some(FactValue::Object(map)) => Ok(count(map.len())),
        Some(other) => Err(invalid(
            "Count",
            format!("expected an array or object, got {}", other.type_name()),
        )),
    }
}

fn numbers<'a>(args: &'a [FactValue], function: &str) -> Result<Option<&'a [FactValue]>> {
    match args.first() {
        None => Ok(None),
        Some(FactValue::Array(items)) => Ok(Some(items.as_slice())),
        Some(other) => Err(invalid(
            function,
            format!("expected an array of numbers, got {}", other.type_name()),
        )),
    }
}

/// `Sum(array)`: an integer when every element is an integer, else a real. Integer overflow is an error
/// (Swift's `intSum += i` traps).
#[allow(clippy::cast_precision_loss)]
fn sum(args: &[FactValue]) -> Result<FactValue> {
    let Some(items) = numbers(args, "Sum")? else {
        return Ok(FactValue::Integer(0));
    };
    let mut int_sum: Option<i64> = Some(0);
    let mut real_sum = 0.0;
    let mut all_int = true;
    for item in items {
        match item {
            FactValue::Integer(i) => {
                int_sum = int_sum.and_then(|s| s.checked_add(*i));
                real_sum += *i as f64;
            }
            FactValue::Real(r) => {
                all_int = false;
                real_sum += r;
            }
            other => {
                return Err(invalid(
                    "Sum",
                    format!(
                        "array contains a non-numeric element ({})",
                        other.type_name()
                    ),
                ));
            }
        }
    }
    if !all_int {
        return Ok(FactValue::Real(real_sum));
    }
    int_sum
        .map(FactValue::Integer)
        .ok_or_else(|| invalid("Sum", "integer overflow"))
}

/// `Avg(array)`: the mean as a real; 0.0 for an empty array or no argument.
#[allow(clippy::cast_precision_loss)]
fn avg(args: &[FactValue]) -> Result<FactValue> {
    let Some(items) = numbers(args, "Avg")? else {
        return Ok(FactValue::Real(0.0));
    };
    if items.is_empty() {
        return Ok(FactValue::Real(0.0));
    }
    let mut total = 0.0;
    for item in items {
        total += item.as_f64().ok_or_else(|| {
            invalid(
                "Avg",
                format!(
                    "array contains a non-numeric element ({})",
                    item.type_name()
                ),
            )
        })?;
    }
    Ok(FactValue::Real(total / items.len() as f64))
}

/// `ArrayContains(array, item)`.
fn array_contains_fn(args: &[FactValue]) -> Result<FactValue> {
    require(args, 2, "ArrayContains", "2 arguments: (array, item)")?;
    let FactValue::Array(items) = &args[0] else {
        return Err(invalid("ArrayContains", "argument 1 must be an array"));
    };
    Ok(FactValue::Boolean(
        items.iter().any(|e| eval_equal(e, &args[1])),
    ))
}
