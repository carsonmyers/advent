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
use adv_app::{Command, ProgressStatus, TreeModel, TreeSolution};
use adv_core::{PuzzleId, SolutionId};
use chrono::{DateTime, Utc};
use egui::RichText;
use std::collections::BTreeMap;

// ------------------------------------------------------------------ year picker

/// One entry of the year picker.
#[derive(Debug, Clone, PartialEq)]
pub struct YearEntry {
    pub set: u32,
    /// `2024 · 11★`, or `2024 · ?★` while the stars are unknown (the combo's closed text).
    pub short: String,
    /// `2024 · 11★ · 5 with solutions`, with ` · …` appended while loading and ` · ⚠` after a
    /// failed fetch (the dropdown entry).
    pub long: String,
    /// The set's progress is being fetched: a spinner replaces the ⟳ button.
    pub loading: bool,
    /// The last fetch failed: ⚠ is shown with this message as its tooltip.
    pub failed: Option<String>,
    /// Tooltip of the ⟳ button: `Check for new challenges and refresh stars for 2024`, then
    /// `updated 3 h ago` or `never updated` on a second line.
    pub refresh_hint: String,
}

/// The picker entries, newest first (the tree's order). `now` is used for the relative
/// "updated … ago" in the refresh tooltip.
pub fn year_entries(tree: &TreeModel, now: DateTime<Utc>) -> Vec<YearEntry> {
    days::sets(tree)
        .iter()
        .map(|e| {
            let fetched_at = tree.sets.iter().find(|s| s.set == e.set).and_then(|s| s.fetched_at);
            year_entry(e, fetched_at, now)
        })
        .collect()
}

/// `11★`, or `?★` when the total is unknown.
pub fn total_stars_text(stars: Option<u32>) -> String {
    match stars {
        Some(n) => format!("{n}★"),
        None => "?★".into(),
    }
}

fn year_entry(e: &SetEntry, fetched_at: Option<DateTime<Utc>>, now: DateTime<Utc>) -> YearEntry {
    let short = format!("{} · {}", e.label, total_stars_text(e.stars));
    let mut long = format!("{short} · {} with solutions", e.with_solutions);
    let loading = e.progress == ProgressStatus::Loading;
    let failed = match &e.progress {
        ProgressStatus::Failed(m) => Some(m.clone()),
        _ => None,
    };
    if loading {
        long.push_str(" · …");
    } else if failed.is_some() {
        long.push_str(" · ⚠");
    }
    let updated = match fetched_at {
        Some(t) => format!("updated {}", relative_time(t, now)),
        None => "never updated".into(),
    };
    let refresh_hint = format!("Check for new challenges and refresh stars for {}\n{updated}", e.label);
    YearEntry { set: e.set, short, long, loading, failed, refresh_hint }
}

/// `just now`, `5 min ago`, `3 h ago`, `2 d ago`. Times in the future count as "just now".
pub fn relative_time(then: DateTime<Utc>, now: DateTime<Utc>) -> String {
    let secs = (now - then).num_seconds();
    match secs {
        ..60 => "just now".into(),
        60..3600 => format!("{} min ago", secs / 60),
        3600..86400 => format!("{} h ago", secs / 3600),
        _ => format!("{} d ago", secs / 86400),
    }
}

/// Size of the small spinners in the list.
const SPINNER: f32 = 12.0;

/// The years before and after `year` for ◀ (older) and ▶ (newer). `entries` are newest first.
pub fn neighbours(entries: &[YearEntry], year: u32) -> (Option<u32>, Option<u32>) {
    let Some(i) = entries.iter().position(|e| e.set == year) else { return (None, None) };
    let older = entries.get(i + 1).map(|e| e.set);
    let newer = i.checked_sub(1).map(|j| entries[j].set);
    (older, newer)
}

