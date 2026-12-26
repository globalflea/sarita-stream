// Copyright (c) 2026 the Sarita project authors

//! Non-Deterministic Finite Automaton (NFA) pattern matching engine.

#![allow(clippy::too_many_lines, clippy::missing_panics_doc)]

use super::match_result::PatternMatch;
use super::pattern_def::Pattern;
use super::run::PatternRun;
use super::stage::PatternContiguity;
use crate::cep::event::RuleEvent;
use crate::cep::watermark::Watermark;
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

/// Thread-safe NFA pattern matcher evaluating complex temporal sequence patterns.
pub struct PatternMatcher {
    /// Declarative pattern specification.
    pattern: Pattern,
    /// Maximum active runs per partition key.
    max_runs_per_partition: usize,
    /// Mutable internal NFA state.
    state: Mutex<MatcherState>,
}

struct MatcherState {
    active_runs: HashMap<String, Vec<PatternRun>>,
    matches: Vec<PatternMatch>,
    watermark: Watermark,
    next_run_id: u64,
    next_match_id: u64,
}

impl PatternMatcher {
    /// Creates a new pattern matcher.
    #[must_use]
    pub fn new(pattern: Pattern) -> Self {
        Self::with_max_runs(pattern, 1000)
    }

    /// Creates a pattern matcher with a specific run capacity limit per partition.
    #[must_use]
    pub fn with_max_runs(pattern: Pattern, max_runs_per_partition: usize) -> Self {
        Self {
            pattern,
            max_runs_per_partition,
            state: Mutex::new(MatcherState {
                active_runs: HashMap::new(),
                matches: Vec::new(),
                watermark: Watermark::DISTANT_PAST,
                next_run_id: 1,
                next_match_id: 1,
            }),
        }
    }

    /// Pattern definition.
    #[must_use]
    pub fn pattern(&self) -> &Pattern {
        &self.pattern
    }

