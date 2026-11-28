//! Integration test: the TUI state machine + renderer driving a real `AppCore` over a temp
//! project, with a fake provider, an in-memory credential store and a real solution process
//! (`adv-tui-fake-solution`). No network, no terminal.

use adv_app::*;
use adv_auth::{AuthError, Credential, CredentialSource, CredentialStore, SaveTarget, TokenValidator};
use adv_core::doc::{Block, Doc, Inline};
use adv_core::provider::*;
use adv_core::samples::{Sample, SampleSet, SampleSource};
use adv_core::verdict::Verdict;
use adv_core::{EventId, PartRef, Project, ProjectConfig, PuzzleId};
use adv_tui::{Action, App, TuiOptions, View, apply_effects, draw, new_app, update};
use chrono::{DateTime, Utc};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const FAKE: &str = env!("CARGO_BIN_EXE_adv-tui-fake-solution");
const YEAR: u32 = 2025;

#[derive(Default)]
struct MemStore {
    token: Mutex<Option<String>>,
}

impl CredentialStore for MemStore {
    fn load(&self, _service: &str) -> Result<Option<Credential>, AuthError> {
        Ok(self.token.lock().unwrap().clone().map(|token| Credential { token, source: CredentialSource::Keyring }))
    }
    fn save(&self, _service: &str, token: &str, _target: &SaveTarget) -> Result<CredentialSource, AuthError> {
        *self.token.lock().unwrap() = Some(token.to_string());
        Ok(CredentialSource::Keyring)
    }
    fn clear(&self, _service: &str) -> Result<(), AuthError> {
        *self.token.lock().unwrap() = None;
        Ok(())
    }
}

struct FakeValidator;

#[async_trait::async_trait]
impl TokenValidator for FakeValidator {
    async fn validate(&self, token: &str) -> Result<Option<String>, AuthError> {
        if token == "good" { Ok(Some("tester".into())) } else { Err(AuthError::Invalid) }
    }
}

/// Days 1..=2 unlocked, 3..=5 locked; one part-1 sample `1 2 3` → 6.
struct FakeProvider;

