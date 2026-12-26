// Copyright (c) 2026 the Sarita project authors

//! GRL built-in function bindings for [`EventStream`] windows, patterns, joins, and watermarks.

use crate::cep::event::RuleEvent;
use crate::cep::join::TemporalJoinCoordinator;
use crate::cep::pattern::{PatternMatch, PatternMatcher};
use crate::cep::watermark::Watermark;
use crate::cep::window::WindowSnapshot;
use crate::model::data_context::DataContext;
use crate::model::fact_value::FactValue;
use std::collections::HashMap;
use std::sync::{Arc, PoisonError, RwLock};
use std::time::SystemTime;

/// Thread-safe shared state snapshot exposed to GRL built-in functions during rule execution.
#[derive(Default)]
pub(crate) struct StreamSharedState {
    pub window_snapshots: HashMap<String, WindowSnapshot>,
    pub window_events: HashMap<String, Vec<RuleEvent>>,
    pub patterns: HashMap<String, Arc<PatternMatcher>>,
    pub joins: HashMap<String, Arc<TemporalJoinCoordinator>>,
    pub current_watermark: Option<Watermark>,
    pub last_event_timestamp: Option<SystemTime>,
    pub dead_letter_count: u64,
    pub emitted_events: Vec<RuleEvent>,
    pub next_emitted_id: u64,
}

impl StreamSharedState {
    fn watermark_secs(&self) -> f64 {
        self.current_watermark
            .and_then(|wm| wm.timestamp.duration_since(SystemTime::UNIX_EPOCH).ok())
            .map_or(0.0, |d| d.as_secs_f64())
    }

    fn watermark_lag_secs(&self) -> f64 {
        let (Some(last_ts), Some(wm)) = (self.last_event_timestamp, self.current_watermark) else {
            return 0.0;
        };
        last_ts
            .duration_since(wm.timestamp)
            .map_or(0.0, |d| d.as_secs_f64())
    }

    fn field_values(&self, window_id: &str, field: &str) -> Vec<f64> {
        self.window_events
            .get(window_id)
            .map(|events| events.iter().filter_map(|ev| ev.double(field)).collect())
            .unwrap_or_default()
    }

    fn variance(&self, window_id: &str, field: &str) -> f64 {
        let vals = self.field_values(window_id, field);
        if vals.is_empty() {
            return 0.0;
        }
        #[allow(clippy::cast_precision_loss)]
        let n = vals.len() as f64;
        let mean = vals.iter().sum::<f64>() / n;
        vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n
    }

    fn percentile(&self, window_id: &str, field: &str, raw_p: f64) -> f64 {
        let mut vals = self.field_values(window_id, field);
        if vals.is_empty() {
            return 0.0;
        }
        vals.sort_by(f64::total_cmp);
        let p = if raw_p > 1.0 {
            (raw_p / 100.0).clamp(0.0, 1.0)
        } else {
            raw_p.clamp(0.0, 1.0)
        };
        #[allow(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss
        )]
        let idx = ((vals.len() - 1) as f64 * p).round() as usize;
        vals.get(idx).copied().unwrap_or(0.0)
    }

    fn latest_pattern_match(&self, pattern_id: Option<&str>) -> Option<PatternMatch> {
        if let Some(pid) = pattern_id {
            self.patterns.get(pid).and_then(|m| m.latest_match())
        } else {
            self.patterns.values().find_map(|m| m.latest_match())
        }
    }
}

fn arg_str(args: &[FactValue], index: usize) -> String {
    args.get(index)
        .and_then(FactValue::as_str)
        .unwrap_or_default()
        .to_string()
}

fn bind_read<F>(
    ctx: &mut DataContext,
    shared: &Arc<RwLock<StreamSharedState>>,
    names: &[&str],
    func: F,
) where
    F: Fn(&StreamSharedState, &[FactValue]) -> FactValue + Send + Sync + 'static,
{
    let f = Arc::new(func);
    for &name in names {
        let st = Arc::clone(shared);
        let f_clone = Arc::clone(&f);
        ctx.register_function(name, move |args| {
            let guard = st.read().unwrap_or_else(PoisonError::into_inner);
            Ok(f_clone(&guard, args))
        });
    }
}

/// Registers all GRL CEP window, pattern, join, watermark, and emit built-in functions onto `context`.
pub(crate) fn register_cep_functions(
    shared: &Arc<RwLock<StreamSharedState>>,
    context: &mut DataContext,
) {
    register_window_functions(shared, context);
    register_pattern_functions(shared, context);
    register_join_and_telemetry_functions(shared, context);
}

