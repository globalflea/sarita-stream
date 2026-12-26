// Copyright (c) 2026 the Sarita project authors

//! Parsing date text with Unicode patterns, strictly and in UTC (no host time zone, locale or clock).

use std::sync::LazyLock;

use super::civil::{self, MS_PER_MINUTE};
use super::pattern::{MONTHS, Token, WEEKDAYS, tokenize};

/// The formats Swift's `BuiltInFunctions.toDate` tries, in its order: ISO 8601 with and without fractional
/// seconds (both requiring a zone), then the fixed UTC fallbacks.
const FALLBACKS: [&str; 9] = [
    "yyyy-MM-dd'T'HH:mm:ss.SX",
    "yyyy-MM-dd'T'HH:mm:ssX",
    "yyyy-MM-dd HH:mm:ss",
    "yyyy-MM-dd'T'HH:mm:ss",
    "yyyy-MM-dd",
    "yyyy/MM/dd HH:mm:ss",
    "yyyy/MM/dd",
    "MM/dd/yyyy",
    "dd-MM-yyyy",
];

static FALLBACK_TOKENS: LazyLock<Vec<Vec<Token>>> =
    LazyLock::new(|| FALLBACKS.iter().filter_map(|p| tokenize(p).ok()).collect());

/// Parses ISO 8601 or one of the fallback formats; `None` when nothing matches.
pub(crate) fn parse_any(text: &str) -> Option<i64> {
    let text = text.trim();
    FALLBACK_TOKENS
        .iter()
        .find_map(|tokens| parse(text, tokens).ok())
}

#[derive(Default)]
struct Parsed {
    year: Option<i64>,
    month: Option<i64>,
    day: Option<i64>,
    hour24: Option<i64>,
    hour12: Option<i64>,
    pm: Option<bool>,
    minute: Option<i64>,
    second: Option<i64>,
    millisecond: i64,
    offset_minutes: i64,
}

/// Parses the whole of `text` with `tokens`. Missing fields default to 1970-01-01 00:00:00 UTC.
pub(crate) fn parse(text: &str, tokens: &[Token]) -> Result<i64, String> {
    let mut rest = text;
    let mut p = Parsed::default();
    for (i, token) in tokens.iter().enumerate() {
        match token {
            Token::Literal(lit) => {
                rest = rest
                    .strip_prefix(lit.as_str())
                    .ok_or_else(|| format!("expected '{lit}'"))?;
            }
            Token::Field { letter, width } => {
                let adjacent = matches!(tokens.get(i + 1), Some(Token::Field { letter: l, width: w }) if is_numeric(*l, *w));
                rest = field(rest, *letter, *width, adjacent, &mut p)?;
            }
        }
    }
    if !rest.is_empty() {
        return Err(format!("unexpected trailing text '{rest}'"));
    }
    assemble(&p)
}

const fn is_numeric(letter: char, width: usize) -> bool {
    matches!(letter, 'y' | 'd' | 'H' | 'h' | 'm' | 's' | 'S')
        || (matches!(letter, 'M' | 'L') && width <= 2)
}

/// Reads digits: exactly `width` when another number follows directly, else 1 ..= `max`.
fn digits(
    rest: &str,
    width: usize,
    adjacent: bool,
    max: usize,
) -> Result<(i64, usize, &str), String> {
    let available = rest.bytes().take_while(u8::is_ascii_digit).count();
    let take = if adjacent {
        width
    } else {
        available.min(max.max(width))
    };
    if take == 0 || available < take {
        return Err("expected digits".into());
    }
    let (num, tail) = rest.split_at(take);
    let value = num.parse::<i64>().map_err(|e| e.to_string())?;
    Ok((value, take, tail))
}

