// Copyright (c) 2026 the Sarita project authors

//! Rust-only date helpers kept for existing rule sets: `FormatDate` (strftime/`YYYY` tokens) and
//! `DateAdd`/`DateSub` with a unit name. Swift `Sarita Stream` has no functions of these names.

use super::civil::{self, MS_PER_DAY, MS_PER_HOUR, MS_PER_MINUTE, MS_PER_SECOND};
use super::date_arg;
use crate::error::Result;
use crate::functions::args::{int, invalid, require};
use crate::model::fact_value::FactValue;

/// `FormatDate(date[, pattern])`: ISO 8601 by default; `YYYY`/`yyyy`/`%Y`, `MM`/`%m`, `DD`/`dd`/`%d`,
/// `HH`/`%H`, `mm`/`%M`, `ss`/`%S` are replaced in the pattern.
pub(crate) fn format_date(args: &[FactValue]) -> Result<FactValue> {
    let ms = date_arg(args, 0, "FormatDate")?;
    let f = civil::fields(ms);
    let pattern = match args.get(1) {
        Some(FactValue::String(p)) if !p.is_empty() && !p.eq_ignore_ascii_case("ISO8601") => p,
        _ => {
            return Ok(FactValue::String(format!(
                "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
                f.year, f.month, f.day, f.hour, f.minute, f.second
            )));
        }
    };
    let (year, month, day) = (
        format!("{:04}", f.year),
        format!("{:02}", f.month),
        format!("{:02}", f.day),
    );
    let (hour, minute, second) = (
        format!("{:02}", f.hour),
        format!("{:02}", f.minute),
        format!("{:02}", f.second),
    );
    let replacements: [(&str, &str); 14] = [
        ("YYYY", &year),
        ("yyyy", &year),
        ("%Y", &year),
        ("MM", &month),
        ("%m", &month),
        ("DD", &day),
        ("dd", &day),
        ("%d", &day),
        ("HH", &hour),
        ("%H", &hour),
        ("mm", &minute),
        ("%M", &minute),
        ("ss", &second),
        ("%S", &second),
    ];
    let formatted = replacements
        .iter()
        .fold(pattern.clone(), |acc, (token, value)| {
            acc.replace(token, value)
        });
    Ok(FactValue::String(formatted))
}

/// `DateAdd(date, amount[, unit])` (`sign` 1) and `DateSub` (`sign` −1); the unit defaults to seconds.
pub(crate) fn date_add(args: &[FactValue], function: &str, sign: i64) -> Result<FactValue> {
    require(
        args,
        2,
        function,
        "2 or 3 arguments: (date, amount[, unit])",
    )?;
    let ms = date_arg(args, 0, function)?;
    let amount = int(args, 1, function)?;
    let unit = match args.get(2).and_then(FactValue::as_str) {
        None => MS_PER_SECOND,
        Some(u) => match u.to_ascii_lowercase().as_str() {
            "ms" | "millisecond" | "milliseconds" => 1,
            "s" | "sec" | "secs" | "second" | "seconds" => MS_PER_SECOND,
            "m" | "min" | "mins" | "minute" | "minutes" => MS_PER_MINUTE,
            "h" | "hr" | "hrs" | "hour" | "hours" => MS_PER_HOUR,
            "d" | "day" | "days" => MS_PER_DAY,
            "w" | "week" | "weeks" => 7 * MS_PER_DAY,
            other => {
                return Err(invalid(
                    function,
                    format!("unsupported duration unit '{other}'"),
                ));
            }
        },
    };
    amount
        .checked_mul(unit)
        .and_then(|d| d.checked_mul(sign))
        .and_then(|d| ms.checked_add(d))
        .and_then(civil::in_range)
        .map(FactValue::Date)
        .ok_or_else(|| invalid(function, "the result is outside the supported date range"))
}
