//! The left pane: the simplified puzzle list of [`adv_app::days`].
//!
//! One year (set) at a time, one row per day showing that day's current part. A day whose part
//! has several solutions can be expanded into indented solution rows; a day with zero or one
//! solution never expands.

use adv_app::days::{self, DayRow};
use adv_app::{TreeModel, TreePart};
use adv_core::{PartRef, PuzzleId, SolutionId};
use std::collections::{HashMap, HashSet};

/// Identity of a visible row, stable across rebuilds.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RowKey {
    Day(PuzzleId),
    /// A solution row under an expanded multi-solution day.
    Solution(PuzzleId, SolutionId),
}

impl RowKey {
    pub fn puzzle(&self) -> &PuzzleId {
        match self {
            RowKey::Day(p) | RowKey::Solution(p, _) => p,
        }
    }
}

/// One visible row; `day` indexes [`ListUi::days`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub key: RowKey,
    pub day: usize,
}

/// The year shown, its day rows, expansion and the cursor.
#[derive(Debug, Default)]
pub struct ListUi {
    /// The year (set) shown, from [`days::default_set`].
    pub set: Option<u32>,
    /// The year the user picked in this session (`<`/`>`/`y`/click); wins over everything.
    pub chosen: Option<u32>,
    /// The day rows of `set`.
    pub days: Vec<DayRow>,
    /// Days expanded into their solutions (only meaningful for multi-solution days).
    pub expanded: HashSet<PuzzleId>,
    pub rows: Vec<Row>,
    pub cursor: usize,
    /// First visible row (kept in view by the renderer).
    pub offset: usize,
}

impl ListUi {
    pub fn current(&self) -> Option<&Row> {
        self.rows.get(self.cursor)
    }

    /// The day row under the cursor (the parent day for a solution row).
    pub fn current_day(&self) -> Option<&DayRow> {
        self.current().and_then(|r| self.days.get(r.day))
    }

    pub fn day_of(&self, row: &Row) -> Option<&DayRow> {
        self.days.get(row.day)
    }

    pub fn is_expanded(&self, day: &DayRow) -> bool {
        day.expandable() && self.expanded.contains(&day.puzzle)
    }

    /// Recompute the year, the days and the rows. `fallback` is the year to prefer when the user
    /// hasn't chosen one (the year of `TuiOptions.open`); `overrides` maps open puzzles to the
    /// part their tab shows. The cursor stays on the same row when it still exists, else on its
    /// day, else it is clamped.
    pub fn rebuild(&mut self, tree: &TreeModel, fallback: Option<u32>, overrides: &HashMap<PuzzleId, u8>) {
        let keep = self.current().map(|r| r.key.clone());
        let set = days::default_set(tree, self.chosen.or(fallback), None);
        if set != self.set {
            self.offset = 0;
        }
        self.set = set;
        self.days = set.map(|s| days::day_rows(tree, s, |p| overrides.get(p).copied())).unwrap_or_default();
        let mut rows = Vec::new();
        for (i, d) in self.days.iter().enumerate() {
            rows.push(Row { key: RowKey::Day(d.puzzle.clone()), day: i });
            if self.is_expanded(d) {
                for s in &d.solutions {
                    rows.push(Row { key: RowKey::Solution(d.puzzle.clone(), s.id.clone()), day: i });
                }
            }
        }
        self.rows = rows;
        if let Some(k) = keep {
            self.focus(&k);
        }
        self.cursor = self.cursor.min(self.rows.len().saturating_sub(1));
    }

    /// Move the cursor to `key`, or to its day. Returns whether `key` itself was found.
    pub fn focus(&mut self, key: &RowKey) -> bool {
        if let Some(i) = self.rows.iter().position(|r| &r.key == key) {
            self.cursor = i;
            return true;
        }
        let day = RowKey::Day(key.puzzle().clone());
        if let Some(i) = self.rows.iter().position(|r| r.key == day) {
            self.cursor = i;
        }
        false
    }

    /// The year `step` positions away in [`days::sets`] order, where a positive step goes to a
    /// **newer** year (`>`/`▸`) and a negative one to an older year (`<`/`◂`). `None` at the ends.
    pub fn neighbour(&self, tree: &TreeModel, step: i32) -> Option<u32> {
        let sets = days::sets(tree);
        let cur = sets.iter().position(|s| Some(s.set) == self.set)? as i32;
        // `sets` is newest first: newer = lower index.
        let i = cur - step;
        (i >= 0).then(|| sets.get(i as usize).map(|s| s.set)).flatten()
    }
}

/// Find a part anywhere in the tree.
pub fn find_part<'a>(tree: &'a TreeModel, part: &PartRef) -> Option<&'a TreePart> {
    tree.sets
        .iter()
        .filter(|s| s.set == part.puzzle.set)
        .flat_map(|s| &s.puzzles)
        .find(|p| p.id == part.puzzle)?
        .parts
        .iter()
        .find(|p| &p.part == part)
}
