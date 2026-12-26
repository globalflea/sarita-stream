// Copyright (c) 2026 the Sarita project authors
//
// Derived from the Grule Rule Engine (https://github.com/hyperjumptech/grule-rule-engine),
// Copyright hyperjumptech/grule-rule-engine Authors, Copyright 2019 hyperjump.tech, Apache-2.0 (LICENSE).
// Changed: rewritten in Rust (by way of Swift), with a different parser and an extended language.

//! Regular expression and SQL `LIKE` pattern matching engine backed by the `regex` crate.

use crate::error::{Result, StreamError};
use regex::{Regex, RegexBuilder};
use std::collections::{HashMap, VecDeque};
use std::sync::{LazyLock, Mutex};

const MAX_REGEX_SIZE_LIMIT: usize = 1 << 20;
const MAX_DFA_SIZE_LIMIT: usize = 1 << 20;
/// Number of compiled patterns kept by [`SimpleRegex::cached`] (oldest evicted first).
const CACHE_CAPACITY: usize = 256;

static CACHE: LazyLock<Mutex<RegexCache>> = LazyLock::new(Mutex::default);

#[derive(Default)]
struct RegexCache {
    map: HashMap<String, SimpleRegex>,
    order: VecDeque<String>,
}

impl RegexCache {
    fn insert(&mut self, pat: &str, re: &SimpleRegex) {
        if self.map.contains_key(pat) {
            return;
        }
        if self.order.len() >= CACHE_CAPACITY {
            if let Some(oldest) = self.order.pop_front() {
                self.map.remove(&oldest);
            }
        }
        self.order.push_back(pat.to_owned());
        self.map.insert(pat.to_owned(), re.clone());
    }
}

/// A compiled pattern matcher with ReDoS-safe size limits.
#[derive(Debug, Clone)]
pub struct SimpleRegex {
    inner: Option<Regex>,
}

impl SimpleRegex {
    /// Compiles a regular expression pattern with bounded memory limits.
    ///
    /// # Errors
    ///
    /// Returns [`StreamError::EvaluationError`] if the pattern syntax is invalid or exceeds limits.
    pub fn try_compile(pat: &str) -> Result<Self> {
        let re = RegexBuilder::new(pat)
            .size_limit(MAX_REGEX_SIZE_LIMIT)
            .dfa_size_limit(MAX_DFA_SIZE_LIMIT)
            .build()
            .map_err(|e| {
                StreamError::EvaluationError(format!("Invalid regex pattern '{pat}': {e}"))
            })?;
        Ok(Self { inner: Some(re) })
    }

    /// Compiles a pattern like [`Self::try_compile`], through a process-wide cache of the
    /// [`CACHE_CAPACITY`] most recently compiled patterns, so rules that match on every input do not
    /// recompile. A poisoned cache lock only bypasses the cache.
    ///
    /// # Errors
    ///
    /// Returns [`StreamError::EvaluationError`] if the pattern syntax is invalid or exceeds limits.
    pub fn cached(pat: &str) -> Result<Self> {
        if let Ok(cache) = CACHE.lock() {
            if let Some(re) = cache.map.get(pat) {
                return Ok(re.clone());
            }
        }
        let re = Self::try_compile(pat)?;
        if let Ok(mut cache) = CACHE.lock() {
            cache.insert(pat, &re);
        }
        Ok(re)
    }

    /// Compiles a pattern string into a [`SimpleRegex`].
    ///
    /// If the pattern is not valid regular expression syntax, falls back to a non-matching
    /// pattern or literal escaped match when appropriate. Prefer [`Self::try_compile`] when
    /// propagating errors.
    #[must_use]
    pub fn compile(pat: &str) -> Self {
        match Self::try_compile(pat) {
            Ok(re) => re,
            Err(_) => Self { inner: None },
        }
    }

    /// Compiles a SQL `LIKE` pattern (`%` for zero-or-more characters, `_` for a single character)
    /// into an anchored [`SimpleRegex`].
    ///
    /// # Errors
    ///
    /// Returns [`StreamError::EvaluationError`] if the converted regex exceeds size limits.
    pub fn compile_like(like_pat: &str) -> Result<Self> {
        let regex_str = like_to_regex(like_pat);
        Self::try_compile(&regex_str)
    }

    /// Tests whether the text matches the pattern.
    #[must_use]
    pub fn is_match(&self, text: &str) -> bool {
        self.inner.as_ref().is_some_and(|re| re.is_match(text))
    }

    /// Returns the first matched substring if present.
    #[must_use]
    pub fn find<'a>(&self, text: &'a str) -> Option<&'a str> {
        self.inner
            .as_ref()
            .and_then(|re| re.find(text))
            .map(|m| m.as_str())
    }

    /// Replaces all matches in `text` with `replacement`.
    #[must_use]
    pub fn replace_all(&self, text: &str, replacement: &str) -> String {
        match &self.inner {
            Some(re) => re.replace_all(text, replacement).into_owned(),
            None => text.to_owned(),
        }
    }
}

/// Converts a SQL `LIKE` pattern into an anchored regular expression string.
///
/// Supports `\%` and `\_` escape sequences, `%` for `.*`, and `_` for `.`.
#[must_use]
pub fn like_to_regex(like_pat: &str) -> String {
    let mut out = String::with_capacity(like_pat.len() * 2 + 4);
    out.push('^');
    let mut chars = like_pat.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' {
            if let Some(&next) = chars.peek() {
                if next == '%' || next == '_' || next == '\\' {
                    chars.next();
                    out.push_str(&regex::escape(&next.to_string()));
                    continue;
                }
            }
            out.push_str("\\\\");
        } else if ch == '%' {
            out.push_str("(?s:.*)");
        } else if ch == '_' {
            out.push_str("(?s:.)");
        } else {
            out.push_str(&regex::escape(&ch.to_string()));
        }
    }
    out.push('$');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pattern_matching_cases() {
        let re = SimpleRegex::compile(".*@corp\\.x$");
        assert!(re.is_match("alice@corp.x"));
        assert!(re.is_match("bob@corp.x"));
        assert!(!re.is_match("alice@corp.y"));
        assert!(!re.is_match("alice@corp.x.z"));

        let re_anchored = SimpleRegex::compile("^abc+d?$");
        assert!(re_anchored.is_match("abcd"));
        assert!(re_anchored.is_match("abccd"));
        assert!(re_anchored.is_match("abc"));
        assert!(!re_anchored.is_match("ab"));
    }

    #[test]
    fn full_regex_classes_and_alternation() {
        let digits = SimpleRegex::try_compile(r"^\d+$").unwrap();
        assert!(digits.is_match("12345"));
        assert!(!digits.is_match("123a5"));

        let code = SimpleRegex::try_compile(r"^[A-Z]{2,4}-\d{3}$").unwrap();
        assert!(code.is_match("US-100"));
        assert!(code.is_match("ABCD-999"));
        assert!(!code.is_match("A-100"));

        let alt = SimpleRegex::try_compile(r"\b(foo|bar)\b").unwrap();
        assert!(alt.is_match("hello foo world"));
        assert!(alt.is_match("bar!"));
        assert!(!alt.is_match("foobar"));
    }

    #[test]
    fn sql_like_pattern_conversion() {
        let like = SimpleRegex::compile_like("INV-%_2026").unwrap();
        assert!(like.is_match("INV-001A2026"));
        assert!(!like.is_match("INV-2026"));
    }
}
