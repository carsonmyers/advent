//! Left side panel: a year picker and one row per day of that year.
//!
//! The rows come from the shared view-model [`adv_app::days`]: each row shows the puzzle's current
//! part (the first unsolved one, or the part chosen in its open tab), the solution inline when
//! there is exactly one, and a collapsible list only when there are several.
//!
//! [`year_entries`] and [`list_view`] are pure (unit tested); [`year_picker_ui`] and [`list_ui`]
//! draw them and return the [`Action`]s the user triggered.

use crate::logic::{Badge, Tone, verdict_badge};
use crate::{Action, badge_ui, tone_color};
use adv_app::days::{self, DayRow, SetEntry};
use adv_app::{Command, TreeModel, TreeSolution};
use adv_core::{PuzzleId, SolutionId};
use egui::RichText;
use std::collections::BTreeMap;

// ------------------------------------------------------------------ year picker

/// One entry of the year picker.
#[derive(Debug, Clone, PartialEq)]
pub struct YearEntry {
    pub set: u32,
    /// `2024 · 11★` (the combo's closed text).
    pub short: String,
    /// `2024 · 11★ · 5 with solutions` (the dropdown entry).
    pub long: String,
}

/// The picker entries, newest first (the tree's order).
pub fn year_entries(tree: &TreeModel) -> Vec<YearEntry> {
    days::sets(tree).iter().map(year_entry).collect()
}

fn year_entry(e: &SetEntry) -> YearEntry {
    let short = format!("{} · {}★", e.label, e.stars.unwrap_or(0));
    let long = format!("{short} · {} with solutions", e.with_solutions);
    YearEntry { set: e.set, short, long }
}

/// The years before and after `year` for ◀ (older) and ▶ (newer). `entries` are newest first.
pub fn neighbours(entries: &[YearEntry], year: u32) -> (Option<u32>, Option<u32>) {
    let Some(i) = entries.iter().position(|e| e.set == year) else { return (None, None) };
    let older = entries.get(i + 1).map(|e| e.set);
    let newer = i.checked_sub(1).map(|j| entries[j].set);
    (older, newer)
}

/// Draw `◀ [2024 · 11★ ▾] ▶`. Returns the newly chosen year, if the user changed it.
pub fn year_picker_ui(ui: &mut egui::Ui, entries: &[YearEntry], year: Option<u32>) -> Option<u32> {
    let mut chosen = None;
    let Some(year) = year else {
        ui.weak("No years yet.");
        return None;
    };
    let (older, newer) = neighbours(entries, year);
    ui.horizontal(|ui| {
        if ui.add_enabled(older.is_some(), egui::Button::new("◀")).on_hover_text("previous year").clicked() {
            chosen = older;
        }
        let current =
            entries.iter().find(|e| e.set == year).map(|e| e.short.clone()).unwrap_or_else(|| year.to_string());
        egui::ComboBox::from_id_salt("adv-year").selected_text(RichText::new(current).strong()).show_ui(ui, |ui| {
            for e in entries {
                if ui.selectable_label(e.set == year, &e.long).clicked() && e.set != year {
                    chosen = Some(e.set);
                }
            }
        });
        if ui.add_enabled(newer.is_some(), egui::Button::new("▶")).on_hover_text("next year").clicked() {
            chosen = newer;
        }
    });
    chosen
}

// ------------------------------------------------------------------ day rows

#[derive(Debug, Clone, PartialEq)]
pub struct SolutionView {
    pub id: SolutionId,
    /// `name (rust)`
    pub label: String,
    pub badge: Option<Badge>,
}

/// What a day row shows on the right of its title.
#[derive(Debug, Clone, PartialEq)]
pub enum RowBody {
    /// `no solution`
    None,
    /// Exactly one solution, shown inline.
    Single(SolutionView),
    /// Several solutions: the row is collapsible and lists them.
    Many(Vec<SolutionView>),
}

/// One displayed day.
#[derive(Debug, Clone, PartialEq)]
pub struct RowView {
    pub id: PuzzleId,
    /// `★☆`, `🔒` when locked.
    pub stars: String,
    /// `Day 1: Title`
    pub label: String,
    pub locked: bool,
    /// The part the row represents.
    pub part: u8,
    pub part_solved: bool,
    /// `part 2`
    pub chip: String,
    pub body: RowBody,
}

