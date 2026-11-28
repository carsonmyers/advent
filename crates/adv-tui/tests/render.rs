//! Render tests with ratatui's `TestBackend`: main layout, a tab with a scene + timeline bar,
//! the help overlay, the description and runs views. No engine: scenes and logs come from an
//! in-memory `PuzzleSession` through a fake `CoreView`.

use adv_app::*;
use adv_core::doc::{Block, Doc, Inline};
use adv_core::provider::{PartDescription, PuzzleDescription};
use adv_core::run::{RunOutcome, RunStatus};
use adv_core::samples::{Sample, SampleSet, SampleSource};
use adv_core::verdict::Verdict;
use adv_core::{PartRef, PuzzleId, SolutionId};
use adv_tui::app::TabSnapshot;
use adv_tui::*;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use std::collections::BTreeMap;
use std::time::Duration;

struct FakeCore {
    session: PuzzleSession,
}

impl CoreView for FakeCore {
    fn scene(&self, part: &PartRef, key: &RunKey, frame: Option<usize>, f: &mut dyn FnMut(&Scene)) -> bool {
        let Some(r) = self.session.run(part.part, key) else { return false };
        match frame {
            None => f(r.timeline.live()),
            Some(i) => match r.timeline.scene_at(i) {
                Some(s) => f(&s),
                None => return false,
            },
        }
        true
    }
    fn record(&self, part: &PartRef, key: &RunKey, f: &mut dyn FnMut(&RunRecord)) -> bool {
        self.session.run(part.part, key).map(f).is_some()
    }
}

fn day1() -> PuzzleId {
    PuzzleId::aoc(2025, 1)
}

fn sol() -> SolutionId {
    SolutionId("solutions/2025/01/fast".into())
}

fn key() -> RunKey {
    RunKey { solution: sol(), input: InputKindKey::Sample(0) }
}

fn tree() -> TreeModel {
    let parts = |verdict: Option<Verdict>| {
        (1..=2)
            .map(|p| TreePart {
                part: day1().part(p),
                solved: p == 1,
                solutions: vec![TreeSolution {
                    id: sol(),
                    name: "fast".into(),
                    language: Some("rust".into()),
                    sample_verdict: verdict.clone(),
                }],
            })
            .collect()
    };
    TreeModel {
        sets: vec![TreeSet {
            set: 2025,
            label: "2025".into(),
            progress: adv_app::ProgressStatus::Known,
            fetched_at: None,
            puzzles: vec![
                TreePuzzle {
                    id: day1(),
                    title: Some("Secret Entrance".into()),
                    locked: false,
                    stars: Some(1),
                    downloaded: true,
                    parts: parts(Some(Verdict::Pass)),
                },
                TreePuzzle {
                    id: PuzzleId::aoc(2025, 2),
                    title: None,
                    locked: true,
                    stars: Some(0),
                    downloaded: false,
                    parts: vec![],
                },
            ],
        }],
    }
}

fn msg(json: &str) -> adv_protocol::Message {
    serde_json::from_str(json).unwrap()
}