/// Draw `◀ [2024 · 11★ ▾] ▶ ⟳`: a spinner replaces ⟳ while the year loads, and ⚠ follows after a
/// failed fetch. Returns [`Action::SelectSet`] when the user changed the year and
/// `Action::Send(Command::RefreshSet(year))` when they clicked ⟳.
pub fn year_picker_ui(ui: &mut egui::Ui, entries: &[YearEntry], year: Option<u32>) -> Vec<Action> {
    let mut out = Vec::new();
    let Some(year) = year else {
        ui.weak("No years yet.");
        return out;
    };
    let (older, newer) = neighbours(entries, year);
    let shown = entries.iter().find(|e| e.set == year);
    ui.horizontal(|ui| {
        let mut chosen = None;
        if ui.add_enabled(older.is_some(), egui::Button::new("◀")).on_hover_text("previous year").clicked() {
            chosen = older;
        }
        let current = shown.map(|e| e.short.clone()).unwrap_or_else(|| year.to_string());
        egui::ComboBox::from_id_salt("adv-year").selected_text(RichText::new(current).strong()).show_ui(ui, |ui| {
            for e in entries {
                let r = ui.selectable_label(e.set == year, &e.long);
                let r = match &e.failed {
                    Some(m) => r.on_hover_text(m),
                    None => r,
                };
                if r.clicked() && e.set != year {
                    chosen = Some(e.set);
                }
            }
        });
        if ui.add_enabled(newer.is_some(), egui::Button::new("▶")).on_hover_text("next year").clicked() {
            chosen = newer;
        }
        if let Some(e) = shown {
            if e.loading {
                ui.add(egui::Spinner::new().size(SPINNER)).on_hover_text(format!("Refreshing {}…", e.set));
                // The spinner repaints itself while visible; this keeps frames coming even if it
                // is clipped, so the list updates as soon as the fetch lands.
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            } else if ui.button("⟳").on_hover_text(&e.refresh_hint).clicked() {
                out.push(Action::Send(Command::RefreshSet(year)));
            }
            if let Some(m) = &e.failed {
                ui.label(RichText::new("⚠").color(tone_color(ui, Tone::Warn))).on_hover_text(m);
            }
        }
        if let Some(y) = chosen {
            out.push(Action::SelectSet(y));
        }
    });
    out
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

/// What a day row shows in its stars column.
#[derive(Debug, Clone, PartialEq)]
pub enum StarsView {
    /// Known stars (`★☆`, `☆☆` for a known zero), possibly cached while a refresh runs; `🔒` when
    /// locked.
    Glyphs(String),
    /// Never fetched: a dim `?`.
    Unknown,
    /// Unknown and being fetched: a small spinner.
    Loading,
}

/// The stars cell of a day. Known stars stay visible while the set refreshes; only unknown stars
/// turn into a spinner.
pub fn stars_view(stars: Option<u8>, parts: u8, locked: bool, status: &ProgressStatus) -> StarsView {
    match stars {
        _ if locked => StarsView::Glyphs(stars_text(0, parts, true)),
        Some(n) => StarsView::Glyphs(stars_text(n, parts, false)),
        None if *status == ProgressStatus::Loading => StarsView::Loading,
        None => StarsView::Unknown,
    }
}

/// One displayed day.
#[derive(Debug, Clone, PartialEq)]
pub struct RowView {
    pub id: PuzzleId,
    pub stars: StarsView,
    /// `Day 1: Title` once downloaded; just `Day 1` while unread.
    pub label: String,
    pub locked: bool,
    /// Unlocked but the description was never downloaded: italic label and a `new` pill.
    pub unread: bool,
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

fn row_view(r: &DayRow, puzzle_label: &str, status: &ProgressStatus) -> RowView {
    let unread = !r.downloaded && !r.locked;
    let mut label = format!("{puzzle_label} {}", r.puzzle.puzzle);
    // An unread puzzle has no known title; ignore any stale one so read and unread rows differ.
    if let Some(t) = r.title.as_deref().filter(|t| !t.is_empty() && r.downloaded) {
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
        stars: stars_view(r.stars, r.parts, r.locked, status),
        label,
        locked: r.locked,
        unread,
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
    let status = tree.sets.iter().find(|s| s.set == year).map(|s| s.progress.clone()).unwrap_or_default();
    days::day_rows(tree, year, part_override).iter().map(|r| row_view(r, puzzle_label, &status)).collect()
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

/// Tooltip of unread rows and their `new` pill.
const UNREAD_HINT: &str = "not read yet: open it to download the description";

/// Stars, the part chip, the clickable title and (unread) the `new` pill.
/// Width of the stars column (fits two star glyphs or the lock).
const STARS_CELL_WIDTH: f32 = 30.0;

fn header_ui(ui: &mut egui::Ui, r: &RowView, cx: &ListCtx<'_>, out: &mut Vec<Action>) {
    let dim = |t: RichText| if r.locked { t.weak() } else { t };
    // Fixed-width stars cell so stars, "?", a spinner and the lock all leave the chips aligned.
    let cell = egui::vec2(STARS_CELL_WIDTH, ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(cell, egui::Layout::left_to_right(egui::Align::Center), |ui| {
        ui.set_min_width(STARS_CELL_WIDTH);
        match &r.stars {
            StarsView::Glyphs(g) => {
                ui.label(dim(RichText::new(g).color(tone_color(ui, Tone::Warn))));
            }
            StarsView::Unknown => {
                ui.label(RichText::new("?").weak()).on_hover_text("stars unknown: progress not fetched yet");
            }
            StarsView::Loading => {
                ui.add(egui::Spinner::new().size(SPINNER)).on_hover_text("fetching stars…");
            }
        }
    });
    // The chip comes before the (variable-width) day label so chips line up in a column.
    if r.locked {
        badge_ui(ui, &Badge { text: "locked".into(), tone: Tone::Neutral, hint: Some("not unlocked yet".into()) });
    } else {
        let tone = if r.part_solved { Tone::Good } else { Tone::Neutral };
        let hint = if r.part_solved { "solved; pick another part in the tab" } else { "the part to solve next" };
        badge_ui(ui, &Badge { text: r.chip.clone(), tone, hint: Some(hint.into()) });
    }
    let text = if r.unread { RichText::new(&r.label).italics().strong() } else { dim(RichText::new(&r.label)) };
    let resp = ui.selectable_label(cx.active == Some(&r.id), text);
    if r.unread {
        badge_ui(ui, &Badge { text: "new".into(), tone: Tone::Busy, hint: Some(UNREAD_HINT.into()) });
    }
    if resp.clicked() && !r.locked {
        out.push(Action::Send(Command::Open(r.id.clone())));
        out.push(Action::Focus(r.id.clone()));
    }
    let resp = if r.locked {
        resp.on_hover_text("locked: not unlocked yet")
    } else if r.unread {
        resp.on_hover_text(UNREAD_HINT)
    } else {
        resp
    };
    resp.context_menu(|ui| {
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

    fn glyphs(s: &str) -> StarsView {
        StarsView::Glyphs(s.into())
    }

    /// A 2022 set with `status`: day 1 unread with unknown stars, day 2 read with a known 0 (and
    /// a title), day 3 read with cached stars, day 4 locked.
    fn status_model(status: ProgressStatus, fetched_at: Option<DateTime<Utc>>) -> TreeModel {
        let mk = |day: u32, stars: Option<u8>, downloaded: bool, locked: bool, title: Option<&str>| {
            let id = PuzzleId::aoc(2022, day);
            TreePuzzle {
                id: id.clone(),
                title: title.map(Into::into),
                locked,
                stars,
                downloaded,
                parts: (1..=2).map(|p| TreePart { part: id.part(p), solved: false, solutions: vec![] }).collect(),
            }
        };
        TreeModel {
            sets: vec![TreeSet {
                set: 2022,
                label: "2022".into(),
                puzzles: vec![
                    mk(1, None, false, false, Some("Stale Title")),
                    mk(2, Some(0), true, false, Some("Known Zero")),
                    mk(3, Some(1), true, false, Some("Cached One")),
                    mk(4, None, false, true, None),
                ],
                progress: status,
                fetched_at,
            }],
        }
    }

    #[test]
    fn unknown_stars_differ_from_zero() {
        let k = ProgressStatus::Known;
        assert_eq!(stars_view(None, 2, false, &k), StarsView::Unknown);
        assert_eq!(stars_view(Some(0), 2, false, &k), glyphs("☆☆"));
        assert_eq!(stars_view(None, 2, false, &ProgressStatus::Unknown), StarsView::Unknown);
        assert_eq!(stars_view(None, 2, false, &ProgressStatus::Failed("x".into())), StarsView::Unknown);
        // Loading: only unknown stars become a spinner; cached stars stay.
        assert_eq!(stars_view(None, 2, false, &ProgressStatus::Loading), StarsView::Loading);
        assert_eq!(stars_view(Some(1), 2, false, &ProgressStatus::Loading), glyphs("★☆"));
        assert_eq!(stars_view(None, 2, true, &ProgressStatus::Loading), glyphs("🔒"));

        assert_eq!(total_stars_text(None), "?★");
        assert_eq!(total_stars_text(Some(0)), "0★");

        let rows = list_view(&status_model(ProgressStatus::Unknown, None), 2022, "Day", |_| None);
        assert_eq!(rows[0].stars, StarsView::Unknown);
        assert_eq!(rows[1].stars, glyphs("☆☆"));
        let texts = draw(&rows, &BTreeMap::new());
        assert!(texts.iter().any(|t| t == "?") && has(&texts, "☆☆"), "{texts:?}");

        let rows = list_view(&status_model(ProgressStatus::Loading, None), 2022, "Day", |_| None);
        assert_eq!(
            rows.iter().map(|r| r.stars.clone()).collect::<Vec<_>>(),
            vec![StarsView::Loading, glyphs("☆☆"), glyphs("★☆"), glyphs("🔒")]
        );
        let texts = draw(&rows, &BTreeMap::new());
        assert!(!texts.iter().any(|t| t == "?"), "a spinner replaces the ?: {texts:?}");
        assert!(has(&texts, "★☆") && has(&texts, "☆☆"), "cached stars stay visible: {texts:?}");
    }

    #[test]
    fn unread_rows_are_marked() {
        let rows = list_view(&status_model(ProgressStatus::Known, None), 2022, "Day", |_| None);
        let summary: Vec<_> = rows.iter().map(|r| (r.label.as_str(), r.unread)).collect();
        assert_eq!(
            summary,
            vec![("Day 1", true), ("Day 2: Known Zero", false), ("Day 3: Cached One", false), ("Day 4", false)]
        );
        let texts = draw(&rows, &BTreeMap::new());
        assert_eq!(texts.iter().filter(|t| *t == "new").count(), 1, "{texts:?}");
        assert!(!has(&texts, "Stale Title") && has(&texts, "Day 2: Known Zero"), "{texts:?}");
    }

    #[test]
    fn year_entries_follow_status() {
        let now = Utc::now();
        let e = &year_entries(&status_model(ProgressStatus::Known, Some(now - chrono::Duration::hours(3))), now)[0];
        assert_eq!((e.short.as_str(), e.loading, e.failed.as_deref()), ("2022 · 1★", false, None));
        assert_eq!(e.refresh_hint, "Check for new challenges and refresh stars for 2022\nupdated 3 h ago");

        // Unknown set: no star known at all → ?★.
        let mut t = status_model(ProgressStatus::Unknown, None);
        t.sets[0].puzzles.iter_mut().for_each(|p| p.stars = None);
        let e = &year_entries(&t, now)[0];
        assert_eq!((e.short.as_str(), e.long.as_str()), ("2022 · ?★", "2022 · ?★ · 0 with solutions"));
        assert!(e.refresh_hint.ends_with("never updated"));

        t.sets[0].progress = ProgressStatus::Loading;
        let e = &year_entries(&t, now)[0];
        assert!(e.loading && e.long.ends_with(" · …"), "{e:?}");

        t.sets[0].progress = ProgressStatus::Failed("HTTP 500".into());
        let e = &year_entries(&t, now)[0];
        assert_eq!((e.failed.as_deref(), e.loading), (Some("HTTP 500"), false));
        assert!(e.long.ends_with(" · ⚠"));
    }

    #[test]
    fn relative_times() {
        let now = Utc::now();
        let ago = |s: i64| relative_time(now - chrono::Duration::seconds(s), now);
        assert_eq!(ago(-5), "just now");
        assert_eq!(ago(59), "just now");
        assert_eq!(ago(5 * 60), "5 min ago");
        assert_eq!(ago(3 * 3600 + 10), "3 h ago");
        assert_eq!(ago(2 * 86400), "2 d ago");
    }

    /// Run frames of the year picker with `events` per frame; returns (texts of the last frame,
    /// the actions of all frames, where the `⟳` glyph was painted in the first frame).
    fn picker_frames(
        entries: &[YearEntry],
        year: u32,
        frames: &[Vec<egui::Event>],
    ) -> (Vec<String>, Vec<Action>, Option<egui::Rect>) {
        let ctx = egui::Context::default();
        let mut actions = Vec::new();
        let mut texts = Vec::new();
        let mut refresh_rect = None;
        for (i, events) in frames.iter().enumerate() {
            let input = egui::RawInput { events: events.clone(), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| actions.extend(year_picker_ui(ui, entries, Some(year))));
            out.textures_delta.clear();
            texts = crate::shape_texts(&out.shapes);
            if i == 0 {
                refresh_rect = out.shapes.iter().find_map(|c| match &c.shape {
                    egui::Shape::Text(t) if t.galley.text() == "⟳" => Some(t.visual_bounding_rect()),
                    _ => None,
                });
            }
        }
        (texts, actions, refresh_rect)
    }

    #[test]
    fn picker_shows_refresh_spinner_and_warning() {
        let now = Utc::now();
        let e = year_entries(&status_model(ProgressStatus::Known, None), now);
        let (texts, _, rect) = picker_frames(&e, 2022, &[vec![]]);
        assert!(has(&texts, "2022 · 1★") && has(&texts, "⟳") && rect.is_some(), "{texts:?}");
        assert!(!has(&texts, "⚠"));

        let e = year_entries(&status_model(ProgressStatus::Loading, None), now);
        let (texts, _, _) = picker_frames(&e, 2022, &[vec![]]);
        assert!(!has(&texts, "⟳"), "a spinner replaces ⟳ while loading: {texts:?}");

        let e = year_entries(&status_model(ProgressStatus::Failed("boom".into()), None), now);
        let (texts, _, _) = picker_frames(&e, 2022, &[vec![]]);
        assert!(has(&texts, "⚠") && has(&texts, "⟳"), "{texts:?}");
    }

    #[test]
    fn refresh_button_sends_refresh_set_for_the_shown_year() {
        let mut t = model();
        t.sets.push(status_model(ProgressStatus::Known, None).sets.remove(0));
        let e = year_entries(&t, Utc::now());
        let (_, _, rect) = picker_frames(&e, 2024, &[vec![]]);
        let pos = rect.expect("⟳ painted").center();
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let (_, actions, _) = picker_frames(
            &e,
            2024,
            &[vec![], vec![egui::Event::PointerMoved(pos)], vec![button(true)], vec![button(false)]],
        );
        assert!(matches!(actions.as_slice(), [Action::Send(Command::RefreshSet(2024))]), "{actions:?}");
    }

    #[test]
    fn year_picker_entries_and_neighbours() {
        let e = year_entries(&model(), Utc::now());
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
        assert_eq!((&rows[1].stars, rows[1].label.as_str(), rows[1].locked), (&glyphs("🔒"), "Day 9", true));
        let texts = draw(&rows, &BTreeMap::new());
        assert!(has(&texts, "Day 1: Newer Puzzle") && has(&texts, "no solution"), "{texts:?}");
        assert!(!has(&texts, "Historian"), "{texts:?}");
    }

    #[test]
    fn row_shows_part_two_after_part_one_and_follows_tab_override() {
        let t = model();
        let rows = list_view(&t, 2024, "Day", |_| None);
        let d1 = &rows[0];
        assert_eq!((&d1.stars, d1.part, d1.chip.as_str(), d1.part_solved), (&glyphs("★☆"), 2, "part 2", false));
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
