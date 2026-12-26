// Copyright (c) 2026 the Sarita project authors

//! Temporal timers, clock abstractions, and guarded finite state machines.

pub mod clock;
pub mod entry;
pub mod fsm;
pub mod scheduler;

pub use clock::{RuleClock, SystemClock, VirtualClock};
pub use entry::RuleTimerEntry;
pub use fsm::{Active, FsmState, Idle, RuntimeFsm, Suspended, Terminated, TypestateMachine};
pub use scheduler::RuleTimerScheduler;
