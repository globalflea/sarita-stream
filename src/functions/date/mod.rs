// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Date, time and duration functions for GRL expressions, all in UTC.
//!
//! A date argument may be a date, an ISO 8601 string (with or without fractional seconds, with a zone),
//! `yyyy-MM-dd[ HH:mm:ss]`, `yyyy-MM-dd'T'HH:mm:ss`, `yyyy/MM/dd[ HH:mm:ss]`, `MM/dd/yyyy`, `dd-MM-yyyy`,
//! or a number of seconds since 1970 (as Swift's `BuiltInFunctions.toDate`). Dates are milliseconds since
//! the epoch within ±8.64e15 ms; anything outside is an error rather than a wrapped or trapped value.

pub(crate) mod civil;
mod legacy;
mod ops;
pub(crate) mod parse;
pub(crate) mod pattern;

use crate::error::Result;
use crate::functions::args::{BuiltinEntry, invalid};
use crate::model::fact_value::FactValue;
use civil::{MAX_ABS_MS, MS_PER_DAY, MS_PER_HOUR, MS_PER_MINUTE, MS_PER_SECOND};

/// Date built-ins by GRL name.
pub(crate) const FUNCTIONS: &[BuiltinEntry] = &[
    ("Now", ops::now),
    ("Today", ops::today),
    ("IsPast", |a| ops::versus_now(a, "IsPast", true)),
    ("IsFuture", |a| ops::versus_now(a, "IsFuture", false)),
    ("DateParse", ops::date_parse),
    ("DateFormat", |a| ops::date_format(a, "DateFormat")),
    ("TimeFormat", |a| ops::date_format(a, "TimeFormat")),
    ("MakeDate", |a| ops::make(a, "MakeDate", 3)),
    ("MakeDateTime", |a| ops::make(a, "MakeDateTime", 6)),
    ("MakeTime", |a| ops::make(a, "MakeTime", 6)),
    ("GetYear", |a| ops::component(a, "GetYear", |f| f.year)),
    ("GetMonth", |a| ops::component(a, "GetMonth", |f| f.month)),
    ("GetDay", |a| ops::component(a, "GetDay", |f| f.day)),
    ("GetHour", |a| ops::component(a, "GetHour", |f| f.hour)),
    ("GetMinute", |a| {
        ops::component(a, "GetMinute", |f| f.minute)
    }),
    ("GetSecond", |a| {
        ops::component(a, "GetSecond", |f| f.second)
    }),
    ("GetDayOfWeek", |a| {
        ops::component(a, "GetDayOfWeek", |f| f.weekday)
    }),
    ("GetTimeYear", |a| {
        ops::component(a, "GetTimeYear", |f| f.year)
    }),
    ("GetTimeMonth", |a| {
        ops::component(a, "GetTimeMonth", |f| f.month)
    }),
    ("GetTimeDay", |a| ops::component(a, "GetTimeDay", |f| f.day)),
    ("GetTimeHour", |a| {
        ops::component(a, "GetTimeHour", |f| f.hour)
    }),
    ("GetTimeMinute", |a| {
        ops::component(a, "GetTimeMinute", |f| f.minute)
    }),
    ("GetTimeSecond", |a| {
        ops::component(a, "GetTimeSecond", |f| f.second)
    }),
    ("DateAddSeconds", |a| {
        ops::shift(a, "DateAddSeconds", MS_PER_SECOND, 1.0)
    }),
    ("DateAddMinutes", |a| {
        ops::shift(a, "DateAddMinutes", MS_PER_MINUTE, 1.0)
    }),
    ("DateAddHours", |a| {
        ops::shift(a, "DateAddHours", MS_PER_HOUR, 1.0)
    }),
    ("DateAddDays", |a| ops::shift_days(a, "DateAddDays", false)),
    ("DateAddMonths", |a| {
        ops::shift_months(a, "DateAddMonths", 1, false)
    }),
    ("DateAddYears", |a| {
        ops::shift_months(a, "DateAddYears", 12, false)
    }),
    ("DateSubtractSeconds", |a| {
        ops::shift(a, "DateSubtractSeconds", MS_PER_SECOND, -1.0)
    }),
    ("DateSubtractMinutes", |a| {
        ops::shift(a, "DateSubtractMinutes", MS_PER_MINUTE, -1.0)
    }),
    ("DateSubtractHours", |a| {
        ops::shift(a, "DateSubtractHours", MS_PER_HOUR, -1.0)
    }),
    ("DateSubtractDays", |a| {
        ops::shift_days(a, "DateSubtractDays", true)
    }),
    ("DateSubtractMonths", |a| {
        ops::shift_months(a, "DateSubtractMonths", 1, true)
    }),
    ("DateSubtractYears", |a| {
        ops::shift_months(a, "DateSubtractYears", 12, true)
    }),
    ("DateDiffSeconds", |a| {
        ops::diff(a, "DateDiffSeconds", MS_PER_SECOND)
    }),
    ("DateDiffMinutes", |a| {
        ops::diff(a, "DateDiffMinutes", MS_PER_MINUTE)
    }),
    ("DateDiffHours", |a| {
        ops::diff(a, "DateDiffHours", MS_PER_HOUR)
    }),
    ("DateDiffDays", |a| ops::diff(a, "DateDiffDays", MS_PER_DAY)),
    ("DurationSeconds", |a| {
        ops::duration(a, "DurationSeconds", 1.0)
    }),
    ("DurationMinutes", |a| {
        ops::duration(a, "DurationMinutes", 60.0)
    }),
    ("DurationHours", |a| {
        ops::duration(a, "DurationHours", 3_600.0)
    }),
    ("DurationDays", |a| {
        ops::duration(a, "DurationDays", 86_400.0)
    }),
    ("IsBefore", |a| ops::compare(a, "IsBefore", |x, y| x < y)),
    ("IsAfter", |a| ops::compare(a, "IsAfter", |x, y| x > y)),
    ("IsTimeBefore", |a| {
        ops::compare(a, "IsTimeBefore", |x, y| x < y)
    }),
    ("IsTimeAfter", |a| {
        ops::compare(a, "IsTimeAfter", |x, y| x > y)
    }),
    ("IsSameDay", |a| {
        ops::compare(a, "IsSameDay", |x, y| {
            x.div_euclid(MS_PER_DAY) == y.div_euclid(MS_PER_DAY)
        })
    }),
    ("IsBetweenDates", ops::is_between),
    ("FormatDate", legacy::format_date),
    ("DateAdd", |a| legacy::date_add(a, "DateAdd", 1)),
    ("DateSub", |a| legacy::date_add(a, "DateSub", -1)),
];