    /// Advances the engine watermark and prunes expired active runs.
    pub fn advance_watermark(&self, watermark: Watermark) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if watermark > state.watermark {
            state.watermark = watermark;
            let wm_time = watermark.timestamp();
            for runs in state.active_runs.values_mut() {
                runs.retain(|run| run.expires_at() >= wm_time);
            }
        }
    }

    /// Ingests an event into the NFA state machine and returns completed pattern matches.
    pub fn ingest(&self, event: &RuleEvent) -> Vec<PatternMatch> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if self.pattern.stages().is_empty() {
            return Vec::new();
        }

        let partition_key = self.pattern.partition_key_for(event);
        let mut existing_runs = state.active_runs.remove(&partition_key).unwrap_or_default();

        let event_time = event.timestamp();
        // 1. Expiration Pruning (based on event-time or watermark)
        existing_runs.retain(|run| event_time <= run.expires_at());

        // 2. Negative Condition Suppression
        if !self.pattern.negative_conditions().is_empty() {
            existing_runs.retain(|run| {
                for neg in self.pattern.negative_conditions() {
                    if neg.matches(event, run.matched_events()) {
                        return false;
                    }
                }
                true
            });
        }

        let mut completed_matches = Vec::new();
        let mut surviving_runs = Vec::new();
        let stages = self.pattern.stages();

        // 3. Advance Existing Active Runs
        for run in existing_runs {
            let curr_index = run.current_stage_index();
            let curr_stage = &stages[curr_index];
            let curr_count = run.current_stage_count();
            let min_count = curr_stage.quantifier().min_occurrences();
            let max_count = curr_stage.quantifier().max_occurrences();

            let mut run_consumed_event = false;

            // Option A: Loop transition on current stage
            if curr_count < max_count && curr_stage.matches(event, run.matched_events()) {
                let mut loop_run = run.clone();
                loop_run.loop_current_stage(curr_stage.name(), event.clone());
                run_consumed_event = true;

                if curr_index == stages.len() - 1 && loop_run.current_stage_count() >= min_count {
                    completed_matches.push(Self::create_match(
                        &mut state.next_match_id,
                        &self.pattern,
                        &partition_key,
                        &loop_run,
                        event_time,
                    ));
                }

                if curr_index < stages.len() - 1 || loop_run.current_stage_count() < max_count {
                    surviving_runs.push(loop_run);
                }
            }

            // Option B: Advance transition to next stage(s)
            if curr_count >= min_count {
                let mut target_index = curr_index + 1;
                while target_index < stages.len() {
                    let target_stage = &stages[target_index];
                    if target_stage.matches(event, run.matched_events()) {
                        let mut adv_run = run.clone();
                        adv_run.advance_to_stage(target_index, target_stage.name(), event.clone());
                        run_consumed_event = true;

                        if target_index == stages.len() - 1
                            && target_stage.quantifier().min_occurrences() <= 1
                        {
                            completed_matches.push(Self::create_match(
                                &mut state.next_match_id,
                                &self.pattern,
                                &partition_key,
                                &adv_run,
                                event_time,
                            ));
                        }

                        if target_index < stages.len() - 1
                            || target_stage.quantifier().max_occurrences() > 1
                            || target_stage.quantifier().min_occurrences() > 1
                        {
                            surviving_runs.push(adv_run);
                        }
                        break;
                    } else if target_stage.quantifier().min_occurrences() == 0 {
                        target_index += 1;
                    } else {
                        break;
                    }
                }
            }

            // Option C: Unconsumed run handling under relaxed contiguity
            if !run_consumed_event && self.pattern.contiguity() == PatternContiguity::Relaxed {
                surviving_runs.push(run);
            }
        }

        // 4. Initiate New Runs on Stage 0 Match
        let initial_stage = &stages[0];
        let empty_map = HashMap::new();
        if initial_stage.matches(event, &empty_map)
            && surviving_runs.len() < self.max_runs_per_partition
        {
            let run_id = state.next_run_id;
            state.next_run_id += 1;
            let expires_at = event_time + self.pattern.window();
            let new_run = PatternRun::new(
                run_id,
                initial_stage.name(),
                event.clone(),
                expires_at,
                &partition_key,
            );

            if stages.len() == 1 && initial_stage.quantifier().min_occurrences() <= 1 {
                completed_matches.push(Self::create_match(
                    &mut state.next_match_id,
                    &self.pattern,
                    &partition_key,
                    &new_run,
                    event_time,
                ));
            }

            if stages.len() > 1
                || initial_stage.quantifier().max_occurrences() > 1
                || initial_stage.quantifier().min_occurrences() > 1
            {
                surviving_runs.push(new_run);
            }
        }

        state.matches.extend(completed_matches.clone());
        if !surviving_runs.is_empty() {
            state.active_runs.insert(partition_key, surviving_runs);
        }

        completed_matches
    }

    fn create_match(
        next_match_id: &mut u64,
        pattern: &Pattern,
        partition_key: &str,
        run: &PatternRun,
        last_event_time: SystemTime,
    ) -> PatternMatch {
        let match_id = format!("match_{}", *next_match_id);
        *next_match_id += 1;
        PatternMatch::new(
            match_id,
            pattern.id(),
            pattern.name(),
            partition_key,
            run.matched_events().clone(),
            run.stage_history().clone(),
            run.start_time(),
            last_event_time,
            last_event_time,
        )
    }

    fn lock_state(&self) -> std::sync::MutexGuard<'_, MatcherState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Returns all completed pattern matches accumulated so far.
    #[must_use]
    pub fn matches(&self) -> Vec<PatternMatch> {
        self.lock_state().matches.clone()
    }

    /// Returns the total number of completed pattern matches accumulated so far.
    #[must_use]
    pub fn match_count(&self) -> usize {
        self.lock_state().matches.len()
    }

    /// Returns the most recently detected pattern match, if any.
    #[must_use]
    pub fn latest_match(&self) -> Option<PatternMatch> {
        self.lock_state().matches.last().cloned()
    }

    /// Clears only the accumulated completed matches while preserving active runs.
    pub fn clear_matches(&self) {
        self.lock_state().matches.clear();
    }

    /// Resets all active runs, matches, and state.
    pub fn reset(&self) {
        let mut state = self.lock_state();
        state.active_runs.clear();
        state.matches.clear();
        state.watermark = Watermark::DISTANT_PAST;
    }

    /// Returns total active runs count across all partitions.
    #[must_use]
    pub fn active_runs_count(&self) -> usize {
        self.lock_state().active_runs.values().map(Vec::len).sum()
    }
}