/// Star glyphs for a puzzle: `★` per earned star, `☆` per missing one; `🔒` when locked.
pub fn stars_text(stars: u8, parts: u8, locked: bool) -> String {
    if locked {
        return "🔒".into();
    }
    let earned = stars.min(parts) as usize;
    format!("{}{}", "★".repeat(earned), "☆".repeat(parts as usize - earned))
}

fn solution_view(s: &TreeSolution) -> SolutionView {
    SolutionView {
        id: s.id.clone(),
        label: match &s.language {
            Some(l) => format!("{} ({l})", s.name),
            None => s.name.clone(),
        },
        badge: s.sample_verdict.as_ref().map(verdict_badge),
    }
}

fn row_view(r: &DayRow, puzzle_label: &str) -> RowView {
    let mut label = format!("{puzzle_label} {}", r.puzzle.puzzle);
    if let Some(t) = r.title.as_deref().filter(|t| !t.is_empty()) {
        label.push_str(": ");
        label.push_str(t);
    }
    let body = match (r.single(), r.expandable()) {
        (Some(s), _) => RowBody::Single(solution_view(s)),
        (None, true) => RowBody::Many(r.solutions.iter().map(solution_view).collect()),
        (None, false) => RowBody::None,
    };
    RowView {
        id: r.puzzle.clone(),
        stars: stars_text(r.stars.unwrap_or(0), r.parts, r.locked),
        label,
        locked: r.locked,
        part: r.part,
        part_solved: r.part_solved,
        chip: format!("part {}", r.part),
        body,
    }
}

/// The rows of `year`. `part_override` is the part shown in a puzzle's open tab, if any.
pub fn list_view(
    tree: &TreeModel,
    year: u32,
    puzzle_label: &str,
    part_override: impl Fn(&PuzzleId) -> Option<u8>,
) -> Vec<RowView> {
    days::day_rows(tree, year, part_override).iter().map(|r| row_view(r, puzzle_label)).collect()
}

/// Per-frame inputs of the list UI.
pub struct ListCtx<'a> {
    /// Selected solution per part, for open puzzles.
    pub selected: &'a BTreeMap<PuzzleId, BTreeMap<u8, SolutionId>>,
    /// The puzzle of the focused tab.
    pub active: Option<&'a PuzzleId>,
}

/// Draw the day rows. Returns the actions (open, pick, scaffold dialog).
pub fn list_ui(ui: &mut egui::Ui, rows: &[RowView], cx: &ListCtx<'_>) -> Vec<Action> {
    let mut out = Vec::new();
    if rows.is_empty() {
        ui.weak("No puzzles in this year yet.");
    }
    for r in rows {
        match &r.body {
            RowBody::Many(sols) => {
                let id = ui.make_persistent_id(("day-row", r.id.set, r.id.puzzle));
                egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, true)
                    .show_header(ui, |ui| {
                        header_ui(ui, r, cx, &mut out);
                        ui.weak(format!("{} solutions", sols.len()));
                    })
                    .body(|ui| {
                        let selected = cx.selected.get(&r.id).and_then(|m| m.get(&r.part));
                        for s in sols {
                            ui.horizontal(|ui| {
                                let r2 = ui.selectable_label(selected == Some(&s.id), &s.label).on_hover_text(&s.id.0);
                                if r2.clicked() {
                                    out.push(Action::Send(Command::Open(r.id.clone())));
                                    out.push(Action::Send(Command::PickSolution {
                                        part: r.id.part(r.part),
                                        solution: s.id.clone(),
                                    }));
                                    out.push(Action::Focus(r.id.clone()));
                                }
                                if let Some(b) = &s.badge {
                                    badge_ui(ui, b);
                                }
                            });
                        }
                    });
            }
            body => {
                ui.horizontal(|ui| {
                    // Line up with the rows that have a disclosure triangle.
                    ui.add_space(ui.spacing().indent);
                    header_ui(ui, r, cx, &mut out);
                    match body {
                        RowBody::Single(s) => {
                            ui.weak(&s.label).on_hover_text(&s.id.0);
                            if let Some(b) = &s.badge {
                                badge_ui(ui, b);
                            }
                        }
                        _ => {
                            ui.weak("no solution");
                        }
                    }
                });
            }
        }
    }
    out
}