#[async_trait::async_trait]
impl Provider for FakeProvider {
    fn event(&self) -> EventId {
        EventId::aoc()
    }
    fn labels(&self) -> Labels {
        Labels { event: "Fake Code", set: "Year", puzzle: "Day" }
    }
    fn parts_per_puzzle(&self) -> u8 {
        2
    }
    fn puzzles_in_set(&self, _set: u32) -> u32 {
        5
    }
    fn sets(&self, _now: DateTime<Utc>) -> Vec<u32> {
        vec![YEAR]
    }
    fn unlock_time(&self, id: &PuzzleId) -> DateTime<Utc> {
        let s = if id.puzzle <= 2 { "2000-01-01T00:00:00Z" } else { "2100-01-01T00:00:00Z" };
        s.parse().unwrap()
    }
    fn current(&self, _now: DateTime<Utc>) -> Option<PuzzleId> {
        None
    }
    fn web_url(&self, id: &PuzzleId) -> String {
        format!("https://example.invalid/{}/day/{}", id.set, id.puzzle)
    }
    async fn description(&self, id: &PuzzleId, _refresh: bool) -> Result<PuzzleDescription, ProviderError> {
        let doc = Doc {
            blocks: vec![Block::Heading {
                level: 2,
                inlines: vec![Inline::Text { text: format!("--- Day {}: Fake ---", id.puzzle) }],
            }],
        };
        Ok(PuzzleDescription {
            id: id.clone(),
            title: format!("Fake Day {}", id.puzzle),
            parts: vec![PartDescription { part: 1, doc, answer: None }],
            samples: SampleSet {
                part1: vec![Sample {
                    input: "1\n2\n3\n".into(),
                    expected: Some("6".into()),
                    source: SampleSource::Extracted,
                }],
                part2: vec![],
            },
            fetched_at: Utc::now(),
        })
    }
    async fn input(&self, _id: &PuzzleId) -> Result<String, ProviderError> {
        Err(ProviderError::NotAuthenticated)
    }
    async fn progress(&self, set: u32) -> Result<SetProgress, ProviderError> {
        Ok(SetProgress { set, stars: BTreeMap::new(), user: None })
    }
    async fn submit(&self, _part: &PartRef, _answer: &str) -> Result<SubmitOutcome, ProviderError> {
        Err(ProviderError::NotAuthenticated)
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn render(app: &mut App, core: &AppCore) -> String {
    let mut term = Terminal::new(TestBackend::new(120, 32)).unwrap();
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

/// One loop iteration of `run_with_core`, minus the terminal.
fn step(app: &mut App, core: &AppCore) {
    apply_effects(app, core);
    for ev in core.drain_events() {
        app.on_event(ev);
    }
    app.sync(core);
    update(app, Action::Tick(Instant::now()));
}

fn wait(app: &mut App, core: &AppCore, what: &str, mut done: impl FnMut(&App) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !done(app) {
        assert!(Instant::now() < deadline, "timed out waiting for {what}; status {:?}", app.status);
        step(app, core);
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn opens_puzzle_runs_samples_and_renders_pass_and_scene() {
    let tmp = tempfile::tempdir().unwrap();
    let project =
        Project::init_with(tmp.path(), ProjectConfig::default(), &adv_core::config::ConfigSources::none()).unwrap();
    let sol = "solutions/2025/day01/fake";
    write(
        &project.root.join(sol).join("adv.toml"),
        &format!(
            "name = \"fake\"\nlanguage = \"rust\"\n[run]\ncommand = ['{FAKE}']\n\
             [[solves]]\nyear = {YEAR}\nday = 1\nparts = [1, 2]\n"
        ),
    );
    write(&project.root.join(sol).join("main.txt"), "v1\n");
    let store = Arc::new(MemStore::default());
    *store.token.lock().unwrap() = Some("good".into());
    let services = Services { provider: Arc::new(FakeProvider), validator: Arc::new(FakeValidator), store };
    let core = AppCore::start_with_services(project, AppOptions::default(), services).unwrap();

    let mut app = new_app(&core, &TuiOptions { open: Some(PuzzleId::aoc(YEAR, 1)) });
    assert_eq!(app.event_label, "Fake Code");
    assert_eq!(app.tabs.len(), 1, "the requested puzzle is opened immediately");
    wait(&mut app, &core, "a passing sample run", |a| {
        a.tab().and_then(|t| t.current_run()).is_some_and(|r| !r.running && r.verdict == Some(Verdict::Pass))
    });
    wait(&mut app, &core, "the tree badge", |a| {
        a.tree.sets[0].puzzles[0].parts[0].solutions[0].sample_verdict == Some(Verdict::Pass)
    });

    let screen = render(&mut app, &core);
    assert!(screen.contains("Fake Code"), "{screen}");
    assert!(screen.contains("2025 01 Fake Day 1"), "tab title: {screen}");
    assert!(screen.contains("✓ PASS"), "{screen}");
    assert!(screen.contains("answer 6"), "{screen}");
    assert!(screen.contains("· fake ✓"), "list badge: {screen}");
    assert!(screen.contains("Accumulator · text"), "scene: {screen}");
    assert!(screen.contains("3/3"), "timeline: {screen}");

    // Scrub to the first frame through the engine's scene cache.
    update(&mut app, Action::FocusPane);
    update(&mut app, Action::ScrubStart);
    let screen = render(&mut app, &core);
    assert!(screen.contains("1/3"), "{screen}");

    // Log view shows the run's output with stderr.
    update(&mut app, Action::SetView(View::Log));
    let screen = render(&mut app, &core);
    assert!(screen.contains("plain output line"), "{screen}");
    assert!(screen.contains("fake stderr line"), "{screen}");

    // `r` re-runs the samples through the engine; the run passes again.
    let before = app.tab().unwrap().current_run().unwrap().started_at;
    update(&mut app, Action::RunSamples);
    wait(&mut app, &core, "the re-run", |a| {
        a.tab()
            .and_then(|t| t.current_run())
            .is_some_and(|r| r.started_at > before && !r.running && r.verdict == Some(Verdict::Pass))
    });
    assert!(app.tab().unwrap().following(), "a new run resets the scrubber to follow");
}
