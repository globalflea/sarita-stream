// Copyright (c) 2026 the Sarita project authors

//! Regular-expression functions (`RegexMatch`, `RegexFind`, `RegexReplace`) for GRL expressions.
//!
//! Patterns go through [`SimpleRegex::cached`]: the `regex` crate matches in linear time with bounded
//! compiled size, unlike Swift's backtracking `NSRegularExpression`.

use crate::engine::expr_eval::pattern::SimpleRegex;
use crate::error::Result;
use crate::functions::args::{BuiltinEntry, require, text};
use crate::model::fact_value::FactValue;

/// Regular-expression built-ins by GRL name.
pub(crate) const FUNCTIONS: &[BuiltinEntry] = &[
    ("RegexMatch", regex_match),
    ("RegexFind", regex_find),
    ("RegexReplace", regex_replace),
];

/// `RegexMatch(text, pattern)`: `true` when the pattern matches anywhere in the text.
fn regex_match(args: &[FactValue]) -> Result<FactValue> {
    require(args, 2, "RegexMatch", "2 arguments: (text, pattern)")?;
    let (s, pat) = (text(args, 0, "RegexMatch")?, text(args, 1, "RegexMatch")?);
    Ok(FactValue::Boolean(SimpleRegex::cached(pat)?.is_match(s)))
}

/// `RegexFind(text, pattern)`: the first match, or null.
fn regex_find(args: &[FactValue]) -> Result<FactValue> {
    require(args, 2, "RegexFind", "2 arguments: (text, pattern)")?;
    let (s, pat) = (text(args, 0, "RegexFind")?, text(args, 1, "RegexFind")?);
    Ok(SimpleRegex::cached(pat)?
        .find(s)
        .map_or(FactValue::Null, |m| FactValue::String(m.to_owned())))
}

/// `RegexReplace(text, pattern, replacement)`: replaces every match; `$1` in the replacement refers to a
/// group and `\$` is a literal dollar, as in `NSRegularExpression` templates.
fn regex_replace(args: &[FactValue]) -> Result<FactValue> {
    require(
        args,
        3,
        "RegexReplace",
        "3 arguments: (text, pattern, replacement)",
    )?;
    let s = text(args, 0, "RegexReplace")?;
    let pat = text(args, 1, "RegexReplace")?;
    let template = to_rust_template(text(args, 2, "RegexReplace")?);
    Ok(FactValue::String(
        SimpleRegex::cached(pat)?.replace_all(s, &template),
    ))
}

/// Rewrites an `NSRegularExpression` template into `regex` crate syntax: `$12` → `${12}` (the crate would
/// read `$1a` as a group named `1a`), `\x` → literal `x`, and a `$` not followed by a digit → `$$`.
fn to_rust_template(template: &str) -> String {
    let mut out = String::with_capacity(template.len() + 8);
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next() {
                Some('$') => out.push_str("$$"),
                Some(other) => out.push(other),
                None => out.push('\\'),
            },
            '$' if chars.peek().is_some_and(char::is_ascii_digit) => {
                out.push_str("${");
                while let Some(d) = chars.next_if(char::is_ascii_digit) {
                    out.push(d);
                }
                out.push('}');
            }
            '$' => out.push_str("$$"),
            other => out.push(other),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::to_rust_template;

    #[test]
    fn templates_translate_groups_escapes_and_lone_dollars() {
        assert_eq!(to_rust_template("$1a"), "${1}a");
        assert_eq!(to_rust_template("<$12>"), "<${12}>");
        assert_eq!(to_rust_template(r"\$1 costs $"), "$$1 costs $$");
        assert_eq!(to_rust_template(r"a\\b"), r"a\b");
    }
}