fn session() -> PuzzleSession {
    let mut rec = RunRecord::new(key(), adv_viz::KindRegistry::builtin());
    rec.timeline.push(&msg(r#"{"$adv":"view","id":"acc","kind":"text","title":"Accumulator"}"#));
    for (i, v) in [1, 3, 6].iter().enumerate() {
        rec.timeline.push(&msg(&format!(r#"{{"$adv":"snapshot","id":"acc","data":{{"text":"total={v}"}}}}"#)));
        rec.timeline.push(&msg(&format!(r#"{{"$adv":"frame","label":"step {i}"}}"#)));
    }
    rec.running = false;
    rec.verdict = Some(Verdict::Pass);
    rec.outcome = Some(RunOutcome {
        status: RunStatus::Exited { code: Some(0) },
        answer: Some("6".into()),
        duration: Duration::from_millis(12),
    });
    rec.build_log.push("Compiling fast".into());
    rec.log.push(LogLine::Stdout("plain output line".into()));
    rec.log.push(LogLine::Stderr("fake stderr line".into()));
    let doc = Doc {
        blocks: vec![
            Block::Heading { level: 2, inlines: vec![Inline::Text { text: "--- Day 1: Secret Entrance ---".into() }] },
            Block::Para {
                inlines: vec![
                    Inline::Text { text: "Sum the numbers; the example gives ".into() },
                    Inline::CodeEm { text: "6".into() },
                    Inline::Text { text: ".".into() },
                ],
            },
        ],
    };
    PuzzleSession {
        id: day1(),
        description: Some(PuzzleDescription {
            id: day1(),
            title: "Secret Entrance".into(),
            parts: vec![PartDescription { part: 1, doc, answer: None }],
            samples: SampleSet::default(),
            fetched_at: chrono::Utc::now(),
        }),
        samples: SampleSet {
            samples: vec![Sample::new("1\n2\n3\n", SampleSource::Extracted).with(1, "6")],
            hidden: vec![],
        },
        input_shape: None,
        has_real_input: false,
        selected: BTreeMap::from([(1, sol())]),
        runs: BTreeMap::from([((1, key()), rec)]),
        last_error: None,
    }
}

/// An app with the fake tree and day 1 open (snapshot from `session()`).
fn setup() -> (App, FakeCore) {
    let core = FakeCore { session: session() };
    let mut app = App::new(adv_viz_tui::TuiRegistry::builtin(), 2);
    app.set_tree(tree());
    app.open_puzzle(day1());
    app.take_effects();
    let tab = app.tab_mut().unwrap();
    tab.snap = TabSnapshot::from_session(&core.session);
    tab.sync_shown();
    // `App::sync` does this after a session refresh: the tab's part is the row's override.
    app.rebuild_list();
    (app, core)
}

fn render(app: &mut App, core: &FakeCore, w: u16, h: u16) -> String {
    let mut term = Terminal::new(TestBackend::new(w, h)).unwrap();
    term.draw(|f| draw(f, app, core)).unwrap();
    let buf = term.backend().buffer().clone();
    let mut out = String::new();
    for y in 0..buf.area.height {
        for x in 0..buf.area.width {
            out.push_str(buf[(x, y)].symbol());
        }
        out.push('\n');
    }
    out
}

#[test]
fn main_layout_tree_tabs_and_status() {
    let (mut app, core) = setup();
    let screen = render(&mut app, &core, 120, 30);
    assert!(screen.contains("Advent of Code"), "{screen}");
    assert!(screen.contains("◂ 2025 ▸  1★"), "the year in the list title: {screen}");
    // Day 1 is open on part 1 (its tab's part overrides the row's default part 2).
    assert!(screen.contains("01 ★☆ Secret Entrance ● · p1 · fast ✓"), "{screen}");
    assert!(screen.contains("02 locked"), "{screen}");
    assert!(!screen.contains("part 1 ★"), "no part rows: {screen}");
    // Tab bar + view bar.
    assert!(screen.contains("2025 01 Secret Entrance"), "{screen}");
    assert!(screen.contains("1 Description"), "{screen}");
    assert!(screen.contains("4 Runs"), "{screen}");
    // Status line hints.
    assert!(screen.lines().last().unwrap().contains("? help"), "{screen}");
    // Hits were recorded for mouse handling.
    assert_eq!(app.hits.tabs.len(), 1);
    assert_eq!(app.hits.views.len(), 4);
}

#[test]
fn output_tab_shows_scene_status_and_timeline() {
    let (mut app, core) = setup();
    let screen = render(&mut app, &core, 120, 30);
    assert!(screen.contains("part 1/1"), "{screen}");
    assert!(screen.contains("fast (rust)"), "{screen}");
    assert!(screen.contains("sample 1"), "{screen}");
    assert!(screen.contains("✓ PASS"), "{screen}");
    assert!(screen.contains("answer 6"), "{screen}");
    assert!(screen.contains("12ms"), "{screen}");
    assert!(screen.contains("Accumulator · text"), "{screen}");
    assert!(screen.contains("total=6"), "following: the live (final) scene: {screen}");
    assert!(screen.contains("3/3"), "timeline counter: {screen}");
    assert!(screen.contains("step 2"), "frame label: {screen}");
    assert_eq!(app.tab().unwrap().view_ids, vec!["acc".to_string()]);
    // Scrub back two frames: the scene and the counter follow.
    app.focus = Focus::Pane;
    update(&mut app, Action::Scrub(-2));
    let screen = render(&mut app, &core, 120, 30);
    assert!(screen.contains("total=1"), "{screen}");
    assert!(screen.contains("1/3"), "{screen}");
    assert!(screen.contains("step 0"), "{screen}");
}

#[test]
fn help_overlay() {
    let (mut app, core) = setup();
    update(&mut app, Action::Help);
    let screen = render(&mut app, &core, 120, 40);
    assert!(screen.contains(" Keys "), "{screen}");
    assert!(screen.contains("submit the latest real answer"), "{screen}");
    assert!(screen.contains("Ctrl-← / Ctrl-→"), "{screen}");
}

#[test]
fn description_log_and_runs_views() {
    let (mut app, core) = setup();
    update(&mut app, Action::SetView(View::Description));
    let screen = render(&mut app, &core, 120, 30);
    assert!(screen.contains("--- Day 1: Secret Entrance ---"), "{screen}");
    assert!(screen.contains("the example gives 6."), "{screen}");
    assert!(screen.contains("Part 2 is locked"), "{screen}");

    update(&mut app, Action::SetView(View::Log));
    let screen = render(&mut app, &core, 120, 30);
    assert!(screen.contains("build │ Compiling fast"), "{screen}");
    assert!(screen.contains("plain output line"), "{screen}");
    assert!(screen.contains("fake stderr line"), "{screen}");

    update(&mut app, Action::SetView(View::Runs));
    let screen = render(&mut app, &core, 120, 30);
    assert!(screen.contains("extracted"), "{screen}");
    assert!(screen.contains("✓ PASS"), "{screen}");
    assert!(screen.contains("not fetched"), "{screen}");
    assert!(screen.contains("nothing submitted yet"), "{screen}");
    assert!(screen.contains("12ms"), "{screen}");
}

#[test]
fn stale_runs_and_the_sample_form() {
    let (mut app, mut core) = setup();
    core.session.runs.get_mut(&(1, key())).unwrap().stale = true;
    app.tab_mut().unwrap().snap = TabSnapshot::from_session(&core.session);
    app.focus = Focus::Pane;
    update(&mut app, Action::SetView(View::Runs));
    let screen = render(&mut app, &core, 120, 30);
    assert!(screen.contains("~6"), "stale answer: {screen}");
    assert!(screen.contains("~ ✓ PASS"), "stale verdict: {screen}");
    assert!(screen.contains("X reset"), "key hint: {screen}");
    // `e` opens the form: one checkbox + answer per part (at least two).
    update(&mut app, Action::EditSample);
    let screen = render(&mut app, &core, 120, 30);
    assert!(screen.contains("Edit sample for aoc/2025/01"), "{screen}");
    assert!(screen.contains("[x] part 1   expected: 6"), "{screen}");
    assert!(screen.contains("[ ] part 2   expected:"), "{screen}");
    assert!(screen.contains("Space toggle part"), "{screen}");
    // Unchecking the only part and saving shows an error instead.
    let k = |c| Action::Key(crossterm::event::KeyEvent::from(c));
    update(&mut app, k(crossterm::event::KeyCode::Tab));
    update(&mut app, k(crossterm::event::KeyCode::Char(' ')));
    update(&mut app, k(crossterm::event::KeyCode::Enter));
    let screen = render(&mut app, &core, 120, 30);
    assert!(screen.contains("[ ] part 1"), "{screen}");
    assert!(screen.contains("check at least one part"), "{screen}");
}

#[test]
fn modals_render() {
    let (mut app, core) = setup();
    let mut real =
        RunRecord::new(RunKey { solution: sol(), input: InputKindKey::Real }, adv_viz::KindRegistry::builtin());
    real.running = false;
    real.verdict = Some(Verdict::Unknown);
    real.outcome = Some(RunOutcome {
        status: RunStatus::Exited { code: Some(0) },
        answer: Some("1234".into()),
        duration: Duration::from_millis(3),
    });
    let mut s = session();
    s.runs.insert((1, real.key.clone()), real);
    app.tab_mut().unwrap().snap = TabSnapshot::from_session(&s);
    update(&mut app, Action::Submit);
    let screen = render(&mut app, &core, 100, 30);
    assert!(screen.contains("Submit answer"), "{screen}");
    assert!(screen.contains("Answer: 1234"), "{screen}");
    assert!(screen.contains("aoc/2025/01 part 1"), "{screen}");
    // Login modal masks the token.
    update(&mut app, Action::ModalKey(crossterm::event::KeyEvent::from(crossterm::event::KeyCode::Esc)));
    update(&mut app, Action::Core(Event::AuthRequired));
    for c in "secret".chars() {
        update(&mut app, Action::Key(crossterm::event::KeyEvent::from(crossterm::event::KeyCode::Char(c))));
    }
    let screen = render(&mut app, &core, 100, 40);
    assert!(screen.contains("••••••"), "{screen}");
    assert!(!screen.contains("secret"), "{screen}");
}

#[test]
fn tiny_terminal_does_not_panic() {
    let (mut app, core) = setup();
    for (w, h) in [(1, 1), (10, 3), (30, 5), (200, 2)] {
        render(&mut app, &core, w, h);
        update(&mut app, Action::Help);
        render(&mut app, &core, w, h);
        app.modal = None;
    }
}

/// A tree for the list tests: 2025 with a multi-solution day, a day without solutions and a
/// locked day; 2024 with one day.
fn list_tree() -> TreeModel {
    let sol = |n: &str| TreeSolution {
        id: SolutionId(format!("solutions/{n}")),
        name: n.into(),
        language: Some("rust".into()),
        sample_verdict: Some(Verdict::Pass),
    };
    let puzzle = |set: u32, day: u32, title: Option<&str>, solved: bool, sols: &[&str]| {
        let id = PuzzleId::aoc(set, day);
        TreePuzzle {
            id: id.clone(),
            title: title.map(String::from),
            locked: false,
            stars: Some(solved as u8),
            downloaded: title.is_some(),
            parts: (1..=2)
                .map(|p| TreePart {
                    part: id.part(p),
                    solved: solved && p == 1,
                    solutions: sols.iter().map(|n| sol(n)).collect(),
                })
                .collect(),
        }
    };
    TreeModel {
        sets: vec![
            TreeSet {
                set: 2025,
                label: "2025".into(),
                progress: adv_app::ProgressStatus::Known,
                fetched_at: None,
                puzzles: vec![
                    puzzle(2025, 1, Some("Secret Entrance"), true, &["alpha", "beta"]),
                    puzzle(2025, 2, None, false, &[]),
                    TreePuzzle {
                        id: PuzzleId::aoc(2025, 3),
                        title: None,
                        locked: true,
                        stars: Some(0),
                        downloaded: false,
                        parts: vec![],
                    },
                ],
            },
            TreeSet {
                set: 2024,
                label: "2024".into(),
                progress: adv_app::ProgressStatus::Known,
                fetched_at: None,
                puzzles: vec![puzzle(2024, 6, Some("Guard Gallivant"), false, &["py-check"])],
            },
        ],
    }
}

#[test]
fn list_shows_one_year_with_day_rows() {
    let core = FakeCore { session: session() };
    let mut app = App::new(adv_viz_tui::TuiRegistry::builtin(), 2);
    app.set_tree(list_tree());
    let screen = render(&mut app, &core, 120, 30);
    assert!(screen.contains("◂ 2025 ▸  1★"), "{screen}");
    // The title is truncated so the part and the solutions stay visible.
    assert!(screen.contains("01 ★☆ Secret En… · p2 · 2 solutions ▸"), "part 2 after part 1 is solved: {screen}");
    assert!(screen.contains("02 ☆☆ • new · p1 · (no solution)"), "unread: {screen}");
    assert!(screen.contains("03 locked"), "{screen}");
    assert!(!screen.contains("Guard Gallivant"), "only one year: {screen}");
    // Expand the multi-solution day: indented solution rows.
    update(&mut app, Action::TreeExpand);
    let screen = render(&mut app, &core, 120, 30);
    assert!(screen.contains("2 solutions ▾"), "{screen}");
    assert!(screen.contains("      alpha · rust ✓"), "{screen}");
    assert!(screen.contains("      beta · rust ✓"), "{screen}");
    // Older year: a single-solution day shows its solution inline.
    update(&mut app, Action::YearStep(-1));
    let screen = render(&mut app, &core, 140, 30);
    assert!(screen.contains("◂ 2024 ▸"), "{screen}");
    assert!(screen.contains("06 ☆☆ Guard Gallivant · p1 · py-check ✓"), "{screen}");
    assert!(!screen.contains("Secret Entrance"), "{screen}");
    assert!(app.hits.year_prev.is_some() && app.hits.year_next.is_some());
    // The year picker.
    update(&mut app, Action::YearPicker);
    let screen = render(&mut app, &core, 120, 30);
    assert!(screen.contains(" Year "), "{screen}");
    assert!(screen.contains("1 day with solutions"), "{screen}");
    assert!(screen.contains("▶ 2024     0★"), "the shown year is selected: {screen}");
}

#[test]
fn long_titles_are_truncated_to_keep_the_solution_visible() {
    let core = FakeCore { session: session() };
    let mut app = App::new(adv_viz_tui::TuiRegistry::builtin(), 2);
    let mut tree = list_tree();
    tree.sets[1].puzzles[0].title = Some("A Very Long Puzzle Title That Does Not Fit".into());
    app.set_tree(tree);
    app.set_year(2024);
    let screen = render(&mut app, &core, 120, 20);
    assert!(screen.contains("06 ☆☆ A Very Long"), "{screen}");
    assert!(screen.contains("… · p1 · py-check ✓"), "{screen}");
}

/// Regression (seen in Windows Terminal): the tree cursor used a dark RGB background that was
/// indistinguishable from the terminal's own background. It must be reverse video when focused.
#[test]
fn tree_cursor_is_reverse_video() {
    let (mut app, core) = setup();
    let mut term = Terminal::new(TestBackend::new(120, 30)).unwrap();
    term.draw(|f| draw(f, &mut app, &core)).unwrap();
    let buf = term.backend().buffer().clone();
    let tree_w = app.hits.tree.right();
    let reversed: String = (0..buf.area.height)
        .flat_map(|y| (0..tree_w).map(move |x| (x, y)))
        .filter(|&p| buf[p].modifier.contains(ratatui::style::Modifier::REVERSED))
        .map(|p| buf[p].symbol().to_string())
        .collect();
    // The whole row (label included), not just its indent, must be highlighted.
    assert!(reversed.chars().filter(|c| c.is_alphanumeric()).count() >= 2, "a highlighted tree row: {reversed:?}");
    // ...plus a colour-independent marker (NO_COLOR terminals drop most attributes).
    assert!(reversed.contains('›'), "cursor marker: {reversed:?}");
}

fn press(c: crossterm::event::KeyCode) -> Action {
    Action::Key(crossterm::event::KeyEvent::from(c))
}

/// The list over `list_tree()` with 2025's progress status and its first two days' stars set.
fn list_with(status: ProgressStatus, stars: [Option<u8>; 2]) -> App {
    let mut tree = list_tree();
    tree.sets[0].progress = status;
    tree.sets[0].puzzles[0].stars = stars[0];
    tree.sets[0].puzzles[1].stars = stars[1];
    // Nothing known: the locked day has no stars either (`days::sets` treats any `Some` as known).
    if stars == [None, None] {
        tree.sets[0].puzzles[2].stars = None;
    }
    let mut app = App::new(adv_viz_tui::TuiRegistry::builtin(), 2);
    app.set_tree(tree);
    app
}

#[test]
fn unknown_stars_differ_from_zero() {
    let core = FakeCore { session: session() };
    let mut app = list_with(ProgressStatus::Unknown, [None, None]);
    let screen = render(&mut app, &core, 120, 20);
    assert!(screen.contains("◂ 2025 ▸  ?★ ⟳"), "unknown total: {screen}");
    assert!(screen.contains("01 ?? Secret"), "unknown day: {screen}");
    assert!(screen.contains("02 ?? • new"), "{screen}");
    // Known zero stays ☆☆ and the total is 0★.
    let mut app = list_with(ProgressStatus::Known, [Some(0), Some(0)]);
    let screen = render(&mut app, &core, 120, 20);
    assert!(screen.contains("◂ 2025 ▸  0★ ⟳"), "{screen}");
    assert!(screen.contains("01 ☆☆ Secret"), "{screen}");
    assert!(!screen.contains("??"), "{screen}");
    assert!(app.hits.year_refresh.is_some());
}

#[test]
fn loading_shows_a_spinner_that_advances_on_tick() {
    let core = FakeCore { session: session() };
    // Day 1 has cached stars, day 2 has none.
    let mut app = list_with(ProgressStatus::Loading, [Some(1), None]);
    let screen = render(&mut app, &core, 120, 20);
    assert!(screen.contains("◂ 2025 ▸  1★ ⠋"), "spinner instead of the refresh button: {screen}");
    assert!(!screen.contains('⟳'), "{screen}");
    assert!(app.hits.year_refresh.is_none());
    assert!(screen.contains("01 ★☆ Secret"), "cached stars still shown: {screen}");
    assert!(screen.contains("02 ⠋  • new"), "spinner for unknown stars: {screen}");
    let t0 = std::time::Instant::now();
    update(&mut app, Action::Tick(t0));
    update(&mut app, Action::Tick(t0 + Duration::from_millis(100)));
    let screen = render(&mut app, &core, 120, 20);
    assert!(screen.contains("◂ 2025 ▸  1★ ⠙") && screen.contains("02 ⠙ "), "next frame: {screen}");
    update(&mut app, Action::Tick(t0 + Duration::from_millis(200)));
    let screen = render(&mut app, &core, 120, 20);
    assert!(screen.contains("02 ⠹ "), "{screen}");
}

#[test]
fn failed_fetch_marker_and_status_message() {
    let core = FakeCore { session: session() };
    let mut app = list_with(ProgressStatus::Failed("network down".into()), [Some(1), None]);
    let screen = render(&mut app, &core, 120, 20);
    assert!(screen.contains("◂ 2025 ▸  1★ ! ⟳"), "{screen}");
    let status = screen.lines().last().unwrap();
    assert!(status.contains("! 2025: network down"), "{status}");
    assert!(screen.contains("02 ?? "), "unknown stays ??: {screen}");
    // Only while the list is focused.
    app.focus = Focus::Pane;
    let screen = render(&mut app, &core, 120, 20);
    assert!(!screen.lines().last().unwrap().contains("network down"), "{screen}");
}

#[test]
fn unread_puzzles_are_marked() {
    let core = FakeCore { session: session() };
    let mut tree = list_tree();
    // A title known from elsewhere but the description not downloaded: marker + title.
    tree.sets[0].puzzles[0].downloaded = false;
    let mut app = App::new(adv_viz_tui::TuiRegistry::builtin(), 2);
    app.set_tree(tree);
    let screen = render(&mut app, &core, 120, 20);
    assert!(screen.contains("01 ★☆ • Secret"), "{screen}");
    assert!(screen.contains("02 ☆☆ • new"), "{screen}");
    assert!(screen.contains("03 locked"), "{screen}");
    assert!(!screen.contains("03 locked •"), "locked days are not unread: {screen}");
    // Read puzzles have no marker.
    let mut app = App::new(adv_viz_tui::TuiRegistry::builtin(), 2);
    app.set_tree(list_tree());
    let screen = render(&mut app, &core, 120, 20);
    assert!(screen.contains("01 ★☆ Secret"), "{screen}");
}

/// 300 sets labelled 2026 down to 1727 (other sources may have many sets). 2025 is loading,
/// 2024 is unknown.
fn many_sets() -> TreeModel {
    let template = list_tree().sets[1].clone();
    TreeModel {
        sets: (0..300u32)
            .map(|i| {
                let mut s = template.clone();
                s.set = 2026 - i;
                s.label = s.set.to_string();
                s.progress = if i == 1 { ProgressStatus::Loading } else { ProgressStatus::Known };
                if i == 2 {
                    s.progress = ProgressStatus::Unknown;
                    s.puzzles[0].stars = None;
                }
                s
            })
            .collect(),
    }
}

fn picker_app() -> (App, FakeCore) {
    let core = FakeCore { session: session() };
    let mut app = App::new(adv_viz_tui::TuiRegistry::builtin(), 2);
    app.set_tree(many_sets());
    app.set_year(2026);
    update(&mut app, Action::YearPicker);
    (app, core)
}

#[test]
fn year_picker_scrolls_in_a_small_terminal() {
    use crossterm::event::KeyCode;
    let (mut app, core) = picker_app();
    let screen = render(&mut app, &core, 40, 12);
    assert!(screen.contains(" Year "), "{screen}");
    assert!(screen.contains("1–8 of 300"), "scroll indicator: {screen}");
    assert!(screen.contains("▶ 2026"), "{screen}");
    assert!(screen.contains("2025 ⠋"), "loading set shows the spinner: {screen}");
    assert!(screen.contains("2024     ?★"), "unknown set: {screen}");
    assert!(screen.contains("1 day with"), "days with solutions: {screen}");
    assert!(!screen.contains("2018"), "only what fits: {screen}");
    // PgDn moves a page (the rows that were shown); the cursor stays visible.
    update(&mut app, press(KeyCode::PageDown));
    let screen = render(&mut app, &core, 40, 12);
    assert!(screen.contains("▶ 2018"), "{screen}");
    assert!(screen.contains("2–9 of 300"), "{screen}");
    update(&mut app, press(KeyCode::End));
    let screen = render(&mut app, &core, 40, 12);
    assert!(screen.contains("▶ 1727") && screen.contains("293–300 of 300"), "{screen}");
    // Down past the end stays on the last row.
    update(&mut app, press(KeyCode::Down));
    let screen = render(&mut app, &core, 40, 12);
    assert!(screen.contains("▶ 1727"), "{screen}");
    // Up scrolls only once the cursor passes the top row.
    for _ in 0..8 {
        update(&mut app, press(KeyCode::Up));
    }
    let screen = render(&mut app, &core, 40, 12);
    assert!(screen.contains("▶ 1735") && screen.contains("292–299 of 300"), "{screen}");
    // Filtering narrows the list.
    for c in "19".chars() {
        update(&mut app, press(KeyCode::Char(c)));
    }
    let screen = render(&mut app, &core, 40, 12);
    assert!(screen.contains("filter: 19"), "{screen}");
    assert!(screen.contains("1–8 of 102"), "2019, 1900–1999, 1819: {screen}");
    assert!(screen.contains("▶ 2019"), "{screen}");
    for c in "zz".chars() {
        update(&mut app, press(KeyCode::Char(c)));
    }
    let screen = render(&mut app, &core, 40, 12);
    assert!(screen.contains("no match"), "{screen}");
}

#[test]
fn year_picker_renders_in_tiny_terminals() {
    use crossterm::event::KeyCode;
    let (mut app, core) = picker_app();
    for (w, h) in [(40, 12), (20, 6), (12, 4), (5, 3), (1, 1), (200, 3)] {
        render(&mut app, &core, w, h);
        update(&mut app, press(KeyCode::End));
        let screen = render(&mut app, &core, w, h);
        if (w, h) == (20, 6) {
            assert!(screen.contains("▶ 1727"), "the cursor stays visible: {screen}");
        }
        update(&mut app, press(KeyCode::Home));
    }
}

fn lb_view(members: usize) -> LeaderboardsView {
    use adv_core::leaderboard::{BoardRef, Leaderboard, Member};
    let member = |i: usize| Member {
        id: i.to_string(),
        name: Some(format!("member{i}")),
        local_score: (1000 - i * 10) as u64,
        stars: 20,
        last_star: None,
        days: BTreeMap::new(),
    };
    let data =
        Leaderboard { id: "1".into(), set: 2025, owner_id: "1".into(), members: (0..members).map(member).collect() };
    let at = chrono::Utc::now() - chrono::Duration::minutes(3);
    LeaderboardsView {
        set: 2025,
        status: ProgressStatus::Known,
        listed: true,
        me: Some("30".into()),
        user: None,
        boards: vec![
            BoardView {
                board: BoardRef { id: "1".into(), name: "Flock of Coders".into() },
                data: Some(data),
                fetched_at: Some(at),
                error: None,
            },
            BoardView {
                board: BoardRef { id: "2".into(), name: "Barn".into() },
                data: None,
                fetched_at: None,
                error: Some("leaderboard 2: not a member".into()),
            },
        ],
        listed_at: Some(at),
        joining: false,
    }
}

#[test]
fn leaderboard_overlay_shows_position_and_follows_you() {
    use crossterm::event::KeyCode;
    let (mut app, core) = setup();
    update(&mut app, press(KeyCode::Char('L')));
    assert!(matches!(app.take_effects().as_slice(), [Effect::Send(Command::ViewLeaderboards(2025))]));
    // Before the engine answers: a loading line.
    let screen = render(&mut app, &core, 100, 20);
    assert!(screen.contains("Leaderboards · 2025") && screen.contains("loading"), "{screen}");

    app.leaderboards = Some(lb_view(60));
    let screen = render(&mut app, &core, 100, 20);
    assert!(screen.contains("Flock of Coders #31/60"), "board tab with position: {screen}");
    assert!(screen.contains("Barn !"), "{screen}");
    assert!(screen.contains("you: #31 of 60"), "{screen}");
    // Barn was never fetched, so a refresh may run at once: no countdown.
    assert!(screen.contains("updated 3 min ago") && !screen.contains("next refresh"), "{screen}");
    let mut all_fetched = lb_view(60);
    all_fetched.boards.truncate(1);
    app.leaderboards = Some(all_fetched);
    let screen = render(&mut app, &core, 100, 20);
    assert!(screen.contains("updated 3 min ago · next refresh in 12 min"), "{screen}");
    app.leaderboards = Some(lb_view(60));
    // 60 rows don't fit: the view scrolls to keep your row visible.
    let screen = render(&mut app, &core, 100, 20);
    assert!(screen.contains("›31)  700  ★ 20  member30"), "{screen}");
    assert!(!screen.contains(" 1) 1000"), "{screen}");
    // Home scrolls to the top; m follows you again.
    update(&mut app, press(KeyCode::Home));
    let screen = render(&mut app, &core, 100, 20);
    assert!(screen.contains(" 1) 1000  ★ 20  member0") && !screen.contains("›31)"), "{screen}");
    update(&mut app, press(KeyCode::Char('m')));
    assert!(render(&mut app, &core, 100, 20).contains("›31)"));

    // The second board failed: its error shows; → past the end stays on the last board.
    update(&mut app, press(KeyCode::Right));
    update(&mut app, press(KeyCode::Right));
    let screen = render(&mut app, &core, 100, 20);
    assert!(screen.contains("! leaderboard 2: not a member"), "{screen}");
    assert!(screen.contains("you: not on this board"), "{screen}");

    // The join field replaces the key hints.
    update(&mut app, press(KeyCode::Char('j')));
    for c in "9-ab".chars() {
        update(&mut app, press(KeyCode::Char(c)));
    }
    let screen = render(&mut app, &core, 100, 20);
    assert!(screen.contains("join code: 9-ab"), "{screen}");

    // Empty states, and tiny terminals don't panic.
    app.leaderboards = Some(LeaderboardsView { boards: vec![], ..lb_view(0) });
    update(&mut app, press(KeyCode::Esc));
    assert!(render(&mut app, &core, 100, 20).contains("aren't on any private leaderboard"));
    for (w, h) in [(30, 8), (12, 4), (5, 3), (1, 1)] {
        render(&mut app, &core, w, h);
    }
}
