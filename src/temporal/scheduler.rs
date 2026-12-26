// Copyright (c) 2026 the Sarita project authors

//! Asynchronous and virtual timer scheduling engine for rules and alarms.

use super::clock::{RuleClock, SystemClock};
use super::entry::{RuleTimerEntry, parse_timer_args};
use crate::error::{Result, StreamError};
use crate::model::data_context::DataContext;
use crate::model::fact_value::FactValue;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Duration;

struct ActiveTimer {
    entry: RuleTimerEntry,
    cancel_flag: Arc<AtomicBool>,
    _handle: Option<JoinHandle<()>>,
}

type TimerCallback = Arc<dyn Fn(&RuleTimerEntry) + Send + Sync>;

/// Manages asynchronous rule timers, alarms, and periodic watchdogs.
#[derive(Clone)]
pub struct RuleTimerScheduler {
    clock: Arc<dyn RuleClock>,
    timers: Arc<Mutex<HashMap<String, ActiveTimer>>>,
    active_ids: Arc<Mutex<HashSet<String>>>,
    on_timer_fired: Arc<Mutex<Option<TimerCallback>>>,
}

impl Default for RuleTimerScheduler {
    fn default() -> Self {
        Self::new(Arc::new(SystemClock::new()))
    }
}

impl RuleTimerScheduler {
    /// Creates a scheduler driven by the provided [`RuleClock`].
    #[must_use]
    pub fn new(clock: Arc<dyn RuleClock>) -> Self {
        Self {
            clock,
            timers: Arc::new(Mutex::new(HashMap::new())),
            active_ids: Arc::new(Mutex::new(HashSet::new())),
            on_timer_fired: Arc::new(Mutex::new(None)),
        }
    }

    /// Configures the callback invoked whenever any timer expires.
    pub fn set_on_timer_fired<F>(&self, callback: F)
    where
        F: Fn(&RuleTimerEntry) + Send + Sync + 'static,
    {
        *self
            .on_timer_fired
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(Arc::new(callback));
    }

