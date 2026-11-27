//! The left pane: a flattened, collapsible view of the engine's [`TreeModel`].

use adv_app::{TreeModel, TreePart, TreePuzzle, TreeSet, TreeSolution};
use adv_core::{PartRef, PuzzleId, SolutionId};
use std::collections::HashSet;

/// Identity of a tree node, stable across tree rebuilds.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum NodeKey {
    Set(u32),
    Puzzle(PuzzleId),
    Part(PartRef),
    Solution(PartRef, SolutionId),
}

impl NodeKey {
    /// The set this node belongs to.
    pub fn set(&self) -> u32 {
        match self {
            NodeKey::Set(s) => *s,
            NodeKey::Puzzle(p) => p.set,
            NodeKey::Part(p) | NodeKey::Solution(p, _) => p.puzzle.set,
        }
    }
    /// The puzzle this node belongs to (none for a set).
    pub fn puzzle(&self) -> Option<&PuzzleId> {
        match self {
            NodeKey::Set(_) => None,
            NodeKey::Puzzle(p) => Some(p),
            NodeKey::Part(p) | NodeKey::Solution(p, _) => Some(&p.puzzle),
        }
    }
}

/// One visible row. `path` indexes into the `TreeModel` (set, puzzle, part, solution).
#[derive(Debug, Clone)]
pub struct Row {
    pub key: NodeKey,
    pub depth: u8,
    pub expandable: bool,
    pub expanded: bool,
    pub path: [usize; 4],
}

/// Expansion state + cursor over the flattened rows.
#[derive(Debug, Default)]
pub struct TreeUi {
    /// Expanded sets and puzzles (collapsed by default).
    pub expanded: HashSet<NodeKey>,
    /// Collapsed parts (expanded by default).
    pub collapsed: HashSet<NodeKey>,
    pub rows: Vec<Row>,
    pub cursor: usize,
    /// First visible row (kept in view by the renderer).
    pub offset: usize,
}

impl TreeUi {
    pub fn is_expanded(&self, key: &NodeKey) -> bool {
        match key {
            NodeKey::Set(_) | NodeKey::Puzzle(_) => self.expanded.contains(key),
            NodeKey::Part(_) => !self.collapsed.contains(key),
            NodeKey::Solution(..) => false,
        }
    }

    pub fn set_expanded(&mut self, key: &NodeKey, on: bool) {
        match key {
            NodeKey::Set(_) | NodeKey::Puzzle(_) => {
                if on {
                    self.expanded.insert(key.clone());
                } else {
                    self.expanded.remove(key);
                }
            }
            NodeKey::Part(_) => {
                if on {
                    self.collapsed.remove(key);
                } else {
                    self.collapsed.insert(key.clone());
                }
            }
            NodeKey::Solution(..) => {}
        }
    }

    pub fn current(&self) -> Option<&Row> {
        self.rows.get(self.cursor)
    }

    /// Recompute the rows, keeping the cursor on the same node when it is still visible (else
    /// on its nearest visible ancestor, else clamped).
    pub fn rebuild(&mut self, tree: &TreeModel) {
        let keep = self.current().map(|r| r.key.clone());
        let mut rows = Vec::new();
        for (si, set) in tree.sets.iter().enumerate() {
            let skey = NodeKey::Set(set.set);
            let sx = self.is_expanded(&skey);
            rows.push(Row {
                key: skey,
                depth: 0,
                expandable: !set.puzzles.is_empty(),
                expanded: sx,
                path: [si, 0, 0, 0],
            });
            if !sx {
                continue;
            }
            for (pi, pz) in set.puzzles.iter().enumerate() {
                let pkey = NodeKey::Puzzle(pz.id.clone());
                let expandable = !pz.locked && !pz.parts.is_empty();
                let px = expandable && self.is_expanded(&pkey);
                rows.push(Row { key: pkey, depth: 1, expandable, expanded: px, path: [si, pi, 0, 0] });
                if !px {
                    continue;
                }
                for (ki, part) in pz.parts.iter().enumerate() {
                    let kkey = NodeKey::Part(part.part.clone());
                    let expandable = !part.solutions.is_empty();
                    let kx = expandable && self.is_expanded(&kkey);
                    rows.push(Row { key: kkey, depth: 2, expandable, expanded: kx, path: [si, pi, ki, 0] });
                    if !kx {
                        continue;
                    }
                    for (li, sol) in part.solutions.iter().enumerate() {
                        rows.push(Row {
                            key: NodeKey::Solution(part.part.clone(), sol.id.clone()),
                            depth: 3,
                            expandable: false,
                            expanded: false,
                            path: [si, pi, ki, li],
                        });
                    }
                }
            }
        }
        self.rows = rows;
        if let Some(k) = keep {
            self.focus(&k);
        }
        self.cursor = self.cursor.min(self.rows.len().saturating_sub(1));
    }

    /// Move the cursor to `key`, or to its closest visible ancestor. Returns whether `key`
    /// itself was found.
    pub fn focus(&mut self, key: &NodeKey) -> bool {
        if let Some(i) = self.rows.iter().position(|r| &r.key == key) {
            self.cursor = i;
            return true;
        }
        let parents: Vec<NodeKey> = match key {
            NodeKey::Solution(p, _) => {
                vec![NodeKey::Part(p.clone()), NodeKey::Puzzle(p.puzzle.clone()), NodeKey::Set(p.puzzle.set)]
            }
            NodeKey::Part(p) => vec![NodeKey::Puzzle(p.puzzle.clone()), NodeKey::Set(p.puzzle.set)],
            NodeKey::Puzzle(p) => vec![NodeKey::Set(p.set)],
            NodeKey::Set(_) => vec![],
        };
        for p in parents {
            if let Some(i) = self.rows.iter().position(|r| r.key == p) {
                self.cursor = i;
                break;
            }
        }
        false
    }

    /// Index of the parent row of the cursor.
    pub fn parent_of_cursor(&self) -> Option<usize> {
        let depth = self.current()?.depth;
        if depth == 0 {
            return None;
        }
        (0..self.cursor).rev().find(|&i| self.rows[i].depth < depth)
    }
}

/// Look up the nodes along a row's path.
pub fn set_of<'a>(tree: &'a TreeModel, row: &Row) -> Option<&'a TreeSet> {
    tree.sets.get(row.path[0])
}
pub fn puzzle_of<'a>(tree: &'a TreeModel, row: &Row) -> Option<&'a TreePuzzle> {
    set_of(tree, row)?.puzzles.get(row.path[1])
}
pub fn part_of<'a>(tree: &'a TreeModel, row: &Row) -> Option<&'a TreePart> {
    puzzle_of(tree, row)?.parts.get(row.path[2])
}
pub fn solution_of<'a>(tree: &'a TreeModel, row: &Row) -> Option<&'a TreeSolution> {
    part_of(tree, row)?.solutions.get(row.path[3])
}

/// Find a puzzle anywhere in the tree.
pub fn find_puzzle<'a>(tree: &'a TreeModel, id: &PuzzleId) -> Option<&'a TreePuzzle> {
    tree.sets.iter().filter(|s| s.set == id.set).flat_map(|s| &s.puzzles).find(|p| &p.id == id)
}

/// Find a part anywhere in the tree.
pub fn find_part<'a>(tree: &'a TreeModel, part: &PartRef) -> Option<&'a TreePart> {
    find_puzzle(tree, &part.puzzle)?.parts.iter().find(|p| &p.part == part)
}
