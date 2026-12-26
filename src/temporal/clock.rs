// Copyright (c) 2026 the Sarita project authors

//! Time and sleep abstractions for real-time and virtual deterministic execution.

use std::sync::mpsc::{self, SyncSender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

/// Defines a time and sleep abstraction for temporal rule evaluation and timers.
pub trait RuleClock: Send + Sync {
    /// Returns the current timestamp according to this clock.
    fn now(&self) -> SystemTime;

    /// Suspends execution for the specified duration.
    fn sleep(&self, duration: Duration);
}

/// Real-world system clock using [`SystemTime::now`] and thread suspension.
#[derive(Debug, Clone, Copy, Default)]
pub struct SystemClock;

impl SystemClock {
    /// Creates a new [`SystemClock`].
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

impl RuleClock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }

    fn sleep(&self, duration: Duration) {
        if duration > Duration::ZERO {
            std::thread::sleep(duration);
        }
    }
}

#[derive(Debug)]
struct Waiter {
    fire_at: SystemTime,
    sender: SyncSender<()>,
}

#[derive(Debug, Default)]
struct VirtualState {
    current_time: Option<SystemTime>,
    waiters: Vec<Waiter>,
}

/// Deterministic virtual clock enabling instantaneous, controllable time advancement in tests.
#[derive(Debug, Clone)]
pub struct VirtualClock {
    state: Arc<Mutex<VirtualState>>,
}

impl Default for VirtualClock {
    fn default() -> Self {
        Self::new()
    }
}

impl VirtualClock {
    /// Creates a virtual clock initialized to the Unix epoch or a custom baseline.
    #[must_use]
    pub fn new() -> Self {
        Self::with_start(SystemTime::UNIX_EPOCH + Duration::from_secs(1_700_000_000))
    }

    /// Creates a virtual clock initialized to a specific baseline timestamp.
    #[must_use]
    pub fn with_start(start: SystemTime) -> Self {
        Self {
            state: Arc::new(Mutex::new(VirtualState {
                current_time: Some(start),
                waiters: Vec::new(),
            })),
        }
    }

    /// Advances virtual time by `duration` and unblocks all ready waiters.
    ///
    /// # Panics
    /// Panics if the internal clock state lock is poisoned.
    pub fn advance(&self, duration: Duration) {
        let ready_senders = {
            let mut state = self.state.lock().expect("lock virtual clock state");
            let new_time = state.current_time.unwrap_or(SystemTime::UNIX_EPOCH) + duration;
            state.current_time = Some(new_time);

            let mut ready = Vec::new();
            state.waiters.retain(|w| {
                if w.fire_at <= new_time {
                    ready.push(w.sender.clone());
                    false
                } else {
                    true
                }
            });
            ready
        };

        for s in ready_senders {
            let _ = s.send(());
        }
    }

    /// Returns the number of tasks currently waiting on this virtual clock.
    ///
    /// # Panics
    /// Panics if the internal clock state lock is poisoned.
    #[must_use]
    pub fn pending_waiters(&self) -> usize {
        let state = self.state.lock().expect("lock virtual clock state");
        state.waiters.len()
    }
}

impl RuleClock for VirtualClock {
    fn now(&self) -> SystemTime {
        let state = self.state.lock().expect("lock virtual clock state");
        state.current_time.unwrap_or(SystemTime::UNIX_EPOCH)
    }

    fn sleep(&self, duration: Duration) {
        if duration == Duration::ZERO {
            return;
        }

        let (sender, receiver) = mpsc::sync_channel(1);
        {
            let mut state = self.state.lock().expect("lock virtual clock state");
            let fire_at = state.current_time.unwrap_or(SystemTime::UNIX_EPOCH) + duration;
            state.waiters.push(Waiter { fire_at, sender });
            state.waiters.sort_by_key(|w| w.fire_at);
        }

        let _ = receiver.recv();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_clock_advancement() {
        let clock = VirtualClock::new();
        let start = clock.now();

        clock.advance(Duration::from_secs(10));
        assert_eq!(clock.now(), start + Duration::from_secs(10));
    }

    #[test]
    fn virtual_clock_sleep_and_wake() {
        let clock = VirtualClock::new();
        let clock_clone = clock.clone();

        let handle = std::thread::spawn(move || {
            clock_clone.sleep(Duration::from_secs(5));
        });

        // Wait until thread is sleeping
        while clock.pending_waiters() == 0 {
            std::thread::yield_now();
        }
        assert_eq!(clock.pending_waiters(), 1);

        // Advance clock and join thread
        clock.advance(Duration::from_secs(5));
        handle.join().expect("thread join");
        assert_eq!(clock.pending_waiters(), 0);
    }
}
