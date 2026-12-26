// Copyright (c) 2026 the Sarita project authors

//! Built-in standard functions and value methods callable from GRL expressions.
//!
//! Each topic module exposes a `FUNCTIONS` table; [`registry`] merges them into the one map behind
//! [`call_builtin`], [`is_builtin`] and [`builtin_names`]. Methods on values (`s.Trim()`) are in [`methods`].

pub mod args;
mod bessel;
pub mod builtins;
mod collections;
pub mod date;
mod json;
mod logging;
pub mod math;
pub mod math_ext;
mod math_float;
mod math_special;
pub mod methods;
mod regex_fns;
pub mod registry;
mod spatial_table;
pub mod string;

pub use builtins::array_contains;
pub use registry::{builtin_names, call_builtin, is_builtin};
