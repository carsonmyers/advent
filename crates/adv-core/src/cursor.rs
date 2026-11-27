//! Choosing which part and solution to run when the user didn't say. **Contract; logic WP 1a.**
//!
//! Rules:
//! 1. Explicit fields in [`TargetQuery`] win (missing fields are filled from rules below).
//! 2. Else the remembered cursor; if that part is solved, advance: part 1 → part 2 of the same
//!    puzzle; part 2 (or last part) → part 1 of the next puzzle in the set.
//! 3. Else "today" per the provider (`Provider::current`), else the latest puzzle that has
//!    solutions; part = highest part with a solution.
//! 4. Solution: explicit name > single candidate > last-used for that part > ask the user.

use crate::ids::{EventId, PartRef, PuzzleId, SolutionId};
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
///
/// Details of the rules as implemented:
/// - The *base* target is the advanced cursor (rule 2), else `ctx.today`, else the latest
///   puzzle with solutions (rule 3). Query fields override the base field by field. When the
///   query moves to a different puzzle than the base and gives no part, the part is chosen as
///   in rule 3. When it moves to a different set without a puzzle, the latest puzzle with
///   solutions in that set is used (else puzzle 1).
/// - Rule 2 advances repeatedly while the part is solved; at the end of a set the last part is
///   kept.
/// - "Highest part with a solution" is capped at the first unsolved part, so an unsolved part 1
///   is not skipped just because the solution also claims part 2. With no solutions it is the
///   first unsolved part.
/// - Rule 4: an explicit name that matches no candidate yields `Choose` (never a silent
///   substitute). `Choose::preselect` is the last-used solution of another part of the same
///   puzzle when it is a candidate (the last-used one for this part runs directly per rule 4).
pub fn resolve(query: &TargetQuery, registry: &Registry, state: &State, ctx: &CursorContext) -> Resolution {
    let base = base_target(query, registry, state, ctx);
    let event =
        query.event.clone().map(EventId).or_else(|| base.as_ref().map(|b| b.puzzle.event.clone())).unwrap_or_default();
    let base = base.filter(|b| b.puzzle.event == event);
    let Some(set) = query.set.or(base.as_ref().map(|b| b.puzzle.set)) else {
        return Resolution::Nothing;
    };
    let puzzle_no = match query.puzzle {
        Some(p) => p,
        None => match &base {
            Some(b) if b.puzzle.set == set => b.puzzle.puzzle,
            _ => registry
                .puzzles()
                .into_iter()
                .filter(|p| p.event == event && p.set == set)
                .map(|p| p.puzzle)
                .max()
                .unwrap_or(1),
        },
    };
    let puzzle = PuzzleId { event, set, puzzle: puzzle_no };
    let part_no = match query.part {
        Some(p) => p,
        None => match &base {
            Some(b) if b.puzzle == puzzle => b.part,
            _ => default_part(&puzzle, registry, state, ctx),
        },
    };
    let part = puzzle.part(part_no);
    pick_solution(part, query, registry, state)
}

fn base_target(query: &TargetQuery, registry: &Registry, state: &State, ctx: &CursorContext) -> Option<PartRef> {
    if let Some(cursor) = &state.cursor {
        let mut cur = cursor.clone();
        // Bounded: a set has at most puzzles_in_set * parts_per_puzzle parts.
        let limit = (ctx.puzzles_in_set)(cur.puzzle.set) as usize * ctx.parts_per_puzzle.max(1) as usize + 1;
        for _ in 0..limit {
            if !state.is_solved(&cur) {
                break;
            }
            match next_part(&cur, ctx) {
                Some(n) => cur = n,
                None => break,
            }
        }
        return Some(cur);
    }
    if let Some(today) = &ctx.today {
        return Some(today.part(default_part(today, registry, state, ctx)));
    }
    let latest = registry
        .puzzles()
        .into_iter()
        .filter(|p| query.event.as_deref().is_none_or(|e| p.event.as_str() == e))
        .filter(|p| query.set.is_none_or(|s| p.set == s))
        .max_by(|a, b| (a.set, a.puzzle, &a.event).cmp(&(b.set, b.puzzle, &b.event)))?;
    Some(latest.part(default_part(&latest, registry, state, ctx)))
}

