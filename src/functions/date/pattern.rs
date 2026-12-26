// Copyright (c) 2026 the Sarita project authors

//! Unicode (ICU / `DateFormatter`) date patterns: tokenizing and formatting, in UTC with English names.
//!
//! Supported letters: `y` (year; `yy` = two digits), `M`/`L` (month; 3 = `Nov`, 4 = `November`), `d`, `H`
//! (0–23), `h` (1–12), `a` (`AM`/`PM`), `m`, `s`, `S` (fraction of a second), `E` (weekday; 1–3 = `Mon`,
//! 4 = `Monday`), and the zone letters `Z`, `X`, `x` (always UTC). Text in single quotes is literal, `''` is a
//! quote. Any other ASCII letter is an error instead of being copied silently.

use std::fmt::Write as _;

use super::civil::Fields;

pub(crate) const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];
pub(crate) const WEEKDAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];

/// One element of a parsed pattern.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Token {
    /// A pattern letter repeated `width` times.
    Field { letter: char, width: usize },
    /// Text copied as is.
    Literal(String),
}

/// Splits a pattern into tokens; an unknown letter or an unterminated quote is an error message.
pub(crate) fn tokenize(pattern: &str) -> Result<Vec<Token>, String> {
    let mut tokens = Vec::new();
    let mut chars = pattern.chars().peekable();
    while let Some(c) = chars.next() {
        if c.is_ascii_alphabetic() {
            if !"yMLdHhamsSEZXx".contains(c) {
                return Err(format!("unsupported pattern letter '{c}'"));
            }
            let mut width = 1;
            while chars.next_if_eq(&c).is_some() {
                width += 1;
            }
            tokens.push(Token::Field { letter: c, width });
        } else if c == '\'' {
            if chars.next_if_eq(&'\'').is_some() {
                push_literal(&mut tokens, '\'');
                continue;
            }
            loop {
                match chars.next() {
                    None => return Err("unterminated quote in pattern".into()),
                    Some('\'') if chars.next_if_eq(&'\'').is_some() => {
                        push_literal(&mut tokens, '\'');
                    }
                    Some('\'') => break,
                    Some(q) => push_literal(&mut tokens, q),
                }
            }
        } else {
            push_literal(&mut tokens, c);
        }
    }
    Ok(tokens)
}

fn push_literal(tokens: &mut Vec<Token>, c: char) {
    if let Some(Token::Literal(s)) = tokens.last_mut() {
        s.push(c);
    } else {
        tokens.push(Token::Literal(c.to_string()));
    }
}

/// Formats calendar fields with tokens from [`tokenize`].
pub(crate) fn format(f: &Fields, tokens: &[Token]) -> String {
    let mut out = String::new();
    for token in tokens {
        match token {
            Token::Literal(s) => out.push_str(s),
            Token::Field { letter, width } => format_field(&mut out, f, *letter, *width),
        }
    }
    out
}

fn pad(out: &mut String, value: i64, width: usize) {
    let _ = write!(out, "{value:0width$}");
}

fn name(out: &mut String, full: &str, width: usize) {
    match width {
        1..=3 => out.extend(full.chars().take(3)),
        4 => out.push_str(full),
        _ => out.extend(full.chars().take(1)),
    }
}

fn format_field(out: &mut String, f: &Fields, letter: char, width: usize) {
    let month_name = MONTHS
        .get(usize::try_from(f.month - 1).unwrap_or(0))
        .copied()
        .unwrap_or("");
    let day_name = WEEKDAYS
        .get(usize::try_from(f.weekday - 1).unwrap_or(0))
        .copied()
        .unwrap_or("");
    match letter {
        'y' if width == 2 => pad(out, f.year.rem_euclid(100), 2),
        'y' => pad(out, f.year, width),
        'M' | 'L' if width >= 3 => name(out, month_name, width),
        'M' | 'L' => pad(out, f.month, width),
        'd' => pad(out, f.day, width),
        'H' => pad(out, f.hour, width),
        'h' => pad(out, (f.hour + 11) % 12 + 1, width),
        'a' => out.push_str(if f.hour < 12 { "AM" } else { "PM" }),
        'm' => pad(out, f.minute, width),
        's' => pad(out, f.second, width),
        'S' => {
            let digits = format!("{:03}", f.millisecond);
            out.extend(digits.chars().chain(std::iter::repeat('0')).take(width));
        }
        'E' => name(out, day_name, width),
        'Z' => out.push_str(match width {
            4 => "GMT",
            5 => "Z",
            _ => "+0000",
        }),
        'X' => out.push('Z'),
        _ => out.push_str(match width {
            1 => "+00",
            2 | 4 => "+0000",
            _ => "+00:00",
        }),
    }
}
