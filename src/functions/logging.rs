// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Logging functions (`Log`, `LogFormat`, `Print`) for GRL expressions.
//!
//! They return the formatted message and have no side effect: a host that wants the lines (Arena puts them
//! into its trace) registers its own `Log`/`LogFormat` on the [`DataContext`](crate::model::DataContext),
//! which takes precedence over the built-ins. The natural logarithm is `MathLog`.

use std::fmt::Write as _;

use crate::error::Result;
use crate::functions::args::{BuiltinEntry, invalid, text};
use crate::model::fact_value::FactValue;

/// Logging built-ins by GRL name.
pub(crate) const FUNCTIONS: &[BuiltinEntry] = &[
    ("Log", |a| Ok(FactValue::String(joined(a)))),
    ("Print", |a| Ok(FactValue::String(joined(a)))),
    ("LogFormat", log_format),
];

/// Display form used in log lines: strings without quotes, everything else as displayed.
fn push_plain(out: &mut String, value: &FactValue) {
    match value {
        FactValue::String(s) => out.push_str(s),
        other => {
            let _ = write!(out, "{other}");
        }
    }
}

fn joined(args: &[FactValue]) -> String {
    let mut out = String::new();
    for (i, v) in args.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        push_plain(&mut out, v);
    }
    out
}

/// `LogFormat(format, args…)`: `%s`, `%v`, `%@` and `%d` insert the next argument, `%f`/`%.Nf` a number
/// with N (default 6) decimals, `%%` a percent sign.
///
/// Swift passes the rule's format string to `String(format:)` with `CVarArg`s, so a specifier without a
/// matching argument (or `%d` given a real) reads garbage or crashes; here a missing argument or an unknown
/// specifier is an error.
fn log_format(args: &[FactValue]) -> Result<FactValue> {
    let format = text(args, 0, "LogFormat")?;
    let mut rest = args.iter().skip(1);
    let mut out = String::with_capacity(format.len());
    let mut chars = format.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let mut precision: Option<usize> = None;
        if chars.next_if_eq(&'.').is_some() {
            let mut digits = 0_usize;
            while let Some(d) = chars.next_if(char::is_ascii_digit) {
                digits = digits
                    .saturating_mul(10)
                    .saturating_add(d.to_digit(10).map_or(0, |v| v as usize));
            }
            precision = Some(digits.min(17));
        }
        match chars.next() {
            Some('%') if precision.is_none() => out.push('%'),
            Some(spec @ ('s' | 'v' | '@' | 'd' | 'f')) => {
                let value = rest
                    .next()
                    .ok_or_else(|| invalid("LogFormat", format!("no argument for %{spec}")))?;
                if spec == 'f' {
                    let x = value
                        .as_f64()
                        .ok_or_else(|| invalid("LogFormat", "%f needs a number"))?;
                    let _ = write!(out, "{x:.*}", precision.unwrap_or(6));
                } else {
                    push_plain(&mut out, value);
                }
            }
            other => {
                return Err(invalid(
                    "LogFormat",
                    format!(
                        "unsupported format specifier %{}",
                        other.map(String::from).unwrap_or_default()
                    ),
                ));
            }
        }
    }
    Ok(FactValue::String(out))
}
