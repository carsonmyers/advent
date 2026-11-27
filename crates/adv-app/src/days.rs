//! The simplified puzzle list shared by the TUI and GUI.
//!
//! Instead of a full set → puzzle → part → solution tree, front ends show **one set (year) at a
//! time**, chosen with a separate picker, and **one row per puzzle (day)**:
//!
//! * The row shows the puzzle's *current part*: the first unsolved part, or the last part once all
//!   are solved. The user can still pick another part elsewhere (the puzzle tab's part selector),
//!   passed in here as an override.
//! * If the current part has exactly one solution, the row shows it inline. Only when there are
//!   **several** solutions is the row expandable into a list of them.
//!
//! Everything here is pure, so both UIs and the tests share one definition.

use crate::{ProgressStatus, TreeModel, TreePuzzle, TreeSolution};
use adv_core::{PuzzleId, SolutionId};

/// One row of the simplified list.
#[derive(Debug, Clone, PartialEq)]
pub struct DayRow {
    pub puzzle: PuzzleId,
    pub title: Option<String>,
    pub locked: bool,
    /// Stars earned (0..=parts); `None` = unknown.
    pub stars: Option<u8>,
    /// Description downloaded ("read").
    pub downloaded: bool,
    /// Number of parts the puzzle has.
    pub parts: u8,
    /// The part this row represents (see module docs).
    pub part: u8,
    /// Whether `part` is solved.
    pub part_solved: bool,
    /// Solutions for `part`, sorted by name.
    pub solutions: Vec<TreeSolution>,
}

impl DayRow {
    /// The solution shown inline when there is exactly one.
    pub fn single(&self) -> Option<&TreeSolution> {
        (self.solutions.len() == 1).then(|| &self.solutions[0])
    }
    /// Rows expand into a list only when the current part has several solutions.
    pub fn expandable(&self) -> bool {
        self.solutions.len() > 1
    }
    /// The solution that will run for this row: `selected` if it is a candidate, else the only one.
    pub fn effective<'a>(&'a self, selected: Option<&SolutionId>) -> Option<&'a TreeSolution> {
        selected.and_then(|s| self.solutions.iter().find(|t| &t.id == s)).or_else(|| self.single())
    }
}

/// A set (year) for the picker.
#[derive(Debug, Clone, PartialEq)]
pub struct SetEntry {
    pub set: u32,
    pub label: String,
    /// Total stars; `None` = unknown (progress never fetched).
    pub stars: Option<u32>,
    pub progress: ProgressStatus,
    /// Number of puzzles with at least one solution.
    pub with_solutions: usize,
}

/// The default part of a puzzle: the first unsolved part, else the last.
pub fn current_part(p: &TreePuzzle) -> u8 {
    p.parts.iter().find(|tp| !tp.solved).or(p.parts.last()).map(|tp| tp.part.part).unwrap_or(1)
}

/// Sets for the picker, in tree order (newest first).
pub fn sets(tree: &TreeModel) -> Vec<SetEntry> {
    tree.sets
        .iter()
        .map(|s| SetEntry {
            set: s.set,
            label: s.label.clone(),
            // Known iff some *unlocked* puzzle has known stars (the engine keeps `None` while a set has
            // no progress data, even when Loading/Failed; locked puzzles trivially have 0 and must not
            // turn an unknown set into "0★"). A Known set with nothing unlocked yet totals 0.
            stars: (s.puzzles.iter().any(|p| !p.locked && p.stars.is_some())
                || (s.progress == ProgressStatus::Known && s.puzzles.iter().all(|p| p.locked)))
            .then(|| s.puzzles.iter().map(|p| p.stars.unwrap_or(0) as u32).sum()),
            progress: s.progress.clone(),
            with_solutions: s.puzzles.iter().filter(|p| p.parts.iter().any(|tp| !tp.solutions.is_empty())).count(),
        })
        .collect()
}

/// The set to show when the user hasn't chosen one (or their choice no longer exists):
/// `preferred` if present, else the set of `today`, else the newest set with solutions, else the
/// newest set.
pub fn default_set(tree: &TreeModel, preferred: Option<u32>, today: Option<&PuzzleId>) -> Option<u32> {
    let has = |set: u32| tree.sets.iter().any(|s| s.set == set);
    preferred
        .filter(|s| has(*s))
        .or_else(|| today.map(|t| t.set).filter(|s| has(*s)))
        .or_else(|| {
            tree.sets
                .iter()
                .filter(|s| s.puzzles.iter().any(|p| p.parts.iter().any(|tp| !tp.solutions.is_empty())))
                .map(|s| s.set)
                .max()
        })
        .or_else(|| tree.sets.iter().map(|s| s.set).max())
}

