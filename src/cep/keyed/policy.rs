// Copyright (c) 2026 the Sarita project authors

//! Policies for late data handling and partition stream routing.

/// Policy dictating how out-of-order late events falling behind the watermark are handled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LateDataPolicy {
    /// Silently discard late events.
    Drop,
    /// Divert late events to side output notifications without processing in windows.
    SideOutput,
    /// Permit ingestion if delay is within the specified grace period in milliseconds.
    AllowWithGracePeriod(u64),
}
