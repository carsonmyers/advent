//! Persistent per-project state in `.adv/state.toml`. **Types contract; IO WP 1a.**

use crate::ids::{PartRef, PuzzleId, SolutionId};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// Last solution used per part (key = `PartRef` Display string, e.g. `aoc/2025/03#1`).
    pub last_solution: BTreeMap<String, SolutionId>,
    /// CLI cursor: the part the user last worked on.
    pub cursor: Option<PartRef>,
    /// Submission history per part (key as above).
    pub submissions: BTreeMap<String, Vec<Submission>>,
    /// Parts known to be accepted (from submissions or provider progress).
    pub solved: BTreeMap<String, String>,
    /// UI: open puzzle tabs, in order.
    pub open_tabs: Vec<PuzzleId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Submission {
    pub answer: String,
    pub at: DateTime<Utc>,
    pub result: SubmissionResult,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubmissionResult {
    Correct,
    Wrong,
    TooHigh,
    TooLow,
    RateLimited,
    WrongLevel,
}

#[derive(Debug, thiserror::Error)]
pub enum StateError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("parse: {0}")]
    Parse(String),
}

impl State {
    /// Missing file = default state. **WP 1a.**
    pub fn load(path: &Path) -> Result<Self, StateError> {
        let _ = path;
        todo!("WP 1a: State::load")
    }
    /// Atomic write (temp file + rename). **WP 1a.**
    pub fn save(&self, path: &Path) -> Result<(), StateError> {
        let _ = path;
        todo!("WP 1a: State::save")
    }
    /// Record a submission; also updates `solved` on Correct. **WP 1a.**
    pub fn record_submission(&mut self, part: &PartRef, sub: Submission) {
        let _ = (part, sub);
        todo!("WP 1a: State::record_submission")
    }
    /// Derive verdict knowledge for the real input of `part` from history. **WP 1a.**
    pub fn expected_real(&self, part: &PartRef) -> crate::verdict::Expected {
        let _ = part;
        todo!("WP 1a: State::expected_real")
    }
    pub fn is_solved(&self, part: &PartRef) -> bool {
        self.solved.contains_key(&part.to_string())
    }
}