fn field<'a>(
    rest: &'a str,
    letter: char,
    width: usize,
    adjacent: bool,
    p: &mut Parsed,
) -> Result<&'a str, String> {
    if is_numeric(letter, width) {
        if letter == 'y' && width == 2 {
            // ICU resolves two-digit years against a window around the current date: not deterministic.
            return Err("two-digit years ('yy') cannot be parsed".into());
        }
        let max = match letter {
            'y' | 'S' => 9,
            _ => 2,
        };
        let (value, taken, tail) = digits(rest, width, adjacent, max)?;
        match letter {
            'y' => p.year = Some(value),
            'M' | 'L' => p.month = Some(value),
            'd' => p.day = Some(value),
            'H' => p.hour24 = Some(value),
            'h' => p.hour12 = Some(value),
            'm' => p.minute = Some(value),
            's' => p.second = Some(value),
            _ => p.millisecond = fraction_ms(value, taken),
        }
        return Ok(tail);
    }
    match letter {
        'M' | 'L' => {
            let (index, tail) = name(rest, &MONTHS).ok_or("expected a month name")?;
            p.month = Some(index + 1);
            Ok(tail)
        }
        'E' => name(rest, &WEEKDAYS)
            .map(|(_, tail)| tail)
            .ok_or_else(|| "expected a weekday name".into()),
        'a' => {
            let upper = rest.get(..2).map(str::to_ascii_uppercase);
            p.pm = Some(match upper.as_deref() {
                Some("AM") => false,
                Some("PM") => true,
                _ => return Err("expected AM or PM".into()),
            });
            Ok(rest.get(2..).unwrap_or(""))
        }
        _ => zone(rest, p),
    }
}

/// Milliseconds from the digits of a fraction of a second (`5` → 500, `123456` → 123).
fn fraction_ms(value: i64, digits: usize) -> i64 {
    match digits {
        1 => value * 100,
        2 => value * 10,
        3 => value,
        n => value / 10_i64.pow(u32::try_from(n - 3).unwrap_or(0)),
    }
}

/// Matches a full English name or its three-letter abbreviation, ignoring case.
fn name<'a>(rest: &'a str, names: &[&str]) -> Option<(i64, &'a str)> {
    names.iter().zip(0_i64..).find_map(|(full, index)| {
        [*full, full.get(..3).unwrap_or(full)]
            .into_iter()
            .find_map(|candidate| {
                let head = rest.get(..candidate.len())?;
                head.eq_ignore_ascii_case(candidate)
                    .then(|| (index, rest.get(candidate.len()..).unwrap_or("")))
            })
    })
}

/// `Z`/`z`, or an optional `GMT`/`UTC` followed by `±HH`, `±HHMM` or `±HH:MM`.
fn zone<'a>(rest: &'a str, p: &mut Parsed) -> Result<&'a str, String> {
    if let Some(tail) = rest.strip_prefix(['Z', 'z']) {
        return Ok(tail);
    }
    let rest = rest
        .strip_prefix("GMT")
        .or_else(|| rest.strip_prefix("UTC"))
        .unwrap_or(rest);
    let sign = match rest.chars().next() {
        Some('+') => 1,
        Some('-') => -1,
        _ => return Err("expected a time zone".into()),
    };
    let (hours, _, tail) = digits(rest.get(1..).unwrap_or(""), 2, true, 2)?;
    let tail = tail.strip_prefix(':').unwrap_or(tail);
    let (minutes, tail) = match digits(tail, 2, true, 2) {
        Ok((m, _, t)) => (m, t),
        Err(_) => (0, tail),
    };
    if hours > 23 || minutes > 59 {
        return Err("time zone offset out of range".into());
    }
    p.offset_minutes = sign * (hours * 60 + minutes);
    Ok(tail)
}

fn assemble(p: &Parsed) -> Result<i64, String> {
    let year = p.year.unwrap_or(1970);
    let month = p.month.unwrap_or(1);
    let day = p.day.unwrap_or(1);
    let hour = match (p.hour24, p.hour12) {
        (Some(h), _) => h,
        (None, Some(h)) if (1..=12).contains(&h) => {
            h % 12 + if p.pm == Some(true) { 12 } else { 0 }
        }
        (None, Some(h)) => return Err(format!("hour {h} is outside 1–12")),
        (None, None) => 0,
    };
    let (minute, second) = (p.minute.unwrap_or(0), p.second.unwrap_or(0));
    if !(1..=12).contains(&month) || !(1..=civil::days_in_month(year, month)).contains(&day) {
        return Err(format!(
            "{year:04}-{month:02}-{day:02} is not a calendar date"
        ));
    }
    if hour > 23 || minute > 59 || second > 59 {
        return Err(format!(
            "{hour:02}:{minute:02}:{second:02} is not a time of day"
        ));
    }
    civil::lenient(year, month, day, hour, minute, second)
        .and_then(|ms| ms.checked_add(p.millisecond))
        .and_then(|ms| ms.checked_sub(p.offset_minutes * MS_PER_MINUTE))
        .and_then(civil::in_range)
        .ok_or_else(|| "date out of range".into())
}
