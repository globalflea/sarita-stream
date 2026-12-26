// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Implementations behind the date built-in table in [`super`].

use std::time::{SystemTime, UNIX_EPOCH};

use super::civil::{self, Fields, MAX_ABS_MS, MS_PER_DAY};
use super::{date_arg, parse, pattern};
use crate::error::Result;
use crate::functions::args::{invalid, num, require, text, trunc_i64};
use crate::model::fact_value::FactValue;

fn wall_clock_ms() -> Result<i64> {
    let elapsed = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|e| invalid("Now", format!("system clock before 1970: {e}")))?;
    i64::try_from(elapsed.as_millis()).map_err(|_| invalid("Now", "system clock out of range"))
}

/// `Now()`: the wall clock. Hosts that need repeatable runs (Arena) register their own `Now`.
pub(crate) fn now(_args: &[FactValue]) -> Result<FactValue> {
    wall_clock_ms().map(FactValue::Date)
}

/// `Today()`: midnight UTC of the current day (Swift uses the host's time zone here).
pub(crate) fn today(_args: &[FactValue]) -> Result<FactValue> {
    let ms = wall_clock_ms()?;
    Ok(FactValue::Date(ms - ms.rem_euclid(MS_PER_DAY)))
}

/// `IsPast(d)` / `IsFuture(d)` against the wall clock.
pub(crate) fn versus_now(args: &[FactValue], function: &str, past: bool) -> Result<FactValue> {
    let d = date_arg(args, 0, function)?;
    let now = wall_clock_ms()?;
    Ok(FactValue::Boolean(if past { d < now } else { d > now }))
}

/// `DateParse(text, [format])`: with a format string, `text` must match the Unicode pattern exactly;
/// without, any accepted date form. A date argument is returned unchanged.
pub(crate) fn date_parse(args: &[FactValue]) -> Result<FactValue> {
    let first = args
        .first()
        .ok_or_else(|| invalid("DateParse", "expected a date string argument"))?;
    if let Some(FactValue::String(format)) = args.get(1) {
        let s = text(args, 0, "DateParse")?;
        let tokens = pattern::tokenize(format).map_err(|e| invalid("DateParse", e))?;
        return parse::parse(s.trim(), &tokens)
            .map(FactValue::Date)
            .map_err(|e| invalid("DateParse", format!("'{s}' does not match '{format}': {e}")));
    }
    match first {
        FactValue::Date(_) => Ok(first.clone()),
        FactValue::String(s) => parse::parse_any(s).map(FactValue::Date).ok_or_else(|| {
            invalid(
                "DateParse",
                format!("'{s}' is not an ISO 8601 or standard date"),
            )
        }),
        other => Err(invalid(
            "DateParse",
            format!("expected a date string, got {}", other.type_name()),
        )),
    }
}

/// `DateFormat(date, format)` / `TimeFormat(date, format)` with a Unicode pattern, in UTC.
pub(crate) fn date_format(args: &[FactValue], function: &str) -> Result<FactValue> {
    require(args, 2, function, "2 arguments: (date, format)")?;
    let ms = date_arg(args, 0, function)?;
    let tokens = pattern::tokenize(text(args, 1, function)?).map_err(|e| invalid(function, e))?;
    Ok(FactValue::String(pattern::format(
        &civil::fields(ms),
        &tokens,
    )))
}

/// `MakeDate(y, m, d)` and `MakeDateTime`/`MakeTime(y, m, d, h, min, s)`: numbers truncated toward zero,
/// out-of-range fields carried as Foundation does; NaN, infinities and unrepresentable dates are errors.
pub(crate) fn make(args: &[FactValue], function: &str, arity: usize) -> Result<FactValue> {
    require(args, arity, function, &format!("{arity} numeric arguments"))?;
    let mut parts = [0_i64; 6];
    for (idx, part) in parts.iter_mut().enumerate().take(arity) {
        *part = trunc_i64(num(args, idx, function)?, function)?;
    }
    let [year, month, day, hour, minute, second] = parts;
    civil::lenient(year, month, day, hour, minute, second)
        .map(FactValue::Date)
        .ok_or_else(|| invalid(function, "the fields do not give a representable date"))
}

/// `GetYear(date)` and the other field getters, as integers.
pub(crate) fn component(
    args: &[FactValue],
    function: &str,
    pick: fn(&Fields) -> i64,
) -> Result<FactValue> {
    let ms = date_arg(args, 0, function)?;
    Ok(FactValue::Integer(pick(&civil::fields(ms))))
}

