//! Headless smoke test: a real `AppCore` over a temp project with a fake provider, an in-memory
//! credential store and a real solution process (`adv-gui-fake-solution`), drawn through
//! `AdvApp::show` with `egui::Context::run_ui`. No window, no network.

use adv_app::{AppCore, AppOptions, Services};
use adv_auth::{AuthError, Credential, CredentialSource, CredentialStore, SaveTarget, TokenValidator};
use adv_core::config::{ConfigLevel, ConfigSources, UserSource};
use adv_core::doc::{Block, Doc, Inline};
use adv_core::provider::*;
use adv_core::samples::{Sample, SampleSet, SampleSource};
use adv_core::{EventId, PartRef, Project, ProjectConfig, PuzzleId};
use adv_gui::AdvApp;
use adv_gui::modals::EmptyFolderChoice;
use chrono::{DateTime, Utc};
use egui::{Context, Pos2, RawInput, Rect, vec2};
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const FAKE: &str = env!("CARGO_BIN_EXE_adv-gui-fake-solution");
const YEAR: u32 = 2025;
const OLD_YEAR: u32 = 2024;
const SOL: &str = "solutions/2025/day01/fake";
const OLD_SOL: &str = "solutions/2024/day02/old";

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

struct FakeProvider {
    store: Arc<MemStore>,
}

impl FakeProvider {
    fn authed(&self) -> Result<(), ProviderError> {
        if self.store.token.lock().unwrap().is_some() { Ok(()) } else { Err(ProviderError::NotAuthenticated) }
    }
}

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
        12
    }
    fn sets(&self, _now: DateTime<Utc>) -> Vec<u32> {
        vec![YEAR, OLD_YEAR]
    }
    fn unlock_time(&self, id: &PuzzleId) -> DateTime<Utc> {
        let s = if id.puzzle <= 3 { "2000-01-01T00:00:00Z" } else { "2100-01-01T00:00:00Z" };
        s.parse().unwrap()
    }
    fn current(&self, _now: DateTime<Utc>) -> Option<PuzzleId> {
        None
    }
    fn web_url(&self, id: &PuzzleId) -> String {
        format!("https://example.invalid/{}/day/{}", id.set, id.puzzle)
    }
    async fn description(&self, id: &PuzzleId, _refresh: bool) -> Result<PuzzleDescription, ProviderError> {
        self.authed()?;
        let doc = Doc {
            blocks: vec![
                Block::Heading { level: 2, inlines: vec![Inline::Text { text: "--- Day 1: Gui Test ---".into() }] },
                Block::Para {
                    inlines: vec![
                        Inline::Text { text: "For example, the sum is ".into() },
                        Inline::CodeEm { text: "6".into() },
                    ],
                },
                Block::Code { text: "1\n2\n3\n".into() },
            ],
        };
        Ok(PuzzleDescription {
            id: id.clone(),
            title: "Gui Test".into(),
            parts: vec![PartDescription { part: 1, doc, answer: None }],
            samples: SampleSet {
                samples: vec![Sample::new("1\n2\n3\n", SampleSource::Extracted).with(1, "6")],
                hidden: vec![],
            },
            fetched_at: Utc::now(),
        })
    }
    async fn input(&self, _id: &PuzzleId) -> Result<String, ProviderError> {
        self.authed()?;
        Ok("10\n20\n".into())
    }
    async fn progress(&self, set: u32) -> Result<SetProgress, ProviderError> {
        self.authed()?;
        Ok(SetProgress { set, stars: BTreeMap::new(), user: Some("tester".into()) })
    }
    async fn submit(&self, _part: &PartRef, _answer: &str) -> Result<SubmitOutcome, ProviderError> {
        self.authed()?;
        Ok(SubmitOutcome::Wrong { hint: None, wait: None })
    }
    async fn memberships(&self) -> Result<(adv_core::leaderboard::Memberships, DateTime<Utc>), ProviderError> {
        self.authed()?;
        let boards = vec![adv_core::leaderboard::BoardRef { id: "1".into(), name: "Flock".into() }];
        Ok((adv_core::leaderboard::Memberships { me: Some("7".into()), boards }, Utc::now()))
    }
    async fn leaderboard(
        &self,
        set: u32,
        id: &str,
    ) -> Result<(adv_core::leaderboard::Leaderboard, DateTime<Utc>), ProviderError> {
        self.authed()?;
        let member = |id: &str, name: &str, score: u64| adv_core::leaderboard::Member {
            id: id.into(),
            name: Some(name.into()),
            local_score: score,
            stars: 2,
            last_star: None,
            days: BTreeMap::new(),
        };
        let members = vec![member("9", "rival", 50), member("7", "tester", 30), member("8", "other", 10)];
        Ok((adv_core::leaderboard::Leaderboard { id: id.into(), set, owner_id: id.into(), members }, Utc::now()))
    }
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn start(project: &Project, authed: bool) -> AppCore {
    let store = Arc::new(MemStore::default());
    if authed {
        *store.token.lock().unwrap() = Some("good".into());
    }
    let services = Services {
        provider: Arc::new(FakeProvider { store: store.clone() }),
        validator: Arc::new(FakeValidator),
        store,
    };
    let options = AppOptions { waker: None, kinds: Some(adv_gui::app::kind_registry()), offline: false };
    AppCore::start_with_services(project.clone(), options, services).unwrap()
}

