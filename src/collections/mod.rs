// Copyright (c) 2026 the Sarita project authors

//! Reusable, domain-agnostic data structures and high-performance collection types.

pub use sarita_core::collections::dependency_trie::{
    DependencyTrie as PathTrie, DependencyTrieNode as PathTrieNode,
};
pub use sarita_core::collections::{MonotonicDeque, MonotonicOrder, RingBuffer};

/// Monotonic deque collections re-exported from `sarita-core`.
pub mod monotonic_deque {
    pub use sarita_core::collections::{MonotonicDeque, MonotonicOrder};
}

/// Ring buffer collections re-exported from `sarita-core`.
pub mod ring_buffer {
    pub use sarita_core::collections::RingBuffer;
}

/// Path and dependency trie collections re-exported from `sarita-core`.
pub mod path_trie {
    pub use sarita_core::collections::dependency_trie::{
        DependencyTrie as PathTrie, DependencyTrieNode as PathTrieNode,
    };
}