/// Stars, the part chip and the clickable title.
fn header_ui(ui: &mut egui::Ui, r: &RowView, cx: &ListCtx<'_>, out: &mut Vec<Action>) {
    let dim = |t: RichText| if r.locked { t.weak() } else { t };
    ui.label(dim(RichText::new(&r.stars).color(tone_color(ui, Tone::Warn))));
    // The chip comes before the (variable-width) day label so chips line up in a column.
    if r.locked {
        badge_ui(ui, &Badge { text: "locked".into(), tone: Tone::Neutral, hint: Some("not unlocked yet".into()) });
    } else {
        let tone = if r.part_solved { Tone::Good } else { Tone::Neutral };
        let hint = if r.part_solved { "solved; pick another part in the tab" } else { "the part to solve next" };
        badge_ui(ui, &Badge { text: r.chip.clone(), tone, hint: Some(hint.into()) });
    }
    let resp = ui.selectable_label(cx.active == Some(&r.id), dim(RichText::new(&r.label)));
    if resp.clicked() && !r.locked {
        out.push(Action::Send(Command::Open(r.id.clone())));
        out.push(Action::Focus(r.id.clone()));
    }
    if r.locked { resp.on_hover_text("locked: not unlocked yet") } else { resp }.context_menu(|ui| {
        if ui.button("Open").clicked() {
            out.push(Action::Send(Command::Open(r.id.clone())));
            out.push(Action::Focus(r.id.clone()));
            ui.close();
        }
        if ui.button("New solution…").clicked() {
            out.push(Action::Scaffold { id: r.id.clone(), part: Some(r.part) });
            ui.close();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use adv_app::{TreePart, TreePuzzle, TreeSet};
    use adv_core::verdict::Verdict;

    fn sol(name: &str, verdict: Option<Verdict>) -> TreeSolution {
        TreeSolution {
            id: SolutionId(format!("solutions/{name}")),
            name: name.into(),
            language: Some("python".into()),
            sample_verdict: verdict,
        }
    }

    fn puzzle(set: u32, day: u32, title: &str, solved: [bool; 2], sols: [Vec<TreeSolution>; 2]) -> TreePuzzle {
        let id = PuzzleId::aoc(set, day);
        let [s1, s2] = sols;
        TreePuzzle {
            id: id.clone(),
            title: Some(title.into()),
            locked: false,
            stars: Some(solved.iter().filter(|s| **s).count() as u8),
            downloaded: true,
            parts: vec![
                TreePart { part: id.part(1), solved: solved[0], solutions: s1 },
                TreePart { part: id.part(2), solved: solved[1], solutions: s2 },
            ],
        }
    }

    fn model() -> TreeModel {
        let locked = TreePuzzle {
            id: PuzzleId::aoc(2025, 9),
            title: None,
            locked: true,
            stars: Some(0),
            downloaded: false,
            parts: vec![
                TreePart { part: PuzzleId::aoc(2025, 9).part(1), solved: false, solutions: vec![] },
                TreePart { part: PuzzleId::aoc(2025, 9).part(2), solved: false, solutions: vec![] },
            ],
        };
        TreeModel {
            sets: vec![
                TreeSet {
                    set: 2025,
                    label: "2025".into(),
                    puzzles: vec![puzzle(2025, 1, "Newer Puzzle", [false, false], [vec![], vec![]]), locked],
                    progress: adv_app::ProgressStatus::Known,
                    fetched_at: None,
                },
                TreeSet {
                    set: 2024,
                    label: "2024".into(),
                    puzzles: vec![
                        puzzle(
                            2024,
                            1,
                            "Historian Hysteria",
                            [true, false],
                            [vec![sol("py-check", Some(Verdict::Pass))], vec![sol("py-two", Some(Verdict::Pass))]],
                        ),
                        puzzle(
                            2024,
                            2,
                            "Red-Nosed Reports",
                            [false, false],
                            [vec![sol("zeta", None), sol("alpha", Some(Verdict::Pass))], vec![]],
                        ),
                    ],
                    progress: adv_app::ProgressStatus::Known,
                    fetched_at: None,
                },
                TreeSet {
                    set: 2023,
                    label: "2023".into(),
                    puzzles: vec![],
                    progress: adv_app::ProgressStatus::Known,
                    fetched_at: None,
                },
            ],
        }
    }

    fn draw(rows: &[RowView], selected: &BTreeMap<PuzzleId, BTreeMap<u8, SolutionId>>) -> Vec<String> {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
            list_ui(ui, rows, &ListCtx { selected, active: None });
        });
        out.textures_delta.clear();
        crate::shape_texts(&out.shapes)
    }

    fn has(texts: &[String], needle: &str) -> bool {
        texts.iter().any(|t| t.contains(needle))
    }

    #[test]
    fn stars() {
        assert_eq!(stars_text(0, 2, false), "☆☆");
        assert_eq!(stars_text(1, 2, false), "★☆");
        assert_eq!(stars_text(5, 2, false), "★★");
        assert_eq!(stars_text(2, 2, true), "🔒");
    }

    #[test]
    fn year_picker_entries_and_neighbours() {
        let e = year_entries(&model());
        assert_eq!(e.iter().map(|e| e.set).collect::<Vec<_>>(), vec![2025, 2024, 2023]);
        assert_eq!(e[1].short, "2024 · 1★");
        assert_eq!(e[1].long, "2024 · 1★ · 2 with solutions");
        assert_eq!(neighbours(&e, 2025), (Some(2024), None));
        assert_eq!(neighbours(&e, 2024), (Some(2023), Some(2025)));
        assert_eq!(neighbours(&e, 2023), (None, Some(2024)));
        assert_eq!(neighbours(&e, 1999), (None, None));
    }

    #[test]
    fn only_the_chosen_years_days_appear() {
        let t = model();
        let rows = list_view(&t, 2024, "Day", |_| None);
        assert_eq!(
            rows.iter().map(|r| r.id.clone()).collect::<Vec<_>>(),
            vec![PuzzleId::aoc(2024, 1), PuzzleId::aoc(2024, 2)]
        );
        let texts = draw(&rows, &BTreeMap::new());
        assert!(has(&texts, "Day 1: Historian Hysteria"), "{texts:?}");
        assert!(!has(&texts, "Newer Puzzle"), "{texts:?}");
        // No per-part rows any more.
        assert!(!has(&texts, "Part 1"), "{texts:?}");

        let rows = list_view(&t, 2025, "Day", |_| None);
        assert_eq!(rows.len(), 2);
        assert_eq!((rows[1].stars.as_str(), rows[1].label.as_str(), rows[1].locked), ("🔒", "Day 9", true));
        let texts = draw(&rows, &BTreeMap::new());
        assert!(has(&texts, "Day 1: Newer Puzzle") && has(&texts, "no solution"), "{texts:?}");
        assert!(!has(&texts, "Historian"), "{texts:?}");
    }

    #[test]
    fn row_shows_part_two_after_part_one_and_follows_tab_override() {
        let t = model();
        let rows = list_view(&t, 2024, "Day", |_| None);
        let d1 = &rows[0];
        assert_eq!((d1.stars.as_str(), d1.part, d1.chip.as_str(), d1.part_solved), ("★☆", 2, "part 2", false));
        assert!(matches!(&d1.body, RowBody::Single(s) if s.label == "py-two (python)"));
        let texts = draw(&rows, &BTreeMap::new());
        assert!(has(&texts, "part 2") && has(&texts, "py-two (python)"), "{texts:?}");

        // The open tab went back to part 1: the row follows it.
        let rows = list_view(&t, 2024, "Day", |id| (id.puzzle == 1).then_some(1));
        let d1 = &rows[0];
        assert_eq!((d1.part, d1.chip.as_str(), d1.part_solved), (1, "part 1", true));
        assert!(matches!(&d1.body, RowBody::Single(s) if s.label == "py-check (python)"));
        let texts = draw(&rows, &BTreeMap::new());
        assert!(has(&texts, "part 1") && has(&texts, "py-check (python)"), "{texts:?}");
        assert!(!has(&texts, "py-two"), "{texts:?}");
    }

    #[test]
    fn single_inline_and_multiple_listed() {
        let t = model();
        let rows = list_view(&t, 2024, "Day", |_| None);
        let RowBody::Single(s) = &rows[0].body else { panic!("{:?}", rows[0].body) };
        assert_eq!(s.badge.as_ref().unwrap().text, "PASS");
        let RowBody::Many(many) = &rows[1].body else { panic!("{:?}", rows[1].body) };
        assert_eq!(many.iter().map(|s| s.label.as_str()).collect::<Vec<_>>(), vec!["alpha (python)", "zeta (python)"]);
        let mut selected = BTreeMap::new();
        selected.insert(PuzzleId::aoc(2024, 2), BTreeMap::from([(1, SolutionId("solutions/zeta".into()))]));
        let texts = draw(&rows, &selected);
        for needle in ["py-two (python)", "PASS", "2 solutions", "alpha (python)", "zeta (python)"] {
            assert!(has(&texts, needle), "{needle} missing in {texts:?}");
        }
    }
}