fn project(tmp: &Path) -> Project {
    let project = Project::init_with(tmp, ProjectConfig::default(), &sources(tmp)).unwrap();
    let fake = FAKE.replace('\\', "/");
    write(
        &project.root.join(SOL).join("adv.toml"),
        &format!(
            "name = \"fake\"\nlanguage = \"rust\"\n[run]\ncommand = ['{fake}']\n\
             [[solves]]\nyear = {YEAR}\nday = 1\nparts = [1, 2]\n"
        ),
    );
    write(
        &project.root.join(OLD_SOL).join("adv.toml"),
        &format!(
            "name = \"old\"\nlanguage = \"rust\"\n[run]\ncommand = ['{fake}']\n\
             [[solves]]\nyear = {OLD_YEAR}\nday = 2\nparts = [1]\n"
        ),
    );
    project
}

/// User and system levels inside the temp dir (never the machine's real configuration).
fn sources(tmp: &Path) -> ConfigSources {
    ConfigSources {
        system: Some(tmp.join("system-config").join("config.toml")),
        user: Some(UserSource {
            config_file: tmp.join("user-config").join("config.toml"),
            data_dir: tmp.join("user-data"),
        }),
    }
}

fn input() -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1400.0, 900.0))),
        max_texture_side: Some(4096),
        ..Default::default()
    }
}

fn frame(ctx: &Context, app: &mut AdvApp) -> Vec<String> {
    let mut out = ctx.run_ui(input(), |ui| app.show(ui));
    out.textures_delta.clear();
    adv_gui::shape_texts(&out.shapes)
}