/// Converts a value to milliseconds since the epoch, as Swift's `toDate`: a date as is, an integer or real as
/// seconds, a string by [`parse::parse_any`]. `None` for anything else or out of range.
#[allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
pub(crate) fn to_date_ms(value: &FactValue) -> Option<i64> {
    match value {
        FactValue::Date(ms) => civil::in_range(*ms),
        FactValue::Integer(secs) => secs.checked_mul(MS_PER_SECOND).and_then(civil::in_range),
        FactValue::Real(secs) => {
            let ms = (secs * 1_000.0).round();
            // MAX_ABS_MS (8.64e15) is exactly representable, so the cast below cannot saturate.
            (ms.is_finite() && ms.abs() <= MAX_ABS_MS as f64).then_some(ms as i64)
        }
        FactValue::String(s) => parse::parse_any(s),
        _ => None,
    }
}

/// Argument `idx` as a date, or an error naming the function.
pub(crate) fn date_arg(args: &[FactValue], idx: usize, function: &str) -> Result<i64> {
    let value = args
        .get(idx)
        .ok_or_else(|| invalid(function, format!("argument {} must be a date", idx + 1)))?;
    to_date_ms(value).ok_or_else(|| invalid(function, format!("{value} is not a valid date")))
}

/// ISO 8601 in UTC without fractional seconds (`2026-11-09T08:30:00Z`), as `ISO8601DateFormatter`.
pub(crate) fn iso8601(ms: i64) -> Result<String> {
    let ms = civil::in_range(ms).ok_or_else(|| invalid("ToJSON", "date out of range"))?;
    let f = civil::fields(ms);
    Ok(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        f.year, f.month, f.day, f.hour, f.minute, f.second
    ))
}
