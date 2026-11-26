//! Choosing which part and solution to run when the user didn't say. **Contract; logic WP 1a.**
//!
//! Rules:
//! 1. Explicit fields in [`TargetQuery`] win (missing fields are filled from rules below).
//! 2. Else the remembered cursor; if that part is solved, advance: part 1 → part 2 of the same
//!    puzzle; part 2 (or last part) → part 1 of the next puzzle in the set.
//! 3. Else "today" per the provider (`Provider::current`), else the latest puzzle that has
//!    solutions; part = highest part with a solution.
//! 4. Solution: explicit name > single candidate > last-used for that part > ask the user.

use crate::ids::{PartRef, SolutionId};
use crate::registry::Registry;
use crate::state::State;

#[derive(Debug, Clone, Default)]
pub struct TargetQuery {
    pub event: Option<String>,
    pub set: Option<u32>,
    pub puzzle: Option<u32>,
    pub part: Option<u8>,
    pub solution_name: Option<String>,
}

/// Context the resolver needs from the provider.
#[derive(Debug, Clone)]
pub struct CursorContext {
    /// Current puzzle if the event is running (AoC: today's day in December), else `None`.
    pub today: Option<crate::ids::PuzzleId>,
    /// Number of puzzles in a set (AoC: 25 or 12).
    pub puzzles_in_set: fn(u32) -> u32,
    pub parts_per_puzzle: u8,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Resolution {
    /// Run this.
    Run { part: PartRef, solution: SolutionId },
    /// Several candidates; ask the user (`preselect` = last used, if any).
    Choose { part: PartRef, candidates: Vec<SolutionId>, preselect: Option<SolutionId> },
    /// The target has no solutions yet; offer to scaffold.
    NoSolution { part: PartRef },
    /// Could not determine a puzzle at all.
    Nothing,
}

/// Resolve a target. Pure function. **WP 1a.**
pub fn resolve(query: &TargetQuery, registry: &Registry, state: &State, ctx: &CursorContext) -> Resolution {
    let _ = (query, registry, state, ctx);
    todo!("WP 1a: cursor::resolve")
}

/// The part after `part` in sequence (see rule 2), or `None` at the end of a set.
pub fn next_part(part: &PartRef, ctx: &CursorContext) -> Option<PartRef> {
    let _ = (part, ctx);
    todo!("WP 1a: cursor::next_part")
}
