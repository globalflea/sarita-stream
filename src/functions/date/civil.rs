// Copyright (c) 2026 the Sarita project authors

//! Proleptic Gregorian calendar arithmetic in UTC on millisecond timestamps.
//!
//! Every function works on plain integers: no host time zone, no locale.

/// Largest distance from the epoch a date may have: ±100 000 000 days (≈ ±273 790 years), the ECMAScript
/// time-value range.
pub(crate) const MAX_ABS_MS: i64 = 8_640_000_000_000_000;
pub(crate) const MS_PER_SECOND: i64 = 1_000;
pub(crate) const MS_PER_MINUTE: i64 = 60_000;
pub(crate) const MS_PER_HOUR: i64 = 3_600_000;
pub(crate) const MS_PER_DAY: i64 = 86_400_000;

/// Calendar fields of a UTC instant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Fields {
    pub year: i64,
    /// 1 ..= 12.
    pub month: i64,
    /// 1 ..= 31.
    pub day: i64,
    pub hour: i64,
    pub minute: i64,
    pub second: i64,
    pub millisecond: i64,
    /// 1 = Sunday … 7 = Saturday.
    pub weekday: i64,
}

/// Returns `ms` if it lies within [`MAX_ABS_MS`].
pub(crate) fn in_range(ms: i64) -> Option<i64> {
    (ms.checked_abs()? <= MAX_ABS_MS).then_some(ms)
}

/// Days from 1970-01-01 to the given civil date (Howard Hinnant's `days_from_civil`).
pub(crate) fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = year - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Civil date `(year, month, day)` of a day count from 1970-01-01.
pub(crate) fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// Whether `year` is a Gregorian leap year.
pub(crate) const fn is_leap(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// Number of days in `month` (1 ..= 12) of `year`.
pub(crate) const fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// Splits a timestamp (already within [`MAX_ABS_MS`]) into calendar fields.
pub(crate) fn fields(ms: i64) -> Fields {
    let days = ms.div_euclid(MS_PER_DAY);
    let in_day = ms.rem_euclid(MS_PER_DAY);
    let (year, month, day) = civil_from_days(days);
    Fields {
        year,
        month,
        day,
        hour: in_day / MS_PER_HOUR,
        minute: in_day % MS_PER_HOUR / MS_PER_MINUTE,
        second: in_day % MS_PER_MINUTE / MS_PER_SECOND,
        millisecond: in_day % MS_PER_SECOND,
        // 1970-01-01 was a Thursday (5 when Sunday is 1).
        weekday: (days + 4).rem_euclid(7) + 1,
    }
}

/// Builds a timestamp from possibly out-of-range fields, carrying overflow into the next larger unit the
/// way Foundation's lenient `Calendar.date(from:)` does (month 13 is January of the next year, day 0 the
/// last day of the previous month). `None` when the result leaves [`MAX_ABS_MS`] or arithmetic overflows.
pub(crate) fn lenient(
    year: i64,
    month: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
) -> Option<i64> {
    const MAX_YEAR: i64 = 300_000;
    let months = year.checked_mul(12)?.checked_add(month.checked_sub(1)?)?;
    let (y, m) = (months.div_euclid(12), months.rem_euclid(12) + 1);
    if y.abs() > MAX_YEAR {
        return None;
    }
    let days = days_from_civil(y, m, 1).checked_add(day.checked_sub(1)?)?;
    let ms = days
        .checked_mul(MS_PER_DAY)?
        .checked_add(hour.checked_mul(MS_PER_HOUR)?)?
        .checked_add(minute.checked_mul(MS_PER_MINUTE)?)?
        .checked_add(second.checked_mul(MS_PER_SECOND)?)?;
    in_range(ms)
}

/// Adds calendar months, keeping the time of day and clamping the day to the target month's length
/// (Jan 31 + 1 month = Feb 28 or 29), as Foundation's `Calendar.date(byAdding: .month, …)`.
pub(crate) fn add_months(ms: i64, months: i64) -> Option<i64> {
    let f = fields(ms);
    let total = f
        .year
        .checked_mul(12)?
        .checked_add(f.month - 1)?
        .checked_add(months)?;
    let (y, m) = (total.div_euclid(12), total.rem_euclid(12) + 1);
    if y.abs() > 300_000 {
        return None;
    }
    let day = f.day.min(days_in_month(y, m));
    let days = days_from_civil(y, m, day);
    days.checked_mul(MS_PER_DAY)?
        .checked_add(ms.rem_euclid(MS_PER_DAY))
        .and_then(in_range)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_dates_round_trip() {
        // 2026-11-09T08:30:00Z = 1 794 213 000 s, day 20 766 (reference values from Python's `datetime`).
        assert_eq!(days_from_civil(2026, 11, 9), 20_766);
        let f = fields(1_794_213_000_000);
        assert_eq!(
            (f.year, f.month, f.day, f.hour, f.minute),
            (2026, 11, 9, 8, 30)
        );
        assert_eq!(f.weekday, 2, "2026-11-09 is a Monday");
        assert_eq!(fields(0).weekday, 5, "1970-01-01 was a Thursday");
        assert_eq!(fields(-1).year, 1969);
    }

    #[test]
    fn lenient_fields_carry_like_foundation() {
        assert_eq!(lenient(2026, 13, 1, 0, 0, 0), lenient(2027, 1, 1, 0, 0, 0));
        assert_eq!(lenient(2026, 3, 0, 0, 0, 0), lenient(2026, 2, 28, 0, 0, 0));
        assert_eq!(lenient(i64::MAX, 1, 1, 0, 0, 0), None);
    }

    #[test]
    fn month_addition_clamps_the_day() {
        let jan31 = lenient(2024, 1, 31, 10, 0, 0).unwrap_or_default();
        assert_eq!(add_months(jan31, 1), lenient(2024, 2, 29, 10, 0, 0));
        assert_eq!(add_months(jan31, 13), lenient(2025, 2, 28, 10, 0, 0));
        assert_eq!(add_months(jan31, -2), lenient(2023, 11, 30, 10, 0, 0));
    }
}