fn register_window_functions(shared: &Arc<RwLock<StreamSharedState>>, context: &mut DataContext) {
    bind_read(
        context,
        shared,
        &["CEPWindowCount", "WindowCount"],
        |st, a| {
            let c = st
                .window_snapshots
                .get(&arg_str(a, 0))
                .map_or(0, |s| s.count);
            FactValue::Integer(i64::try_from(c).unwrap_or(i64::MAX))
        },
    );
    bind_read(context, shared, &["CEPWindowSum", "WindowSum"], |st, a| {
        let v = st
            .window_snapshots
            .get(&arg_str(a, 0))
            .and_then(|s| s.sums.get(&arg_str(a, 1)).copied())
            .unwrap_or(0.0);
        FactValue::Real(v)
    });
    bind_read(context, shared, &["CEPWindowAvg", "WindowAvg"], |st, a| {
        let v = st
            .window_snapshots
            .get(&arg_str(a, 0))
            .and_then(|s| s.averages.get(&arg_str(a, 1)).copied())
            .unwrap_or(0.0);
        FactValue::Real(v)
    });
    bind_read(context, shared, &["CEPWindowMin", "WindowMin"], |st, a| {
        let v = st
            .window_snapshots
            .get(&arg_str(a, 0))
            .and_then(|s| s.minimums.get(&arg_str(a, 1)).copied())
            .unwrap_or(0.0);
        FactValue::Real(v)
    });
    bind_read(context, shared, &["CEPWindowMax", "WindowMax"], |st, a| {
        let v = st
            .window_snapshots
            .get(&arg_str(a, 0))
            .and_then(|s| s.maximums.get(&arg_str(a, 1)).copied())
            .unwrap_or(0.0);
        FactValue::Real(v)
    });
    bind_read(
        context,
        shared,
        &["CEPWindowVariance", "WindowVariance"],
        |st, a| FactValue::Real(st.variance(&arg_str(a, 0), &arg_str(a, 1))),
    );
    bind_read(
        context,
        shared,
        &["CEPWindowStdDev", "WindowStdDev"],
        |st, a| FactValue::Real(st.variance(&arg_str(a, 0), &arg_str(a, 1)).sqrt()),
    );
    bind_read(
        context,
        shared,
        &["CEPWindowFirst", "WindowFirst"],
        |st, a| {
            let Some(first) = st.window_events.get(&arg_str(a, 0)).and_then(|v| v.first()) else {
                return FactValue::Null;
            };
            if a.len() >= 2 {
                first
                    .get(&arg_str(a, 1))
                    .cloned()
                    .unwrap_or(FactValue::Null)
            } else {
                first.to_fact_value()
            }
        },
    );
    bind_read(
        context,
        shared,
        &["CEPWindowLast", "WindowLast"],
        |st, a| {
            let Some(last) = st.window_events.get(&arg_str(a, 0)).and_then(|v| v.last()) else {
                return FactValue::Null;
            };
            if a.len() >= 2 {
                last.get(&arg_str(a, 1)).cloned().unwrap_or(FactValue::Null)
            } else {
                last.to_fact_value()
            }
        },
    );
    bind_read(
        context,
        shared,
        &["CEPWindowPercentile", "WindowPercentile"],
        |st, a| {
            let p = a.get(2).and_then(FactValue::as_f64).unwrap_or(0.5);
            FactValue::Real(st.percentile(&arg_str(a, 0), &arg_str(a, 1), p))
        },
    );
    bind_read(
        context,
        shared,
        &["CEPWindowEvents", "WindowEvents"],
        |st, a| {
            let arr = st
                .window_events
                .get(&arg_str(a, 0))
                .map(|evts| evts.iter().map(RuleEvent::to_fact_value).collect())
                .unwrap_or_default();
            FactValue::Array(arr)
        },
    );
}

