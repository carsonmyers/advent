//! Identifiers for events, puzzles, parts and solutions. **Contract (wave 0) — complete.**
//!
//! The hierarchy is `event → set → puzzle → part`. For Advent of Code: `aoc → year → day → part`.

use serde::{Deserialize, Serialize};
use std::fmt;

/// Event/provider identifier, e.g. `"aoc"`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct EventId(pub String);

impl EventId {
    pub const AOC: &'static str = "aoc";
    pub fn aoc() -> Self {
        EventId(Self::AOC.into())
    }
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl Default for EventId {
    fn default() -> Self {
        Self::aoc()
    }
}

impl fmt::Display for EventId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// One puzzle (AoC: one day of one year).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PuzzleId {
    pub event: EventId,
    /// AoC: year.
    pub set: u32,
    /// AoC: day (1-based).
    pub puzzle: u32,
}

impl PuzzleId {
    pub fn aoc(year: u32, day: u32) -> Self {
        Self { event: EventId::aoc(), set: year, puzzle: day }
    }
    pub fn part(&self, part: u8) -> PartRef {
        PartRef { puzzle: self.clone(), part }
    }
}

/// `aoc/2025/03`
impl fmt::Display for PuzzleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}/{}/{:02}", self.event, self.set, self.puzzle)
    }
}

/// One part of a puzzle (1-based).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct PartRef {
    pub puzzle: PuzzleId,
    pub part: u8,
}

/// `aoc/2025/03#2`
impl fmt::Display for PartRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}#{}", self.puzzle, self.part)
    }
}

/// Stable identifier of a solution: its manifest directory relative to the project root,
/// with `/` separators (e.g. `solutions/2025/03/fast`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct SolutionId(pub String);

impl fmt::Display for SolutionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}
