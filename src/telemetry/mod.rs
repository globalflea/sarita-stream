// Copyright (c) 2026 the Sarita project authors

//! Comprehensive telemetry, execution tracing, and rule event observer subsystem.

pub mod builtins;
pub mod dispatcher;
pub mod event;
pub mod listener;
pub mod token;
pub mod trace;

pub use builtins::{AuditLoggerListener, FactWatcherListener, MetricsEventListener};
pub use dispatcher::TelemetryDispatcher;
pub use event::FactChangeEvent;
pub use listener::RuleEventListener;
pub use token::SubscriptionToken;
pub use trace::{ExecutionReport, RuleExecutionTrace};