/// Run frames until `pred` holds on the painted texts (panics after `secs`).
fn frames_until(ctx: &Context, app: &mut AdvApp, secs: u64, pred: impl Fn(&[String]) -> bool) -> Vec<String> {
    let deadline = Instant::now() + Duration::from_secs(secs);
    loop {
        let texts = frame(ctx, app);
        if pred(&texts) {
            return texts;
        }
        if Instant::now() > deadline {
            panic!("timed out; last frame texts: {texts:#?}");
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

fn has(texts: &[String], needle: &str) -> bool {
    texts.iter().any(|t| t.contains(needle))
}

#[test]
fn opens_puzzle_runs_samples_and_shows_pass() {
    let tmp = tempfile::tempdir().unwrap();
    let project = project(tmp.path());
    let core = start(&project, true);
    let mut app = AdvApp::with_core(core);
    let ctx = Context::default();

    // The list shows the newest year with solutions, one row per day, the solution inline.
    let texts = frames_until(&ctx, &mut app, 10, |t| has(t, "2025 · 0★") && has(t, "fake (rust)"));
    assert!(has(&texts, "No puzzle open"), "{texts:?}");
    assert!(has(&texts, "Day 1") && has(&texts, "part 1") && has(&texts, "no solution"), "{texts:?}");
    assert!(!has(&texts, "old (rust)"), "other years' days must not appear: {texts:?}");
    assert!(!has(&texts, "Part 1"), "no per-part rows: {texts:?}");
    assert_eq!(app.year(), Some(YEAR));

    app.open(PuzzleId::aoc(YEAR, 1));
    // The tab opens, the description loads, the samples run eagerly and pass.
    let texts = frames_until(&ctx, &mut app, 30, |t| has(t, "PASS") && has(t, "Gui Test") && has(t, "acc=6"));
    assert!(has(&texts, "Samples (1)"), "{texts:?}");
    assert!(has(&texts, "Accumulator"), "scene view title missing: {texts:?}");
    assert!(has(&texts, "fake (rust)"), "list solution missing: {texts:?}");
    // The log shows run output.
    let texts = frames_until(&ctx, &mut app, 5, |t| has(t, "plain output line"));
    assert!(has(&texts, "stderr fake stderr line"), "{texts:?}");
    assert!(!app.submit_dialog_open());

    // A real run (only on request) shows its answer in the output area (auto-selected run).
    app.core().unwrap().send(adv_app::Command::RunReal { part: PuzzleId::aoc(YEAR, 1).part(1), solution: None });
    frames_until(&ctx, &mut app, 30, |t| has(t, "fake · real input") && has(t, "30"));
    let real = app
        .core()
        .unwrap()
        .with_session(&PuzzleId::aoc(YEAR, 1), |s| {
            s.runs_for(1).find(|r| r.key.input == adv_app::InputKindKey::Real).map(|r| r.verdict.clone())
        })
        .flatten();
    assert!(real.is_some(), "real run record missing");

    // Submit confirmation opens only on request; nothing is sent until Confirm.
    app.request_submit(PuzzleId::aoc(YEAR, 1).part(1), "30".into());
    let texts = frames_until(&ctx, &mut app, 5, |t| has(t, "Submit answer?"));
    assert!(has(&texts, "Confirm submit"), "{texts:?}");
    assert!(app.submit_dialog_open());
}

#[test]
fn leaderboards_window_shows_your_position() {
    let tmp = tempfile::tempdir().unwrap();
    let project = project(tmp.path());
    let core = start(&project, true);
    let mut app = AdvApp::with_core(core);
    let ctx = Context::default();
    frames_until(&ctx, &mut app, 10, |t| has(t, "2025 · 0★"));
    assert!(!app.leaderboards_open());
    app.open_leaderboards();
    let texts = frames_until(&ctx, &mut app, 10, |t| has(t, "you: #2 of 3"));
    assert!(has(&texts, "Flock · #2/3"), "{texts:?}");
    assert!(has(&texts, "tester (you)") && has(&texts, "rival"), "{texts:?}");
    assert!(has(&texts, "⟳ Refresh") && has(&texts, "Join"), "{texts:?}");
    assert!(app.leaderboards_open());
}

#[test]
fn login_dialog_on_auth_required() {
    let tmp = tempfile::tempdir().unwrap();
    let project = project(tmp.path());
    let core = start(&project, false);
    let mut app = AdvApp::with_core(core);
    let ctx = Context::default();
    app.open(PuzzleId::aoc(YEAR, 1));
    let texts = frames_until(&ctx, &mut app, 20, |t| has(t, "Session token"));
    assert!(app.login_dialog_open());
    assert!(has(&texts, "Open login page"), "{texts:?}");
}

#[test]
fn setup_screen_without_solution_dirs() {
    let tmp = tempfile::tempdir().unwrap();
    let cfg = tmp.path().join("cfg").join("config.toml");
    let user = Project::user_at(&cfg, &tmp.path().join("data"));
    let mut app = AdvApp::with_located(user, Box::new(|_| anyhow::bail!("not used")));
    assert!(!app.has_project());
    let ctx = Context::default();
    let texts = frame(&ctx, &mut app);
    assert!(has(&texts, "Where are your solutions?"), "{texts:?}");
    assert!(has(&texts, "Use this folder"), "{texts:?}");
    assert!(!cfg.exists(), "nothing written before the folder is chosen");
    // The configuration window is reachable before any solution directory exists.
    app.open_config();
    let texts = frames_until(&ctx, &mut app, 5, |t| has(t, "Solution directories"));
    assert!(app.config_open());
    assert!(has(&texts, "Configuration") && has(&texts, "Solution directories"), "{texts:?}");
    assert!(has(&texts, "not in a local project") && has(&texts, "Create"), "{texts:?}");
    assert!(!cfg.exists(), "opening the window writes nothing");
}

#[test]
fn config_window_and_an_empty_folder() {
    let tmp = tempfile::tempdir().unwrap();
    let project = project(tmp.path());
    let core = start(&project, true);
    let mut app = AdvApp::with_core(core);
    let ctx = Context::default();
    frames_until(&ctx, &mut app, 10, |t| has(t, "fake (rust)"));

    // Every level is listed with its file and the values with their origin.
    app.open_config();
    let texts = frames_until(&ctx, &mut app, 5, |t| has(t, "Settings in effect"));
    assert!(app.config_open());
    for want in ["local", "user", "system", "aoc.throttle_secs", "default", "Show in folder", "Create", "Terminal"] {
        assert!(has(&texts, want), "missing {want:?}: {texts:?}");
    }
    assert!(has(&texts, &project.root.join("solutions").display().to_string()), "{texts:?}");

    // "Open folder…" on a folder without solutions asks what to do instead of failing.
    let empty = tmp.path().join("empty");
    std::fs::create_dir_all(&empty).unwrap();
    app.core().unwrap().send(adv_app::Command::AddSolutions(empty.clone()));
    let texts = frames_until(&ctx, &mut app, 10, |t| has(t, "No solutions in this folder"));
    assert!(has(&texts, "Add as solution directory") && has(&texts, "New solution here…"), "{texts:?}");
    assert_eq!(app.empty_folder_dialog(), Some(empty.clone()));
    app.choose_empty_folder(EmptyFolderChoice::AddAsDirectory(ConfigLevel::Local));
    assert!(app.empty_folder_dialog().is_none());
    let cfg = std::fs::read_to_string(project.config_path()).unwrap();
    assert!(cfg.contains(&empty.display().to_string().replace('\\', "/")), "{cfg}");
    // The engine reloads the configuration and searches the new directory.
    let deadline = Instant::now() + Duration::from_secs(10);
    while !app.core().unwrap().project().solution_roots().contains(&empty) {
        assert!(Instant::now() < deadline, "the engine did not reload the configuration");
        frame(&ctx, &mut app);
        std::thread::sleep(Duration::from_millis(30));
    }
    // The original solutions stay (the local level inherited the default directory).
    frames_until(&ctx, &mut app, 10, |t| has(t, "fake (rust)"));

    // "New solution here…": an empty folder becomes the solution folder itself.
    let blank = tmp.path().join("blank");
    std::fs::create_dir_all(&blank).unwrap();
    app.core().unwrap().send(adv_app::Command::AddSolutions(blank.clone()));
    frames_until(&ctx, &mut app, 10, |t| has(t, "No solutions in this folder"));
    app.choose_empty_folder(EmptyFolderChoice::NewSolution);
    let d = app.scaffold_dialog().expect("scaffold dialog");
    assert_eq!(d.location, tmp.path().display().to_string());
    assert_eq!(d.folder, "blank");
}

/// eframe storage in memory.
#[derive(Default)]
struct MemStorage(BTreeMap<String, String>);

impl eframe::Storage for MemStorage {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.to_string(), value);
    }
    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }
    fn flush(&mut self) {}
}