    fn register_active_timer(
        &self,
        timer_id: String,
        entry: RuleTimerEntry,
        cancel_flag: Arc<AtomicBool>,
        handle: JoinHandle<()>,
    ) {
        self.active_ids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(timer_id.clone());
        self.timers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                timer_id,
                ActiveTimer {
                    entry,
                    cancel_flag,
                    _handle: Some(handle),
                },
            );
    }

    /// Arms a one-shot timer with a unique identifier and delay.
    pub fn set_timer(&self, id: impl Into<String>, delay: Duration, event_type: impl Into<String>) {
        let timer_id = id.into();
        let _ = self.cancel_timer(&timer_id);

        let now = self.clock.now();
        let entry =
            RuleTimerEntry::new(timer_id.clone(), delay, event_type, false, now, now + delay);

        let cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel_clone = Arc::clone(&cancel_flag);
        let clock = Arc::clone(&self.clock);
        let scheduler_weak = self.downgrade();
        let id_for_task = timer_id.clone();
        let entry_for_task = entry.clone();

        let handle = std::thread::spawn(move || {
            clock.sleep(delay);
            if !cancel_clone.load(Ordering::Acquire) {
                if let Some(sched) = scheduler_weak.upgrade() {
                    sched.timer_did_expire(&id_for_task, &entry_for_task);
                }
            }
        });

        self.register_active_timer(timer_id, entry, cancel_flag, handle);
    }

    /// Arms a periodic recurring timer (the duration must be positive).
    ///
    /// # Errors
    /// Returns [`StreamError::EvaluationError`] if interval is zero.
    pub fn set_interval(
        &self,
        id: impl Into<String>,
        interval: Duration,
        event_type: impl Into<String>,
    ) -> Result<()> {
        if interval == Duration::ZERO {
            return Err(StreamError::EvaluationError(
                "Timer interval must be strictly positive (> 0)".into(),
            ));
        }

        let timer_id = id.into();
        let _ = self.cancel_timer(&timer_id);

        let now = self.clock.now();
        let entry = RuleTimerEntry::new(
            timer_id.clone(),
            interval,
            event_type,
            true,
            now,
            now + interval,
        );

        let cancel_flag = Arc::new(AtomicBool::new(false));
        let cancel_clone = Arc::clone(&cancel_flag);
        let clock = Arc::clone(&self.clock);
        let scheduler_weak = self.downgrade();
        let id_for_task = timer_id.clone();
        let mut entry_for_task = entry.clone();

        let handle = std::thread::spawn(move || {
            while !cancel_clone.load(Ordering::Acquire) {
                clock.sleep(interval);
                if cancel_clone.load(Ordering::Acquire) {
                    break;
                }
                entry_for_task.fires_at = clock.now() + interval;
                let Some(sched) = scheduler_weak.upgrade() else {
                    break;
                };
                sched.timer_did_expire(&id_for_task, &entry_for_task);
            }
        });

        self.register_active_timer(timer_id, entry, cancel_flag, handle);
        Ok(())
    }

    /// Cancels an active timer by ID.
    #[must_use]
    pub fn cancel_timer(&self, id: &str) -> bool {
        self.active_ids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
        let removed = self
            .timers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
        if let Some(timer) = removed {
            timer.cancel_flag.store(true, Ordering::Release);
            true
        } else {
            false
        }
    }

    /// Cancels all active timers.
    pub fn cancel_all(&self) {
        self.active_ids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        for (_, timer) in self
            .timers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .drain()
        {
            timer.cancel_flag.store(true, Ordering::Release);
        }
    }

    /// Checks if a timer is currently armed.
    #[must_use]
    pub fn is_timer_active(&self, id: &str) -> bool {
        self.active_ids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(id)
    }

    /// Returns list of all active timer IDs.
    #[must_use]
    pub fn active_timer_ids(&self) -> Vec<String> {
        self.active_ids
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .cloned()
            .collect()
    }

    /// Returns the metadata entry for an active timer, if present.
    #[must_use]
    pub fn get_entry(&self, id: &str) -> Option<RuleTimerEntry> {
        self.timers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(id)
            .map(|t| t.entry.clone())
    }

    /// Asserts a timer expiration event fact into the provided [`DataContext`].
    pub fn assert_into_context(&self, entry: &RuleTimerEntry, context: &mut DataContext) {
        context.insert("Event", entry.as_event_fact());
    }

    /// Registers GRL built-in timer functions (`SetTimer`, `SetInterval`, `CancelTimer`, `IsTimerActive`)
    /// onto `context` so rule conditions and actions can schedule and query timers directly.
    pub fn attach_to_context(&self, context: &mut DataContext) {
        let sched_set = self.clone();
        context.register_function("SetTimer", move |args| {
            let (id, dur, ev) = parse_timer_args(args, "SetTimer")?;
            sched_set.set_timer(id, dur, ev);
            Ok(FactValue::Boolean(true))
        });

        let sched_int = self.clone();
        context.register_function("SetInterval", move |args| {
            let (id, dur, ev) = parse_timer_args(args, "SetInterval")?;
            sched_int.set_interval(id, dur, ev)?;
            Ok(FactValue::Boolean(true))
        });

        let sched_cancel = self.clone();
        context.register_function("CancelTimer", move |args| {
            let id = args.first().and_then(FactValue::as_str).ok_or_else(|| {
                StreamError::EvaluationError("CancelTimer requires timer ID string".into())
            })?;
            Ok(FactValue::Boolean(sched_cancel.cancel_timer(id)))
        });

        let sched_active = self.clone();
        context.register_function("IsTimerActive", move |args| {
            let id = args.first().and_then(FactValue::as_str).ok_or_else(|| {
                StreamError::EvaluationError("IsTimerActive requires timer ID string".into())
            })?;
            Ok(FactValue::Boolean(sched_active.is_timer_active(id)))
        });
    }

    fn timer_did_expire(&self, id: &str, entry: &RuleTimerEntry) {
        if !entry.is_repeating {
            self.active_ids
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(id);
            self.timers
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .remove(id);
        }

        let callback = self
            .on_timer_fired
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        if let Some(cb) = callback {
            cb(entry);
        }
    }

    fn downgrade(&self) -> WeakRuleTimerScheduler {
        WeakRuleTimerScheduler {
            clock: Arc::downgrade(&self.clock),
            timers: Arc::downgrade(&self.timers),
            active_ids: Arc::downgrade(&self.active_ids),
            on_timer_fired: Arc::downgrade(&self.on_timer_fired),
        }
    }
}

struct WeakRuleTimerScheduler {
    clock: std::sync::Weak<dyn RuleClock>,
    timers: std::sync::Weak<Mutex<HashMap<String, ActiveTimer>>>,
    active_ids: std::sync::Weak<Mutex<HashSet<String>>>,
    on_timer_fired: std::sync::Weak<Mutex<Option<TimerCallback>>>,
}

impl WeakRuleTimerScheduler {
    fn upgrade(&self) -> Option<RuleTimerScheduler> {
        Some(RuleTimerScheduler {
            clock: self.clock.upgrade()?,
            timers: self.timers.upgrade()?,
            active_ids: self.active_ids.upgrade()?,
            on_timer_fired: self.on_timer_fired.upgrade()?,
        })
    }
}