/// Rule 3's part choice: the highest part with a solution, capped at the first unsolved part.
fn default_part(puzzle: &PuzzleId, registry: &Registry, state: &State, ctx: &CursorContext) -> u8 {
    let parts = ctx.parts_per_puzzle.max(1);
    let first_unsolved = (1..=parts).find(|&p| !state.is_solved(&puzzle.part(p))).unwrap_or(parts);
    registry.parts_of(puzzle).into_iter().filter(|&p| p <= first_unsolved).max().unwrap_or(first_unsolved)
}

fn pick_solution(part: PartRef, query: &TargetQuery, registry: &Registry, state: &State) -> Resolution {
    let candidates: Vec<SolutionId> = registry.candidates(&part).iter().map(|s| s.id.clone()).collect();
    if candidates.is_empty() {
        return Resolution::NoSolution { part };
    }
    if let Some(name) = &query.solution_name {
        if let Some(s) = registry.candidates(&part).into_iter().find(|s| s.name() == name) {
            return Resolution::Run { part, solution: s.id.clone() };
        }
        let preselect = preselect(&part, &candidates, state);
        return Resolution::Choose { part, candidates, preselect };
    }
    if candidates.len() == 1 {
        let solution = candidates.into_iter().next().expect("one candidate");
        return Resolution::Run { part, solution };
    }
    if let Some(last) = state.last_solution_for(&part)
        && candidates.contains(last)
    {
        return Resolution::Run { solution: last.clone(), part };
    }
    let preselect = preselect(&part, &candidates, state);
    Resolution::Choose { part, candidates, preselect }
}

fn preselect(part: &PartRef, candidates: &[SolutionId], state: &State) -> Option<SolutionId> {
    let own = state.last_solution_for(part).filter(|s| candidates.contains(s)).cloned();
    own.or_else(|| {
        let prefix = format!("{}#", part.puzzle);
        state
            .last_solution
            .iter()
            .filter(|(k, _)| k.starts_with(&prefix))
            .map(|(_, v)| v)
            .find(|v| candidates.contains(v))
            .cloned()
    })
}

