// Copyright (c) 2026 the Sarita project authors

//! Join semantics for stream-to-stream temporal correlations.

/// Defines the join semantics for correlating two event streams.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TemporalJoinType {
    /// Inner join: emits matches only when both Left and Right events correlate within the temporal interval.
    #[default]
    Inner,
    /// Left outer join: emits matched pairs, plus unmatched Left events once their match horizon has expired.
    LeftOuter,
    /// Right outer join: emits matched pairs, plus unmatched Right events once their match horizon has expired.
    RightOuter,
    /// Full outer join: emits matched pairs, and unmatched Left or Right events upon horizon expiration.
    FullOuter,
}

impl TemporalJoinType {
    /// User-friendly name of the join type.
    #[must_use]
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Inner => "inner",
            Self::LeftOuter => "leftOuter",
            Self::RightOuter => "rightOuter",
            Self::FullOuter => "fullOuter",
        }
    }
}
