//! Left side panel: the set → puzzle → part → solution tree.
//!
//! [`tree_view`] turns the engine's [`TreeModel`] into display rows (pure, unit tested);
//! [`tree_ui`] draws them and returns the [`Action`]s the user triggered.

use crate::logic::{Badge, verdict_badge};
use crate::{Action, badge_ui};
use adv_app::{Command, Labels, TreeModel};
use adv_core::{PartRef, PuzzleId, SolutionId};
use egui::RichText;
use std::collections::{BTreeMap, HashSet};

#[derive(Debug, Clone, PartialEq)]
pub struct SetView {
    pub set: u32,
    /// `Year 2025  ★ 7`
    pub title: String,
    pub puzzles: Vec<PuzzleView>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PuzzleView {
    pub id: PuzzleId,
    /// `★★ Day 1: Title`, `🔒 Day 9`
    pub label: String,
    pub locked: bool,
    pub parts: Vec<PartView>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PartView {
    pub part: PartRef,
    /// `Part 1 ✔`
    pub label: String,
    pub solved: bool,
    pub solutions: Vec<SolutionView>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SolutionView {
    pub id: SolutionId,
    /// `name (rust)`
    pub label: String,
    pub badge: Option<Badge>,
}

/// Star glyphs for a puzzle: `★` per earned star, `☆` per missing one; `🔒` when locked.
pub fn stars_text(stars: u8, parts: u8, locked: bool) -> String {
    if locked {
        return "🔒".into();
    }
    let earned = stars.min(parts) as usize;
    format!("{}{}", "★".repeat(earned), "☆".repeat(parts as usize - earned))
}

/// Build the display model (sets keep the engine's newest-first order).
pub fn tree_view(tree: &TreeModel, labels: &Labels) -> Vec<SetView> {
    tree.sets
        .iter()
        .map(|s| {
            let total: u32 = s.puzzles.iter().map(|p| p.stars as u32).sum();
            let puzzles = s
                .puzzles
                .iter()
                .map(|p| {
                    let parts_n = p.parts.len().max(1) as u8;
                    let mut label =
                        format!("{} {} {}", stars_text(p.stars, parts_n, p.locked), labels.puzzle, p.id.puzzle);
                    if let Some(t) = p.title.as_deref().filter(|t| !t.is_empty()) {
                        label.push_str(": ");
                        label.push_str(t);
                    }
                    let parts = p
                        .parts
                        .iter()
                        .map(|part| PartView {
                            part: part.part.clone(),
                            label: format!("Part {}{}", part.part.part, if part.solved { " ✔" } else { "" }),
                            solved: part.solved,
                            solutions: part
                                .solutions
                                .iter()
                                .map(|sol| SolutionView {
                                    id: sol.id.clone(),
                                    label: match &sol.language {
                                        Some(l) => format!("{} ({l})", sol.name),
                                        None => sol.name.clone(),
                                    },
                                    badge: sol.sample_verdict.as_ref().map(verdict_badge),
                                })
                                .collect(),
                        })
                        .collect();
                    PuzzleView { id: p.id.clone(), label, locked: p.locked, parts }
                })
                .collect();
            SetView { set: s.set, title: format!("{} {}  ★ {total}", labels.set, s.label), puzzles }
        })
        .collect()
}

/// Per-frame inputs of the tree UI.
pub struct TreeCtx<'a> {
    /// Selected solution per part, for open puzzles.
    pub selected: &'a BTreeMap<PuzzleId, BTreeMap<u8, SolutionId>>,
    /// The puzzle of the focused tab.
    pub active: Option<&'a PuzzleId>,
    /// Sets currently expanded (maintained by the caller; used to call `select_set` once).
    pub expanded: &'a mut HashSet<u32>,
}

/// Draw the tree. Returns the actions (open, pick, scaffold dialog, select_set).
pub fn tree_ui(ui: &mut egui::Ui, sets: &[SetView], cx: TreeCtx<'_>) -> Vec<Action> {
    let mut out = Vec::new();
    if sets.is_empty() {
        ui.weak("No sets yet.");
    }
    for (i, set) in sets.iter().enumerate() {
        let resp = egui::CollapsingHeader::new(RichText::new(&set.title).strong())
            .id_salt(("tree-set", set.set))
            .default_open(i == 0)
            .show(ui, |ui| {
                for p in &set.puzzles {
                    puzzle_ui(ui, p, &cx, &mut out);
                }
            });
        let open = resp.body_returned.is_some();
        if open && cx.expanded.insert(set.set) {
            out.push(Action::SelectSet(set.set));
        } else if !open {
            cx.expanded.remove(&set.set);
        }
    }
    out
}

fn puzzle_ui(ui: &mut egui::Ui, p: &PuzzleView, cx: &TreeCtx<'_>, out: &mut Vec<Action>) {
    let id = ui.make_persistent_id(("tree-puzzle", p.id.set, p.id.puzzle));
    let has_solutions = p.parts.iter().any(|x| !x.solutions.is_empty());
    let state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, has_solutions);
    let active = cx.active == Some(&p.id);
    let text = if p.locked { RichText::new(&p.label).weak() } else { RichText::new(&p.label) };
    state
        .show_header(ui, |ui| {
            let r = ui.selectable_label(active, text);
            if r.clicked() && !p.locked {
                out.push(Action::Send(Command::Open(p.id.clone())));
                out.push(Action::Focus(p.id.clone()));
            }
            if p.locked { r.on_hover_text("locked: not unlocked yet") } else { r }.context_menu(|ui| {
                if ui.button("Open").clicked() {
                    out.push(Action::Send(Command::Open(p.id.clone())));
                    out.push(Action::Focus(p.id.clone()));
                    ui.close();
                }
                if ui.button("New solution…").clicked() {
                    out.push(Action::Scaffold { id: p.id.clone(), part: None });
                    ui.close();
                }
            });
        })
        .body(|ui| {
            for part in &p.parts {
                part_ui(ui, p, part, cx, out);
            }
        });
}

fn part_ui(ui: &mut egui::Ui, p: &PuzzleView, part: &PartView, cx: &TreeCtx<'_>, out: &mut Vec<Action>) {
    let label = if part.solved {
        RichText::new(&part.label).color(crate::tone_color(ui, crate::logic::Tone::Good))
    } else {
        RichText::new(&part.label)
    };
    ui.label(label).context_menu(|ui| {
        if ui.button("New solution…").clicked() {
            out.push(Action::Scaffold { id: p.id.clone(), part: Some(part.part.part) });
            ui.close();
        }
    });
    ui.indent(("tree-part", p.id.set, p.id.puzzle, part.part.part), |ui| {
        if part.solutions.is_empty() {
            ui.weak("no solutions");
        }
        let selected = cx.selected.get(&p.id).and_then(|m| m.get(&part.part.part));
        for sol in &part.solutions {
            ui.horizontal(|ui| {
                let is_sel = selected == Some(&sol.id);
                let r = ui.selectable_label(is_sel, &sol.label).on_hover_text(&sol.id.0);
                if r.clicked() {
                    out.push(Action::Send(Command::Open(p.id.clone())));
                    out.push(Action::Send(Command::PickSolution { part: part.part.clone(), solution: sol.id.clone() }));
                    out.push(Action::Focus(p.id.clone()));
                }
                if let Some(b) = &sol.badge {
                    badge_ui(ui, b);
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use adv_app::{TreePart, TreePuzzle, TreeSet, TreeSolution};
    use adv_core::verdict::Verdict;

    fn labels() -> Labels {
        Labels { event: "Advent of Code", set: "Year", puzzle: "Day" }
    }

    fn model() -> TreeModel {
        let id = PuzzleId::aoc(2025, 1);
        TreeModel {
            sets: vec![
                TreeSet {
                    set: 2025,
                    label: "2025".into(),
                    puzzles: vec![
                        TreePuzzle {
                            id: id.clone(),
                            title: Some("Secret Entrance".into()),
                            locked: false,
                            stars: 1,
                            parts: vec![
                                TreePart {
                                    part: id.part(1),
                                    solved: true,
                                    solutions: vec![TreeSolution {
                                        id: SolutionId("solutions/2025/day01/rust".into()),
                                        name: "rust".into(),
                                        language: Some("rust".into()),
                                        sample_verdict: Some(Verdict::Pass),
                                    }],
                                },
                                TreePart { part: id.part(2), solved: false, solutions: vec![] },
                            ],
                        },
                        TreePuzzle {
                            id: PuzzleId::aoc(2025, 9),
                            title: None,
                            locked: true,
                            stars: 0,
                            parts: vec![
                                TreePart { part: PuzzleId::aoc(2025, 9).part(1), solved: false, solutions: vec![] },
                                TreePart { part: PuzzleId::aoc(2025, 9).part(2), solved: false, solutions: vec![] },
                            ],
                        },
                    ],
                },
                TreeSet { set: 2024, label: "2024".into(), puzzles: vec![] },
            ],
        }
    }

    #[test]
    fn stars() {
        assert_eq!(stars_text(0, 2, false), "☆☆");
        assert_eq!(stars_text(1, 2, false), "★☆");
        assert_eq!(stars_text(5, 2, false), "★★");
        assert_eq!(stars_text(2, 2, true), "🔒");
    }

    #[test]
    fn builds_rows() {
        let v = tree_view(&model(), &labels());
        assert_eq!(v.len(), 2);
        assert_eq!(v[0].set, 2025, "newest first is preserved");
        assert_eq!(v[0].title, "Year 2025  ★ 1");
        let p = &v[0].puzzles[0];
        assert_eq!(p.label, "★☆ Day 1: Secret Entrance");
        assert_eq!(p.parts[0].label, "Part 1 ✔");
        assert_eq!(p.parts[1].label, "Part 2");
        let s = &p.parts[0].solutions[0];
        assert_eq!(s.label, "rust (rust)");
        assert_eq!(s.badge.as_ref().unwrap().text, "PASS");
        let locked = &v[0].puzzles[1];
        assert!(locked.locked);
        assert_eq!(locked.label, "🔒 Day 9");
        assert!(v[1].puzzles.is_empty());
    }
}
