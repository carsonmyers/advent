//! Building the [`TreeModel`] from the registry, the provider's calendar, state and caches.

use crate::{ProgressStatus, TreeModel, TreePart, TreePuzzle, TreeSet, TreeSolution};
use adv_core::provider::{Provider, SetProgress};
use adv_core::state::State;
use adv_core::verdict::Verdict;
use adv_core::{PartRef, PuzzleId, Registry, SolutionId};
use chrono::{DateTime, Utc};
use std::collections::{BTreeSet, HashMap, HashSet};

pub(crate) struct TreeInputs<'a> {
    pub provider: &'a dyn Provider,
    pub registry: &'a Registry,
    pub state: &'a State,
    /// Progress data per set (from the local cache or a fetch). Absent = unknown.
    pub progress: &'a HashMap<u32, SetProgress>,
    /// When each entry of `progress` was fetched.
    pub fetched_at: &'a HashMap<u32, DateTime<Utc>>,
    /// Explicit statuses (`Loading` / `Failed`). Absent = `Known` if `progress` has the set, else
    /// `Unknown`.
    pub status: &'a HashMap<u32, ProgressStatus>,
    /// Puzzles whose description is in the provider cache ("read").
    pub downloaded: &'a HashSet<PuzzleId>,
    pub titles: &'a HashMap<PuzzleId, String>,
    pub verdicts: &'a HashMap<(PartRef, SolutionId), Verdict>,
    pub now: DateTime<Utc>,
}

/// Sets newest first; within a set every puzzle `1..=puzzles_in_set` (locked ones flagged) plus
/// any puzzle a solution claims; within a puzzle parts `1..=parts_per_puzzle` plus any part a
/// solution claims. Registry entries of other events are ignored.
///
/// Stars: `None` while the set has no progress data (never fetched, or the first fetch is still in
/// flight / failed), even if parts are solved locally: a lower bound would look like a real count.
/// Local solves still mark the parts `solved`. With progress data, a puzzle's stars are the higher
/// of the provider's count and the parts solved locally (a fresh Correct before the re-fetch).
pub(crate) fn build(i: &TreeInputs<'_>) -> TreeModel {
    let event = i.provider.event();
    let ppp = i.provider.parts_per_puzzle();
    let mut sets: BTreeSet<u32> = i.provider.sets(i.now).into_iter().collect();
    for p in i.registry.by_part.keys().filter(|p| p.puzzle.event == event) {
        sets.insert(p.puzzle.set);
    }
    let sets = sets
        .into_iter()
        .rev()
        .map(|set| {
            let mut numbers: BTreeSet<u32> = (1..=i.provider.puzzles_in_set(set)).collect();
            for p in i.registry.by_part.keys().filter(|p| p.puzzle.event == event && p.puzzle.set == set) {
                numbers.insert(p.puzzle.puzzle);
            }
            let progress = i.progress.get(&set);
            let puzzles = numbers
                .into_iter()
                .map(|n| {
                    let id = PuzzleId { event: event.clone(), set, puzzle: n };
                    puzzle(i, id, ppp, progress.map(|p| p.stars.get(&n).copied().unwrap_or(0)))
                })
                .collect();
            let status = i.status.get(&set).cloned().unwrap_or(if progress.is_some() {
                ProgressStatus::Known
            } else {
                ProgressStatus::Unknown
            });
            let fetched_at = progress.and_then(|_| i.fetched_at.get(&set).copied());
            TreeSet { set, label: set.to_string(), puzzles, progress: status, fetched_at }
        })
        .collect();
    TreeModel { sets }
}

fn puzzle(i: &TreeInputs<'_>, id: PuzzleId, ppp: u8, progress_stars: Option<u8>) -> TreePuzzle {
    let mut parts: BTreeSet<u8> = (1..=ppp).collect();
    parts.extend(i.registry.parts_of(&id));
    let parts: Vec<TreePart> = parts
        .into_iter()
        .map(|p| {
            let part = id.part(p);
            let solved = i.state.is_solved(&part) || progress_stars.is_some_and(|s| s >= p);
            let solutions = i
                .registry
                .candidates(&part)
                .into_iter()
                .map(|s| TreeSolution {
                    id: s.id.clone(),
                    name: s.name().to_string(),
                    language: s.language().map(str::to_string),
                    sample_verdict: i.verdicts.get(&(part.clone(), s.id.clone())).cloned(),
                })
                .collect();
            TreePart { part, solved, solutions }
        })
        .collect();
    let solved_parts = parts.iter().filter(|p| p.solved).count() as u8;
    TreePuzzle {
        title: i.titles.get(&id).cloned(),
        locked: !i.provider.is_unlocked(&id, i.now),
        stars: progress_stars.map(|s| s.max(solved_parts)),
        downloaded: i.downloaded.contains(&id),
        id,
        parts,
    }
}

/// Combine the verdicts of all sample runs of one (part, solution): the worst one wins
/// (Fail > KnownWrong > NoAnswer > Unknown > Pass).
pub(crate) fn aggregate<'a>(verdicts: impl IntoIterator<Item = &'a Verdict>) -> Option<Verdict> {
    fn rank(v: &Verdict) -> u8 {
        match v {
            Verdict::Pass => 0,
            Verdict::Unknown => 1,
            Verdict::NoAnswer => 2,
            Verdict::KnownWrong { .. } => 3,
            Verdict::Fail { .. } => 4,
        }
    }
    verdicts.into_iter().max_by_key(|v| rank(v)).cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aggregate_takes_worst() {
        let fail = Verdict::Fail { expected: "1".into() };
        assert_eq!(aggregate([&Verdict::Pass, &fail, &Verdict::Unknown]), Some(fail));
        assert_eq!(aggregate([&Verdict::Pass, &Verdict::Pass]), Some(Verdict::Pass));
        assert_eq!(aggregate(std::iter::empty()), None);
    }
}