#[test]
fn year_picker_restores_and_persists_the_year() {
    let tmp = tempfile::tempdir().unwrap();
    let project = project(tmp.path());
    let core = start(&project, true);
    let mut app = AdvApp::with_core(core);
    let ctx = Context::default();

    // The persisted year is restored: only its days appear.
    let mut storage = MemStorage::default();
    storage.0.insert(adv_gui::app::YEAR_KEY.into(), OLD_YEAR.to_string());
    app.load_settings(&storage);
    assert_eq!(app.year(), Some(OLD_YEAR));
    let texts = frames_until(&ctx, &mut app, 10, |t| has(t, "2024 · 0★") && has(t, "old (rust)"));
    assert!(!has(&texts, "fake (rust)"), "{texts:?}");
    assert!(has(&texts, "◀") && has(&texts, "▶"), "{texts:?}");

    // Switching years (as ▶ and the combo do) shows the other year and is saved.
    app.set_year(YEAR);
    let texts = frames_until(&ctx, &mut app, 10, |t| has(t, "2025 · 0★") && has(t, "fake (rust)"));
    assert!(!has(&texts, "old (rust)"), "{texts:?}");
    app.save_settings(&mut storage);
    assert_eq!(storage.0.get(adv_gui::app::YEAR_KEY).map(String::as_str), Some("2025"));
    assert_eq!(storage.0.get(adv_gui::app::THEME_KEY).map(String::as_str), Some("dark"));

    // A persisted year that no longer exists falls back to the default.
    let core = start(&project, true);
    let mut app = AdvApp::with_core(core);
    storage.0.insert(adv_gui::app::YEAR_KEY.into(), "1999".into());
    app.load_settings(&storage);
    assert_eq!(app.year(), Some(YEAR));
}
