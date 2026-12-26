// Copyright (c) 2026 the Sarita project authors

//! State buffers, watermarks, and eviction logic for dual-stream interval joins.

use super::interval::TemporalInterval;
use super::joined_event::JoinedRuleEvent;
use super::types::TemporalJoinType;
use crate::cep::event::RuleEvent;
use crate::cep::watermark::Watermark;
use std::collections::{HashMap, HashSet};
use std::time::SystemTime;

/// Internal synchronized state for temporal interval joins.
pub(crate) struct JoinState {
    pub left_buffers: HashMap<String, Vec<RuleEvent>>,
    pub right_buffers: HashMap<String, Vec<RuleEvent>>,
    pub matched_left_ids: HashSet<String>,
    pub matched_right_ids: HashSet<String>,
    pub left_watermark: Watermark,
    pub right_watermark: Watermark,
    pub matches_count: u64,
    pub left_unmatched_count: u64,
    pub right_unmatched_count: u64,
    pub next_event_id: u64,
    pub latest_match: Option<JoinedRuleEvent>,
}

impl Default for JoinState {
    fn default() -> Self {
        Self {
            left_buffers: HashMap::new(),
            right_buffers: HashMap::new(),
            matched_left_ids: HashSet::new(),
            matched_right_ids: HashSet::new(),
            left_watermark: Watermark::DISTANT_PAST,
            right_watermark: Watermark::DISTANT_PAST,
            matches_count: 0,
            left_unmatched_count: 0,
            right_unmatched_count: 0,
            next_event_id: 1,
            latest_match: None,
        }
    }
}

impl JoinState {
    pub fn buffer_left(&mut self, key: String, event: RuleEvent) {
        let left_list = self.left_buffers.entry(key).or_default();
        let idx = left_list.partition_point(|e| e.timestamp <= event.timestamp);
        left_list.insert(idx, event);
    }

    pub fn buffer_right(&mut self, key: String, event: RuleEvent) {
        let right_list = self.right_buffers.entry(key).or_default();
        let idx = right_list.partition_point(|e| e.timestamp <= event.timestamp);
        right_list.insert(idx, event);
    }

    pub fn right_candidates(
        &self,
        key: &str,
        left_time: SystemTime,
        interval: &TemporalInterval,
    ) -> Vec<RuleEvent> {
        self.right_buffers.get(key).map_or_else(Vec::new, |events| {
            events
                .iter()
                .filter(|r| interval.contains(left_time, r.timestamp))
                .cloned()
                .collect()
        })
    }

    pub fn left_candidates(
        &self,
        key: &str,
        right_time: SystemTime,
        interval: &TemporalInterval,
    ) -> Vec<RuleEvent> {
        self.left_buffers.get(key).map_or_else(Vec::new, |events| {
            events
                .iter()
                .filter(|l| interval.contains(l.timestamp, right_time))
                .cloned()
                .collect()
        })
    }

    pub fn evict_left(
        &mut self,
        interval: &TemporalInterval,
        join_type: TemporalJoinType,
        join_id: &str,
        now: SystemTime,
    ) -> Vec<JoinedRuleEvent> {
        let right_wm = self.right_watermark;
        let mut unmatches = Vec::new();
        let left_buffers = std::mem::take(&mut self.left_buffers);
        let mut new_left_buffers = HashMap::new();

        for (key, events) in left_buffers {
            let mut surviving = Vec::new();
            for left in events {
                if interval.is_left_expired(left.timestamp, right_wm) {
                    if (join_type == TemporalJoinType::LeftOuter
                        || join_type == TemporalJoinType::FullOuter)
                        && !self.matched_left_ids.contains(&left.id)
                    {
                        let id = format!("unmatched_{}", self.next_event_id);
                        self.next_event_id += 1;
                        self.left_unmatched_count += 1;
                        let join_key = if key.is_empty() {
                            None
                        } else {
                            Some(key.clone())
                        };
                        unmatches.push(JoinedRuleEvent::new(
                            id,
                            join_id,
                            join_type,
                            Some(left),
                            None,
                            join_key,
                            now,
                        ));
                    }
                } else {
                    surviving.push(left);
                }
            }
            if !surviving.is_empty() {
                new_left_buffers.insert(key, surviving);
            }
        }
        self.left_buffers = new_left_buffers;
        unmatches
    }

    pub fn evict_right(
        &mut self,
        interval: &TemporalInterval,
        join_type: TemporalJoinType,
        join_id: &str,
        now: SystemTime,
    ) -> Vec<JoinedRuleEvent> {
        let left_wm = self.left_watermark;
        let mut unmatches = Vec::new();
        let right_buffers = std::mem::take(&mut self.right_buffers);
        let mut new_right_buffers = HashMap::new();

        for (key, events) in right_buffers {
            let mut surviving = Vec::new();
            for right in events {
                if interval.is_right_expired(right.timestamp, left_wm) {
                    if (join_type == TemporalJoinType::RightOuter
                        || join_type == TemporalJoinType::FullOuter)
                        && !self.matched_right_ids.contains(&right.id)
                    {
                        let id = format!("unmatched_{}", self.next_event_id);
                        self.next_event_id += 1;
                        self.right_unmatched_count += 1;
                        let join_key = if key.is_empty() {
                            None
                        } else {
                            Some(key.clone())
                        };
                        unmatches.push(JoinedRuleEvent::new(
                            id,
                            join_id,
                            join_type,
                            None,
                            Some(right),
                            join_key,
                            now,
                        ));
                    }
                } else {
                    surviving.push(right);
                }
            }
            if !surviving.is_empty() {
                new_right_buffers.insert(key, surviving);
            }
        }
        self.right_buffers = new_right_buffers;
        unmatches
    }
}