/// One row per puzzle of `set`. `part_override` returns the part the user chose for a puzzle
/// (e.g. in its open tab); otherwise [`current_part`] is used.
pub fn day_rows(tree: &TreeModel, set: u32, part_override: impl Fn(&PuzzleId) -> Option<u8>) -> Vec<DayRow> {
    let Some(s) = tree.sets.iter().find(|s| s.set == set) else { return Vec::new() };
    s.puzzles
        .iter()
        .map(|p| {
            let part = part_override(&p.id)
                .filter(|o| p.parts.iter().any(|tp| tp.part.part == *o))
                .unwrap_or_else(|| current_part(p));
            let tp = p.parts.iter().find(|tp| tp.part.part == part);
            let mut solutions = tp.map(|tp| tp.solutions.clone()).unwrap_or_default();
            solutions.sort_by(|a, b| a.name.cmp(&b.name));
            DayRow {
                puzzle: p.id.clone(),
                title: p.title.clone(),
                locked: p.locked,
                stars: p.stars,
                downloaded: p.downloaded,
                parts: p.parts.len().max(1) as u8,
                part,
                part_solved: tp.is_some_and(|tp| tp.solved),
                solutions,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{TreePart, TreeSet};

    fn sol(name: &str) -> TreeSolution {
        TreeSolution { id: SolutionId(format!("s/{name}")), name: name.into(), language: None, sample_verdict: None }
    }

    fn puzzle(set: u32, day: u32, solved: [bool; 2], sols: [&[&str]; 2]) -> TreePuzzle {
        let id = PuzzleId::aoc(set, day);
        TreePuzzle {
            id: id.clone(),
            title: Some(format!("Day {day}")),
            locked: false,
            stars: Some(solved.iter().filter(|s| **s).count() as u8),
            downloaded: false,
            parts: (0..2)
                .map(|i| TreePart {
                    part: id.part(i as u8 + 1),
                    solved: solved[i],
                    solutions: sols[i].iter().map(|n| sol(n)).collect(),
                })
                .collect(),
        }
    }

    fn tree() -> TreeModel {
        TreeModel {
            sets: vec![
                TreeSet {
                    set: 2025,
                    label: "2025".into(),
                    puzzles: vec![puzzle(2025, 1, [false, false], [&[], &[]])],
                    progress: ProgressStatus::Known,
                    fetched_at: None,
                },
                TreeSet {
                    set: 2024,
                    label: "2024".into(),
                    puzzles: vec![
                        puzzle(2024, 1, [false, false], [&["b", "a"], &["a"]]),
                        puzzle(2024, 2, [true, false], [&["x"], &["y"]]),
                        puzzle(2024, 3, [true, true], [&["x"], &["p", "q"]]),
                    ],
                    progress: ProgressStatus::Known,
                    fetched_at: None,
                },
            ],
        }
    }

    #[test]
    fn current_part_follows_progress() {
        let t = tree();
        let rows = day_rows(&t, 2024, |_| None);
        assert_eq!(rows.iter().map(|r| r.part).collect::<Vec<_>>(), vec![1, 2, 2]);
        assert!(!rows[0].part_solved && rows[2].part_solved);
    }

    #[test]
    fn single_vs_multiple_solutions() {
        let rows = day_rows(&tree(), 2024, |_| None);
        // Day 1 part 1: two solutions, sorted → expandable, no inline solution.
        assert!(rows[0].expandable() && rows[0].single().is_none());
        assert_eq!(rows[0].solutions.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["a", "b"]);
        // Day 2 part 2: one solution → inline.
        assert_eq!(rows[1].single().map(|s| s.name.as_str()), Some("y"));
        assert!(!rows[1].expandable());
        assert_eq!(rows[1].effective(None).map(|s| s.name.as_str()), Some("y"));
        assert_eq!(rows[0].effective(Some(&SolutionId("s/b".into()))).map(|s| s.name.as_str()), Some("b"));
    }

    #[test]
    fn part_override_goes_back_to_part_one() {
        let t = tree();
        let rows = day_rows(&t, 2024, |p| (p.puzzle == 2).then_some(1));
        assert_eq!((rows[1].part, rows[1].part_solved), (1, true));
        assert_eq!(rows[1].single().map(|s| s.name.as_str()), Some("x"));
        // Unknown part numbers are ignored.
        let rows = day_rows(&t, 2024, |_| Some(9));
        assert_eq!(rows[0].part, 1);
    }

    #[test]
    fn set_stars_unknown_until_data() {
        let mut t = tree();
        for p in &mut t.sets[1].puzzles {
            p.stars = None;
        }
        for status in [ProgressStatus::Unknown, ProgressStatus::Loading, ProgressStatus::Failed("x".into())] {
            t.sets[1].progress = status.clone();
            assert_eq!(sets(&t)[1].stars, None, "{status:?} without data is unknown, not 0");
        }
        t.sets[1].puzzles[0].stars = Some(0);
        assert_eq!(sets(&t)[1].stars, Some(0), "known zero");
        // Locked puzzles alone don't make stars known...
        let mut t = tree();
        t.sets[1].puzzles.iter_mut().for_each(|p| {
            p.stars = None;
        });
        t.sets[1].puzzles[0].locked = true;
        t.sets[1].puzzles[0].stars = Some(0);
        t.sets[1].progress = ProgressStatus::Loading;
        assert_eq!(sets(&t)[1].stars, None);
        // ...but a fetched set with nothing unlocked yet totals 0.
        t.sets[1].puzzles.iter_mut().for_each(|p| p.locked = true);
        t.sets[1].progress = ProgressStatus::Known;
        assert_eq!(sets(&t)[1].stars, Some(0));
    }

    #[test]
    fn default_set_rules() {
        let t = tree();
        assert_eq!(default_set(&t, Some(2025), None), Some(2025));
        assert_eq!(default_set(&t, Some(1999), Some(&PuzzleId::aoc(2025, 3))), Some(2025));
        assert_eq!(default_set(&t, None, None), Some(2024), "newest set with solutions");
        assert_eq!(default_set(&TreeModel::default(), None, None), None);
        let s = sets(&t);
        assert_eq!((s[1].set, s[1].stars, s[1].with_solutions), (2024, Some(3), 3));
    }
}
