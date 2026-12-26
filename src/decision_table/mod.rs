// Copyright (c) 2026 the Sarita project authors

//! Tabular decision matrix compilation into executable GRL rule definitions.

pub mod compiler;
pub mod config;
pub mod csv_parser;
pub mod direct_headers;
pub mod template_compiler;

pub use compiler::DecisionTableCompiler;
pub use config::{DecisionTableConfiguration, DecisionTableHitPolicy};
pub use csv_parser::CSVParser;
pub use direct_headers::generate_grl_from_direct_headers;
pub use template_compiler::generate_grl_from_template;