fn register_pattern_functions(shared: &Arc<RwLock<StreamSharedState>>, context: &mut DataContext) {
    bind_read(
        context,
        shared,
        &["CEPPatternMatchCount", "PatternMatchCount"],
        |st, a| {
            let count: usize = if a.is_empty() {
                st.patterns.values().map(|m| m.match_count()).sum()
            } else {
                st.patterns
                    .get(&arg_str(a, 0))
                    .map_or(0, |m| m.match_count())
            };
            FactValue::Integer(i64::try_from(count).unwrap_or(i64::MAX))
        },
    );
    bind_read(
        context,
        shared,
        &["CEPHasPatternMatch", "HasPatternMatch"],
        |st, a| {
            FactValue::Boolean(
                st.patterns
                    .get(&arg_str(a, 0))
                    .is_some_and(|m| m.match_count() > 0),
            )
        },
    );
    bind_read(
        context,
        shared,
        &["CEPLatestPatternMatch", "LatestPatternMatch"],
        |st, a| {
            let pid = (!a.is_empty()).then(|| arg_str(a, 0));
            st.latest_pattern_match(pid.as_deref())
                .map_or(FactValue::Null, |m| m.to_fact_value())
        },
    );
    bind_read(
        context,
        shared,
        &["CEPClearPatternMatches", "ClearPatternMatches"],
        |st, a| {
            if let Some(m) = st.patterns.get(&arg_str(a, 0)) {
                m.clear_matches();
            }
            FactValue::Boolean(true)
        },
    );
    bind_read(
        context,
        shared,
        &["CEPPatternEventDouble", "PatternEventDouble"],
        |st, a| {
            let val = st
                .latest_pattern_match(Some(&arg_str(a, 0)))
                .and_then(|m| {
                    m.event(&arg_str(a, 1))
                        .and_then(|e| e.double(&arg_str(a, 2)))
                })
                .unwrap_or(0.0);
            FactValue::Real(val)
        },
    );
    bind_read(
        context,
        shared,
        &["CEPPatternEventString", "PatternEventString"],
        |st, a| {
            let val = st
                .latest_pattern_match(Some(&arg_str(a, 0)))
                .and_then(|m| {
                    m.event(&arg_str(a, 1))
                        .and_then(|e| e.string(&arg_str(a, 2)).map(str::to_string))
                })
                .unwrap_or_default();
            FactValue::String(val)
        },
    );
}

fn register_join_and_telemetry_functions(
    shared: &Arc<RwLock<StreamSharedState>>,
    context: &mut DataContext,
) {
    bind_read(
        context,
        shared,
        &["CEPJoinMatchCount", "JoinMatchCount"],
        |st, a| {
            let count: u64 = if a.is_empty() {
                st.joins.values().map(|j| j.matches_count()).sum()
            } else {
                st.joins
                    .get(&arg_str(a, 0))
                    .map_or(0, |j| j.matches_count())
            };
            FactValue::Integer(i64::try_from(count).unwrap_or(i64::MAX))
        },
    );
    bind_read(
        context,
        shared,
        &["CEPJoinMatched", "JoinMatched"],
        |st, a| {
            FactValue::Boolean(
                st.joins
                    .get(&arg_str(a, 0))
                    .is_some_and(|j| j.matches_count() > 0),
            )
        },
    );
    bind_read(
        context,
        shared,
        &["CEPWatermark", "CurrentWatermark"],
        |st, _| FactValue::Real(st.watermark_secs()),
    );
    bind_read(
        context,
        shared,
        &["CEPWatermarkLag", "WatermarkLag"],
        |st, _| FactValue::Real(st.watermark_lag_secs()),
    );
    bind_read(
        context,
        shared,
        &["CEPDeadLetterCount", "CEPLateEventCount", "LateEventCount"],
        |st, _| FactValue::Integer(i64::try_from(st.dead_letter_count).unwrap_or(i64::MAX)),
    );

    for name in ["CEPEmitEvent", "EmitEvent"] {
        let st = Arc::clone(shared);
        context.register_function(name, move |args| {
            let mut guard = st.write().unwrap_or_else(PoisonError::into_inner);
            guard.next_emitted_id += 1;
            let id = format!("emitted_{}", guard.next_emitted_id);
            let event_type = arg_str(args, 0);
            let mut payload = HashMap::new();
            if let Some(FactValue::Object(map)) = args.get(1) {
                payload.clone_from(map);
            } else {
                let mut idx = 1;
                while idx + 1 < args.len() {
                    if let Some(v) = args.get(idx + 1) {
                        payload.insert(arg_str(args, idx), v.clone());
                    }
                    idx += 2;
                }
            }
            let ts = guard.last_event_timestamp.unwrap_or(SystemTime::UNIX_EPOCH);
            guard
                .emitted_events
                .push(RuleEvent::new(id, "emitted", event_type, ts, payload));
            Ok(FactValue::Boolean(true))
        });
    }
}