/// The part after `part` in sequence (see rule 2), or `None` at the end of a set.
pub fn next_part(part: &PartRef, ctx: &CursorContext) -> Option<PartRef> {
    if part.part < ctx.parts_per_puzzle {
        return Some(part.puzzle.part(part.part + 1));
    }
    if part.puzzle.puzzle < (ctx.puzzles_in_set)(part.puzzle.set) {
        let next = PuzzleId { puzzle: part.puzzle.puzzle + 1, ..part.puzzle.clone() };
        return Some(next.part(1));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::Manifest;
    use crate::state::{Submission, SubmissionResult};
    use std::path::PathBuf;

    fn days(year: u32) -> u32 {
        if year >= 2025 { 12 } else { 25 }
    }

    fn ctx(today: Option<PuzzleId>) -> CursorContext {
        CursorContext { today, puzzles_in_set: days, parts_per_puzzle: 2 }
    }

    /// (dir, name, year, day, parts)
    fn registry(items: &[(&str, &str, u32, u32, &[u8])]) -> Registry {
        let root = crate::util::absolute(std::path::Path::new("proj"));
        let items = items
            .iter()
            .map(|(dir, name, y, d, parts)| {
                let text = format!(
                    "name = \"{name}\"\n[run]\ncommand = [\"x\"]\n[[solves]]\nyear = {y}\nday = {d}\nparts = {parts:?}\n"
                );
                (root.join(dir), Manifest::parse(&text, dir))
            })
            .collect::<Vec<(PathBuf, _)>>();
        Registry::from_manifests(&root, items)
    }

    fn solve(state: &mut State, part: &PartRef) {
        state.record_submission(
            part,
            Submission { answer: "1".into(), at: chrono::Utc::now(), result: SubmissionResult::Correct },
        );
    }

    fn id(s: &str) -> SolutionId {
        SolutionId(s.into())
    }

    fn p(y: u32, d: u32, part: u8) -> PartRef {
        PuzzleId::aoc(y, d).part(part)
    }

    #[test]
    fn next_part_sequence() {
        let c = ctx(None);
        assert_eq!(next_part(&p(2024, 3, 1), &c), Some(p(2024, 3, 2)));
        assert_eq!(next_part(&p(2024, 3, 2), &c), Some(p(2024, 4, 1)));
        assert_eq!(next_part(&p(2024, 25, 1), &c), Some(p(2024, 25, 2)));
        assert_eq!(next_part(&p(2024, 25, 2), &c), None);
        assert_eq!(next_part(&p(2025, 12, 2), &c), None);
        assert_eq!(next_part(&p(2025, 11, 2), &c), Some(p(2025, 12, 1)));
    }

    #[test]
    fn rule1_explicit_wins() {
        let reg = registry(&[("a", "a", 2024, 5, &[1, 2]), ("b", "b", 2024, 7, &[1])]);
        let st = State { cursor: Some(p(2024, 7, 1)), ..Default::default() };
        let q = TargetQuery { set: Some(2024), puzzle: Some(5), part: Some(2), ..Default::default() };
        assert_eq!(resolve(&q, &reg, &st, &ctx(None)), Resolution::Run { part: p(2024, 5, 2), solution: id("a") });
        // Only the day given: year comes from the cursor, part from rule 3.
        let q = TargetQuery { puzzle: Some(5), ..Default::default() };
        assert_eq!(resolve(&q, &reg, &st, &ctx(None)), Resolution::Run { part: p(2024, 5, 1), solution: id("a") });
        // Only the part given: puzzle from the cursor.
        let q = TargetQuery { part: Some(2), ..Default::default() };
        assert_eq!(resolve(&q, &reg, &st, &ctx(None)), Resolution::NoSolution { part: p(2024, 7, 2) });
        // A different year without a day: latest puzzle with solutions in that year, else day 1.
        let q = TargetQuery { set: Some(2023), ..Default::default() };
        assert_eq!(resolve(&q, &reg, &st, &ctx(None)), Resolution::NoSolution { part: p(2023, 1, 1) });
        // Fully explicit target with no base at all.
        let q = TargetQuery { set: Some(2020), puzzle: Some(2), part: Some(1), ..Default::default() };
        assert_eq!(
            resolve(&q, &Registry::default(), &State::default(), &ctx(None)),
            Resolution::NoSolution { part: p(2020, 2, 1) }
        );
    }

    #[test]
    fn rule2_cursor_and_advance() {
        let reg = registry(&[("a", "a", 2024, 5, &[1, 2]), ("b", "b", 2024, 6, &[1, 2])]);
        let q = TargetQuery::default();
        let today = ctx(Some(PuzzleId::aoc(2024, 20)));
        let mut st = State { cursor: Some(p(2024, 5, 1)), ..Default::default() };
        // Unsolved cursor is used as is (and beats "today").
        assert_eq!(resolve(&q, &reg, &st, &today), Resolution::Run { part: p(2024, 5, 1), solution: id("a") });
        // Solved part 1 → part 2.
        solve(&mut st, &p(2024, 5, 1));
        assert_eq!(resolve(&q, &reg, &st, &today), Resolution::Run { part: p(2024, 5, 2), solution: id("a") });
        // Solved part 2 → next day's part 1.
        st.cursor = Some(p(2024, 5, 2));
        solve(&mut st, &p(2024, 5, 2));
        assert_eq!(resolve(&q, &reg, &st, &today), Resolution::Run { part: p(2024, 6, 1), solution: id("b") });
        // Advancing skips over already-solved parts.
        st.cursor = Some(p(2024, 5, 1));
        solve(&mut st, &p(2024, 6, 1));
        assert_eq!(resolve(&q, &reg, &st, &today), Resolution::Run { part: p(2024, 6, 2), solution: id("b") });
        // End of the set: stays on the last part.
        let mut end = State { cursor: Some(p(2024, 25, 2)), ..Default::default() };
        solve(&mut end, &p(2024, 25, 2));
        assert_eq!(resolve(&q, &reg, &end, &ctx(None)), Resolution::NoSolution { part: p(2024, 25, 2) });
        // 12-day sets end at day 12.
        end.cursor = Some(p(2025, 12, 2));
        solve(&mut end, &p(2025, 12, 2));
        assert_eq!(resolve(&q, &reg, &end, &ctx(None)), Resolution::NoSolution { part: p(2025, 12, 2) });
        end.cursor = Some(p(2025, 11, 2));
        solve(&mut end, &p(2025, 11, 2));
        assert_eq!(resolve(&q, &reg, &end, &ctx(None)), Resolution::NoSolution { part: p(2025, 12, 1) });
    }

    #[test]
    fn rule3_today_then_latest() {
        let reg = registry(&[("a", "a", 2024, 5, &[1, 2]), ("b", "b", 2024, 9, &[1, 2]), ("c", "c", 2023, 25, &[1])]);
        let q = TargetQuery::default();
        let st = State::default();
        // Today, with a solution: highest part with a solution, capped at the first unsolved.
        assert_eq!(
            resolve(&q, &reg, &st, &ctx(Some(PuzzleId::aoc(2024, 5)))),
            Resolution::Run { part: p(2024, 5, 1), solution: id("a") }
        );
        let mut solved1 = State::default();
        solve(&mut solved1, &p(2024, 5, 1));
        assert_eq!(
            resolve(&q, &reg, &solved1, &ctx(Some(PuzzleId::aoc(2024, 5)))),
            Resolution::Run { part: p(2024, 5, 2), solution: id("a") }
        );
        // Today without a solution → offer to scaffold.
        assert_eq!(
            resolve(&q, &reg, &st, &ctx(Some(PuzzleId::aoc(2024, 12)))),
            Resolution::NoSolution { part: p(2024, 12, 1) }
        );
        // No today: the latest puzzle with solutions.
        assert_eq!(resolve(&q, &reg, &st, &ctx(None)), Resolution::Run { part: p(2024, 9, 1), solution: id("b") });
        let q23 = TargetQuery { set: Some(2023), ..Default::default() };
        assert_eq!(resolve(&q23, &reg, &st, &ctx(None)), Resolution::Run { part: p(2023, 25, 1), solution: id("c") });
        // Highest part with a solution when part 1 is solved but only part 1 is implemented.
        let mut s23 = State::default();
        solve(&mut s23, &p(2023, 25, 1));
        assert_eq!(resolve(&q23, &reg, &s23, &ctx(None)), Resolution::Run { part: p(2023, 25, 1), solution: id("c") });
        // Nothing at all.
        assert_eq!(resolve(&q, &Registry::default(), &st, &ctx(None)), Resolution::Nothing);
    }

    #[test]
    fn rule4_solution_choice() {
        let reg = registry(&[
            ("s/fast", "fast", 2024, 5, &[1, 2]),
            ("s/slow", "slow", 2024, 5, &[1, 2]),
            ("s/only", "only", 2024, 6, &[1]),
        ]);
        let c = ctx(None);
        let q5 = |name: Option<&str>| TargetQuery {
            set: Some(2024),
            puzzle: Some(5),
            part: Some(1),
            solution_name: name.map(Into::into),
            ..Default::default()
        };
        let mut st = State::default();
        let both = vec![id("s/fast"), id("s/slow")];
        // Several candidates, nothing remembered → ask.
        assert_eq!(
            resolve(&q5(None), &reg, &st, &c),
            Resolution::Choose { part: p(2024, 5, 1), candidates: both.clone(), preselect: None }
        );
        // Explicit name wins.
        assert_eq!(
            resolve(&q5(Some("slow")), &reg, &st, &c),
            Resolution::Run { part: p(2024, 5, 1), solution: id("s/slow") }
        );
        // Unknown name → ask rather than substitute.
        assert!(matches!(resolve(&q5(Some("nope")), &reg, &st, &c), Resolution::Choose { .. }));
        // Last used for the part runs directly.
        st.set_last_solution(&p(2024, 5, 1), id("s/slow"));
        assert_eq!(resolve(&q5(None), &reg, &st, &c), Resolution::Run { part: p(2024, 5, 1), solution: id("s/slow") });
        // Explicit name still beats last used.
        assert_eq!(
            resolve(&q5(Some("fast")), &reg, &st, &c),
            Resolution::Run { part: p(2024, 5, 1), solution: id("s/fast") }
        );
        // Part 2 has no last-used: ask, preselecting part 1's choice.
        let q52 = TargetQuery { part: Some(2), ..q5(None) };
        assert_eq!(
            resolve(&q52, &reg, &st, &c),
            Resolution::Choose { part: p(2024, 5, 2), candidates: both, preselect: Some(id("s/slow")) }
        );
        // Single candidate runs without asking.
        let q6 = TargetQuery { set: Some(2024), puzzle: Some(6), ..Default::default() };
        assert_eq!(resolve(&q6, &reg, &st, &c), Resolution::Run { part: p(2024, 6, 1), solution: id("s/only") });
    }
}