fn out_of_range(function: &str) -> crate::error::StreamError {
    invalid(function, "the result is outside the supported date range")
}

/// `DateAddSeconds/Minutes/Hours` (`sign` 1) and `DateSubtract…` (`sign` −1): fractional amounts allowed.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
pub(crate) fn shift(
    args: &[FactValue],
    function: &str,
    unit_ms: i64,
    sign: f64,
) -> Result<FactValue> {
    require(args, 2, function, "2 arguments: (date, amount)")?;
    let ms = date_arg(args, 0, function)?;
    let delta = (sign * num(args, 1, function)? * unit_ms as f64).round();
    // |delta| ≤ 2 · MAX_ABS_MS keeps the sum in range of i64 and the cast exact enough to check below.
    if !delta.is_finite() || delta.abs() > 2.0 * MAX_ABS_MS as f64 {
        return Err(out_of_range(function));
    }
    ms.checked_add(delta as i64)
        .and_then(civil::in_range)
        .map(FactValue::Date)
        .ok_or_else(|| out_of_range(function))
}

fn whole_amount(args: &[FactValue], function: &str, negate: bool) -> Result<i64> {
    require(args, 2, function, "2 arguments: (date, amount)")?;
    let n = trunc_i64(num(args, 1, function)?, function)?;
    if negate {
        n.checked_neg().ok_or_else(|| out_of_range(function))
    } else {
        Ok(n)
    }
}

/// `DateAddDays` / `DateSubtractDays`: whole days (the amount truncated toward zero, as Swift's `Int(days)`).
pub(crate) fn shift_days(args: &[FactValue], function: &str, negate: bool) -> Result<FactValue> {
    let days = whole_amount(args, function, negate)?;
    let ms = date_arg(args, 0, function)?;
    days.checked_mul(MS_PER_DAY)
        .and_then(|d| ms.checked_add(d))
        .and_then(civil::in_range)
        .map(FactValue::Date)
        .ok_or_else(|| out_of_range(function))
}

/// `DateAddMonths/Years` and `DateSubtract…`: calendar months, the day clamped to the month's length.
pub(crate) fn shift_months(
    args: &[FactValue],
    function: &str,
    months_per_unit: i64,
    negate: bool,
) -> Result<FactValue> {
    let n = whole_amount(args, function, negate)?;
    let ms = date_arg(args, 0, function)?;
    n.checked_mul(months_per_unit)
        .and_then(|months| civil::add_months(ms, months))
        .map(FactValue::Date)
        .ok_or_else(|| out_of_range(function))
}

/// `DateDiffSeconds/Minutes/Hours/Days(a, b)`: `a − b` in that unit, as a real.
#[allow(clippy::cast_precision_loss)]
pub(crate) fn diff(args: &[FactValue], function: &str, unit_ms: i64) -> Result<FactValue> {
    require(args, 2, function, "2 date arguments: (dateA, dateB)")?;
    let (a, b) = (date_arg(args, 0, function)?, date_arg(args, 1, function)?);
    // Both lie within ±MAX_ABS_MS, so the difference cannot overflow.
    Ok(FactValue::Real((a - b) as f64 / unit_ms as f64))
}

/// `DurationSeconds/Minutes/Hours/Days(n)`: `n` of that unit in seconds, as a real.
pub(crate) fn duration(
    args: &[FactValue],
    function: &str,
    seconds_per_unit: f64,
) -> Result<FactValue> {
    Ok(FactValue::Real(num(args, 0, function)? * seconds_per_unit))
}

/// Two-date predicates (`IsBefore`, `IsAfter`, `IsSameDay`, …).
pub(crate) fn compare(
    args: &[FactValue],
    function: &str,
    test: fn(i64, i64) -> bool,
) -> Result<FactValue> {
    require(args, 2, function, "2 date arguments")?;
    Ok(FactValue::Boolean(test(
        date_arg(args, 0, function)?,
        date_arg(args, 1, function)?,
    )))
}

/// `IsBetweenDates(t, start, end)`, inclusive.
pub(crate) fn is_between(args: &[FactValue]) -> Result<FactValue> {
    require(
        args,
        3,
        "IsBetweenDates",
        "3 arguments: (target, start, end)",
    )?;
    let t = date_arg(args, 0, "IsBetweenDates")?;
    let (start, end) = (
        date_arg(args, 1, "IsBetweenDates")?,
        date_arg(args, 2, "IsBetweenDates")?,
    );
    Ok(FactValue::Boolean(t >= start && t <= end))
}
