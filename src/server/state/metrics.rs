// Copyright (c) 2026 the Sarita project authors

//! Metrics collector providing Prometheus-compatible telemetry for rule evaluation.

#![allow(
    clippy::missing_panics_doc,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_precision_loss,
    clippy::format_push_string
)]

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

/// Aggregates performance counters and execution latencies across rule sessions.
#[derive(Default)]
pub struct EngineMetricsCollector {
    stateless_executions: AtomicU64,
    stateful_executions: AtomicU64,
    batch_executions: AtomicU64,
    failed_executions: AtomicU64,
    cancelled_executions: AtomicU64,
    total_cycles: AtomicU64,
    total_duration_micros: AtomicU64,
    ruleset_executions: Mutex<std::collections::HashMap<String, u64>>,
}

impl EngineMetricsCollector {
    /// Creates a new metrics collector.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Records the completion of an evaluation run.
    pub fn record_execution(
        &self,
        ruleset: &str,
        exec_type: &str,
        status: &str,
        cycles: u64,
        duration_secs: f64,
    ) {
        match exec_type {
            "stateless" => {
                self.stateless_executions.fetch_add(1, Ordering::Relaxed);
            }
            "stateful" => {
                self.stateful_executions.fetch_add(1, Ordering::Relaxed);
            }
            "batch" => {
                self.batch_executions.fetch_add(1, Ordering::Relaxed);
            }
            _ => {}
        }

        match status {
            "failed" => {
                self.failed_executions.fetch_add(1, Ordering::Relaxed);
            }
            "cancelled" => {
                self.cancelled_executions.fetch_add(1, Ordering::Relaxed);
            }
            _ => {}
        }

        self.total_cycles.fetch_add(cycles, Ordering::Relaxed);
        let micros = (duration_secs * 1_000_000.0) as u64;
        self.total_duration_micros
            .fetch_add(micros, Ordering::Relaxed);

        let mut map = self
            .ruleset_executions
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *map.entry(ruleset.to_string()).or_insert(0) += 1;
    }

    /// Renders all metrics in Prometheus text format (version 0.0.4).
    #[must_use]
    pub fn render_prometheus_text(&self, active_rulesets: usize, active_sessions: usize) -> String {
        let mut out = String::new();

        out.push_str("# HELP sarita_rulesets_loaded Number of compiled rulesets\n");
        out.push_str("# TYPE sarita_rulesets_loaded gauge\n");
        out.push_str(&format!("sarita_rulesets_loaded {active_rulesets}\n\n"));

        out.push_str("# HELP sarita_sessions_active Number of active rule sessions\n");
        out.push_str("# TYPE sarita_sessions_active gauge\n");
        out.push_str(&format!("sarita_sessions_active {active_sessions}\n\n"));

        let stateless = self.stateless_executions.load(Ordering::Relaxed);
        let stateful = self.stateful_executions.load(Ordering::Relaxed);
        let batch = self.batch_executions.load(Ordering::Relaxed);
        let failed = self.failed_executions.load(Ordering::Relaxed);
        let cancelled = self.cancelled_executions.load(Ordering::Relaxed);
        let total = stateless + stateful + batch;

        out.push_str("# HELP sarita_executions_total Total rule inference executions\n");
        out.push_str("# TYPE sarita_executions_total counter\n");
        out.push_str(&format!(
            "sarita_executions_total{{type=\"stateless\"}} {stateless}\n"
        ));
        out.push_str(&format!(
            "sarita_executions_total{{type=\"stateful\"}} {stateful}\n"
        ));
        out.push_str(&format!(
            "sarita_executions_total{{type=\"batch\"}} {batch}\n"
        ));
        out.push_str(&format!(
            "sarita_executions_total{{type=\"all\"}} {total}\n\n"
        ));

        out.push_str("# HELP sarita_execution_errors_total Total failed or cancelled executions\n");
        out.push_str("# TYPE sarita_execution_errors_total counter\n");
        out.push_str(&format!(
            "sarita_execution_errors_total{{status=\"failed\"}} {failed}\n"
        ));
        out.push_str(&format!(
            "sarita_execution_errors_total{{status=\"cancelled\"}} {cancelled}\n\n"
        ));

        let cycles = self.total_cycles.load(Ordering::Relaxed);
        out.push_str("# HELP sarita_cycles_total Total rule firing cycles executed\n");
        out.push_str("# TYPE sarita_cycles_total counter\n");
        out.push_str(&format!("sarita_cycles_total {cycles}\n\n"));

        let micros = self.total_duration_micros.load(Ordering::Relaxed);
        let secs = micros as f64 / 1_000_000.0;
        out.push_str(
            "# HELP sarita_execution_duration_seconds_total Cumulative inference execution time\n",
        );
        out.push_str("# TYPE sarita_execution_duration_seconds_total counter\n");
        out.push_str(&format!(
            "sarita_execution_duration_seconds_total {secs:.6}\n"
        ));

        out
    }
}
