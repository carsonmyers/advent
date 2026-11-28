//! Integration tests for `AppCore` with a fake provider, an in-memory credential store and a
//! real solution process (`adv-app-fake-solution`). No network.

use adv_app::*;
use adv_auth::{AuthError, Credential, CredentialSource, CredentialStore, SaveTarget, TokenValidator};
use adv_core::doc::Doc;
use adv_core::provider::*;
use adv_core::samples::{Sample, SampleSet, SampleSource};
use adv_core::scaffold::ScaffoldRequest;
use adv_core::state::{State, SubmissionResult};
use adv_core::verdict::Verdict;
use adv_core::{EventId, PartRef, Project, ProjectConfig, PuzzleId, SolutionId};
use chrono::{DateTime, Utc};
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const FAKE: &str = env!("CARGO_BIN_EXE_adv-app-fake-solution");
const YEAR: u32 = 2025;
const SOL: &str = "solutions/2025/day01/fake";
const REAL_INPUT: &str = "10\n20\n30\n";

// ------------------------------------------------------------------ fakes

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

/// Days 1..=3 of every set are unlocked, 4..=12 locked. Authenticated iff the store has a token.
/// Progress has an in-memory "local cache" (`cache`), filled by every successful fetch.
struct FakeProvider {
    cache_dir: PathBuf,
    store: Arc<MemStore>,
    part1_solved: AtomicBool,
    script: Mutex<VecDeque<SubmitOutcome>>,
    submitted: Mutex<Vec<(PartRef, String)>>,
    /// Authenticated (network-like) calls.
    calls: AtomicUsize,
    sets: Mutex<Vec<u32>>,
    cache: Mutex<HashMap<u32, (SetProgress, DateTime<Utc>)>>,
    progress_calls: AtomicUsize,
    refresh_calls: AtomicUsize,
    /// Sets in the order their progress was fetched.
    fetch_log: Mutex<Vec<u32>>,
    in_flight: AtomicUsize,
    max_in_flight: AtomicUsize,
    progress_delay: Mutex<Duration>,
    fail_progress: AtomicBool,
    /// The extracted samples of every description.
    samples: Mutex<SampleSet>,
    lb: Mutex<FakeLb>,
}

/// Leaderboards of the fake: boards "1" (Flock) and, once joined with `2-abc`, "2" (Barn).
/// Caches debounce like the real provider; `fetches` counts network-like calls.
#[derive(Default)]
struct FakeLb {
    memberships: Option<(adv_core::leaderboard::Memberships, DateTime<Utc>)>,
    boards: HashMap<(u32, String), (adv_core::leaderboard::Leaderboard, DateTime<Utc>)>,
    joined: bool,
    /// ("list" | board id) per network-like call.
    fetches: Vec<String>,
}

fn fake_board(set: u32, id: &str) -> adv_core::leaderboard::Leaderboard {
    use adv_core::leaderboard::{Leaderboard, Member};
    let member = |id: &str, name: &str, score: u64| Member {
        id: id.into(),
        name: Some(name.into()),
        local_score: score,
        stars: (score / 10) as u32,
        last_star: None,
        days: BTreeMap::new(),
    };
    Leaderboard {
        id: id.into(),
        set,
        owner_id: id.into(),
        members: vec![member("9", "rival", 50), member("7", "tester", 30), member("8", "other", 10)],
    }
}

/// The fake's extracted samples: one sample for both parts (sum 6, max 3).
fn fetched_samples() -> SampleSet {
    SampleSet {
        samples: vec![Sample::new("1\n2\n3\n", SampleSource::Extracted).with(1, "6").with(2, "3")],
        hidden: vec![],
    }
}

impl FakeProvider {
    async fn fetch_progress(&self, set: u32, refresh: bool) -> Result<SetProgress, ProviderError> {
        self.authed()?;
        (if refresh { &self.refresh_calls } else { &self.progress_calls }).fetch_add(1, Ordering::SeqCst);
        self.fetch_log.lock().unwrap().push(set);
        let n = self.in_flight.fetch_add(1, Ordering::SeqCst) + 1;
        self.max_in_flight.fetch_max(n, Ordering::SeqCst);
        let delay = *self.progress_delay.lock().unwrap();
        tokio::time::sleep(delay).await;
        self.in_flight.fetch_sub(1, Ordering::SeqCst);
        if self.fail_progress.load(Ordering::SeqCst) {
            return Err(ProviderError::Network("boom".into()));
        }
        let stars = if self.part1_solved.load(Ordering::SeqCst) { 1 } else { 0 };
        let p = SetProgress { set, stars: BTreeMap::from([(1, stars)]), user: Some("tester".into()) };
        self.cache.lock().unwrap().insert(set, (p.clone(), Utc::now()));
        Ok(p)
    }
    fn description_path(&self, id: &PuzzleId) -> PathBuf {
        self.cache_dir.join("aoc").join(id.set.to_string()).join(format!("{:02}", id.puzzle)).join("description.html")
    }
}

impl FakeProvider {
    fn authed(&self) -> Result<(), ProviderError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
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
        self.sets.lock().unwrap().clone()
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
        let solved = self.part1_solved.load(Ordering::SeqCst);
        let mut parts = vec![PartDescription { part: 1, doc: Doc::default(), answer: solved.then(|| "60".into()) }];
        if solved {
            parts.push(PartDescription { part: 2, doc: Doc::default(), answer: None });
        }
        let path = self.description_path(id);
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(&path, "<html></html>")?;
        Ok(PuzzleDescription {
            id: id.clone(),
            title: format!("Fake Day {}", id.puzzle),
            parts,
            samples: self.samples.lock().unwrap().clone(),
            fetched_at: Utc::now(),
        })
    }
    async fn input(&self, id: &PuzzleId) -> Result<String, ProviderError> {
        self.authed()?;
        let dir = self.cache_dir.join("aoc").join(id.set.to_string()).join(format!("{:02}", id.puzzle));
        std::fs::create_dir_all(&dir)?;
        std::fs::write(dir.join("input.txt"), REAL_INPUT)?;
        Ok(REAL_INPUT.into())
    }
    async fn progress(&self, set: u32) -> Result<SetProgress, ProviderError> {
        self.fetch_progress(set, false).await
    }
    async fn refresh_progress(&self, set: u32) -> Result<SetProgress, ProviderError> {
        self.fetch_progress(set, true).await
    }
    fn cached_progress(&self, set: u32) -> Option<(SetProgress, DateTime<Utc>)> {
        self.cache.lock().unwrap().get(&set).cloned()
    }
    fn has_cached_description(&self, id: &PuzzleId) -> bool {
        self.description_path(id).is_file()
    }
    async fn submit(&self, part: &PartRef, answer: &str) -> Result<SubmitOutcome, ProviderError> {
        self.authed()?;
        self.submitted.lock().unwrap().push((part.clone(), answer.to_string()));
        let outcome =
            self.script.lock().unwrap().pop_front().unwrap_or(SubmitOutcome::Wrong { hint: None, wait: None });
        if outcome == SubmitOutcome::Correct && part.part == 1 {
            self.part1_solved.store(true, Ordering::SeqCst);
        }
        Ok(outcome)
    }
    async fn memberships(&self) -> Result<(adv_core::leaderboard::Memberships, DateTime<Utc>), ProviderError> {
        use adv_core::leaderboard::{BoardRef, Memberships, may_refresh};
        let now = Utc::now();
        let mut lb = self.lb.lock().unwrap();
        if let Some((m, at)) = &lb.memberships
            && !may_refresh(Some(*at), now)
        {
            return Ok((m.clone(), *at));
        }
        self.authed()?;
        lb.fetches.push("list".into());
        let mut boards = vec![BoardRef { id: "1".into(), name: "Flock".into() }];
        if lb.joined {
            boards.push(BoardRef { id: "2".into(), name: "Barn".into() });
        }
        let m = Memberships { me: Some("7".into()), boards };
        lb.memberships = Some((m.clone(), now));
        Ok((m, now))
    }
    fn cached_memberships(&self) -> Option<(adv_core::leaderboard::Memberships, DateTime<Utc>)> {
        self.lb.lock().unwrap().memberships.clone()
    }
    async fn leaderboard(
        &self,
        set: u32,
        id: &str,
    ) -> Result<(adv_core::leaderboard::Leaderboard, DateTime<Utc>), ProviderError> {
        let now = Utc::now();
        let mut lb = self.lb.lock().unwrap();
        if let Some((b, at)) = lb.boards.get(&(set, id.to_string()))
            && !adv_core::leaderboard::may_refresh(Some(*at), now)
        {
            return Ok((b.clone(), *at));
        }
        self.authed()?;
        lb.fetches.push(id.to_string());
        if self.fail_progress.load(Ordering::SeqCst) {
            return Err(ProviderError::Network("boom".into()));
        }
        let b = fake_board(set, id);
        lb.boards.insert((set, id.to_string()), (b.clone(), now));
        Ok((b, now))
    }
    fn cached_leaderboard(&self, set: u32, id: &str) -> Option<(adv_core::leaderboard::Leaderboard, DateTime<Utc>)> {
        self.lb.lock().unwrap().boards.get(&(set, id.to_string())).cloned()
    }
    async fn join_leaderboard(&self, code: &str) -> Result<adv_core::leaderboard::BoardRef, ProviderError> {
        self.authed()?;
        if code != "2-abc" {
            return Err(ProviderError::Rejected("That code doesn't seem to be valid.".into()));
        }
        {
            let mut lb = self.lb.lock().unwrap();
            lb.joined = true;
            lb.memberships = None; // re-fetched, as the real provider does
        }
        self.memberships().await?;
        Ok(adv_core::leaderboard::BoardRef { id: "2".into(), name: "Barn".into() })
    }
}

// ------------------------------------------------------------------ fixture

struct Fixture {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    project: Project,
    store: Arc<MemStore>,
    provider: Arc<FakeProvider>,
    wakes: Arc<AtomicUsize>,
}

fn manifest(name: &str, day: u32, parts: &str, extra_args: &str) -> String {
    format!(
        "name = \"{name}\"\nlanguage = \"rust\"\n[run]\ncommand = ['{FAKE}'{extra_args}]\n\
         [[solves]]\nyear = {YEAR}\nday = {day}\nparts = {parts}\n"
    )
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

impl Fixture {
    fn new(authed: bool) -> Self {
        let tmp = tempfile::tempdir().unwrap();
        let project =
            Project::init_with(tmp.path(), ProjectConfig::default(), &adv_core::config::ConfigSources::none()).unwrap();
        let root = project.root.clone();
        write(&root.join(SOL).join("adv.toml"), &manifest("fake", 1, "[1, 2]", ""));
        write(&root.join(SOL).join("main.txt"), "v1\n");
        let store = Arc::new(MemStore::default());
        if authed {
            *store.token.lock().unwrap() = Some("good".into());
        }
        let provider = Arc::new(FakeProvider {
            cache_dir: project.cache_dir(),
            store: store.clone(),
            part1_solved: AtomicBool::new(false),
            script: Mutex::new(VecDeque::new()),
            submitted: Mutex::new(Vec::new()),
            calls: AtomicUsize::new(0),
            sets: Mutex::new(vec![YEAR]),
            cache: Mutex::new(HashMap::new()),
            progress_calls: AtomicUsize::new(0),
            refresh_calls: AtomicUsize::new(0),
            fetch_log: Mutex::new(Vec::new()),
            in_flight: AtomicUsize::new(0),
            max_in_flight: AtomicUsize::new(0),
            progress_delay: Mutex::new(Duration::ZERO),
            fail_progress: AtomicBool::new(false),
            samples: Mutex::new(fetched_samples()),
            lb: Mutex::new(FakeLb::default()),
        });
        Fixture { _tmp: tmp, root, project, store, provider, wakes: Arc::new(AtomicUsize::new(0)) }
    }

    fn start(&self) -> AppCore {
        self.start_opts(false)
    }

    fn start_opts(&self, offline: bool) -> AppCore {
        let wakes = self.wakes.clone();
        let options = AppOptions {
            waker: Some(Arc::new(move || {
                wakes.fetch_add(1, Ordering::SeqCst);
            })),
            kinds: None,
            offline,
        };
        let services =
            Services { provider: self.provider.clone(), validator: Arc::new(FakeValidator), store: self.store.clone() };
        AppCore::start_with_services(self.project.clone(), options, services).unwrap()
    }

    fn state(&self) -> State {
        State::load(&self.project.state_path()).unwrap()
    }

    /// Put `stars` (day → count) for `set` into the provider's local progress cache.
    fn cache(&self, set: u32, stars: &[(u32, u8)], at: DateTime<Utc>) {
        let p = SetProgress { set, stars: stars.iter().copied().collect(), user: None };
        self.provider.cache.lock().unwrap().insert(set, (p, at));
    }

    /// Pretend today's "new challenges" check already ran (isolates the other progress tests).
    fn checked_on(&self, date: Option<chrono::NaiveDate>) {
        let mut st = self.state();
        st.last_new_challenge_check = date;
        st.save(&self.project.state_path()).unwrap();
    }

    fn fetches(&self) -> (usize, usize) {
        (self.provider.progress_calls.load(Ordering::SeqCst), self.provider.refresh_calls.load(Ordering::SeqCst))
    }
}

fn today() -> chrono::NaiveDate {
    chrono::Local::now().date_naive()
}

fn tree_set(app: &AppCore, set: u32) -> TreeSet {
    app.tree().sets.into_iter().find(|s| s.set == set).unwrap()
}

fn day(d: u32) -> PuzzleId {
    PuzzleId::aoc(YEAR, d)
}

fn sol() -> SolutionId {
    SolutionId(SOL.into())
}

fn sample_key(i: usize) -> RunKey {
    RunKey { solution: sol(), input: InputKindKey::Sample(i) }
}

fn real_key() -> RunKey {
    RunKey { solution: sol(), input: InputKindKey::Real }
}

/// Poll `drain_events` until `done` holds; returns every event seen. Panics after `secs`.
fn wait(app: &AppCore, secs: u64, mut done: impl FnMut(&AppCore, &[Event]) -> bool) -> Vec<Event> {
    let deadline = Instant::now() + Duration::from_secs(secs);
    let mut seen = Vec::new();
    loop {
        seen.extend(app.drain_events());
        if done(app, &seen) {
            return seen;
        }
        if Instant::now() > deadline {
            panic!("timed out; events: {seen:#?}");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// `(verdict, answer, started_at)` of a finished run.
type Done = (Option<Verdict>, Option<String>, DateTime<Utc>);

fn finished(app: &AppCore, part: &PartRef, key: &RunKey) -> Option<Done> {
    app.with_session(&part.puzzle, |s| {
        s.run(part.part, key)
            .filter(|r| !r.running && r.outcome.is_some())
            .map(|r| (r.verdict.clone(), r.outcome.as_ref().and_then(|o| o.answer.clone()), r.started_at))
    })
    .flatten()
}

fn wait_finished(app: &AppCore, part: &PartRef, key: &RunKey) -> Done {
    let mut out = None;
    wait(app, 20, |a, _| {
        out = finished(a, part, key);
        out.is_some()
    });
    out.unwrap()
}

fn has_run(app: &AppCore, part: &PartRef, key: &RunKey) -> bool {
    app.with_session(&part.puzzle, |s| s.run(part.part, key).is_some()).unwrap_or(false)
}

// ------------------------------------------------------------------ tests

#[test]
fn tree_lists_all_days_parts_and_solutions() {
    let fx = Fixture::new(true);
    let app = fx.start();
    let tree = app.tree();
    assert_eq!(tree.sets.len(), 1);
    let set = &tree.sets[0];
    assert_eq!((set.set, set.label.as_str()), (YEAR, "2025"));
    assert_eq!(set.puzzles.len(), 12);
    let locked: Vec<u32> = set.puzzles.iter().filter(|p| p.locked).map(|p| p.id.puzzle).collect();
    assert_eq!(locked, (4..=12).collect::<Vec<_>>());
    let d1 = &set.puzzles[0];
    assert_eq!(d1.parts.len(), 2);
    assert_eq!(d1.parts[0].solutions.len(), 1);
    assert_eq!(d1.parts[0].solutions[0].name, "fake");
    assert_eq!(d1.parts[0].solutions[0].language.as_deref(), Some("rust"));
    assert!(d1.parts[0].solutions[0].sample_verdict.is_none());
    let d2 = &set.puzzles[1];
    assert!(!d2.locked);
    assert_eq!(d2.parts.len(), 2, "unlocked days show their parts even without solutions");
    assert!(d2.parts.iter().all(|p| p.solutions.is_empty() && !p.solved));
    assert_eq!(app.provider_labels().puzzle, "Day");
    assert_eq!(app.parts_per_puzzle(), 2);
}

#[test]
fn eager_run_prefers_first_unsolved_part_without_description() {
    // Regression (found in the GUI): offline / logged out there is no description, so every part
    // counts as visible. The eager run must still pick part 1 (unsolved) over part 2.
    let fx = Fixture::new(false);
    write(
        &fx.project.puzzles_dir().join("aoc/2025/01/samples.toml"),
        "[[part1]]\ninput = \"1 2 3\\n\"\nexpected = \"6\"\nsource = \"user\"\n\n\
         [[part2]]\ninput = \"1 2 3\\n\"\nsource = \"user\"\n",
    );
    let app = fx.start_opts(true);
    app.send(Command::Open(day(1)));
    let (verdict, answer, _) = wait_finished(&app, &day(1).part(1), &sample_key(0));
    assert_eq!((verdict, answer.as_deref()), (Some(Verdict::Pass), Some("6")));
    app.with_session(&day(1), |s| assert!(s.run(2, &sample_key(0)).is_none(), "part 2 must not run eagerly")).unwrap();
}

#[test]
fn open_runs_samples_eagerly_and_passes() {
    let fx = Fixture::new(true);
    let app = fx.start();
    app.send(Command::Open(day(1)));
    let p1 = day(1).part(1);
    let (verdict, answer, _) = wait_finished(&app, &p1, &sample_key(0));
    assert_eq!(verdict, Some(Verdict::Pass));
    assert_eq!(answer.as_deref(), Some("6"));
    assert!(fx.wakes.load(Ordering::SeqCst) > 0, "waker called");
    assert_eq!(app.open_sessions(), vec![day(1)]);

    app.with_session(&day(1), |s| {
        assert_eq!(s.description.as_ref().unwrap().title, "Fake Day 1");
        assert_eq!(s.selected.get(&1), Some(&sol()));
        assert_eq!(s.samples.for_part(1).len(), 1);
        assert!(!s.has_real_input);
        let r = s.run(1, &sample_key(0)).unwrap();
        assert_eq!(r.timeline.len(), 3, "one frame per input number");
        assert!(r.log.contains(&LogLine::Stdout("plain output line".into())), "{:?}", r.log);
        assert!(r.log.contains(&LogLine::Stderr("fake stderr line".into())), "{:?}", r.log);
        assert!(r.log.iter().any(|l| matches!(l, LogLine::Log { msg, .. } if msg.contains("3 numbers"))));
        assert!(s.run(1, &real_key()).is_none(), "real input is never run implicitly");
        assert!(s.run(2, &sample_key(0)).is_none(), "part 2 isn't visible yet");
    })
    .unwrap();

    let text = |scene: &Scene| scene.state_as::<adv_viz::primitives::TextState>("acc").map(|t| t.text().to_string());
    assert_eq!(app.with_scene(&p1, &sample_key(0), Some(0), text).flatten().as_deref(), Some("1"));
    assert_eq!(app.with_scene(&p1, &sample_key(0), Some(1), text).flatten().as_deref(), Some("3"));
    assert_eq!(app.with_scene(&p1, &sample_key(0), None, text).flatten().as_deref(), Some("6"));
    assert!(app.scene_for(&p1, &sample_key(0), Some(2)).is_some());
    assert!(app.scene_for(&p1, &sample_key(0), Some(99)).is_none());

    // Tree badge and title.
    wait(&app, 10, |a, _| {
        let t = a.tree();
        let d1 = &t.sets[0].puzzles[0];
        d1.title.as_deref() == Some("Fake Day 1") && d1.parts[0].solutions[0].sample_verdict == Some(Verdict::Pass)
    });
    // open_tabs persisted.
    wait(&app, 10, |_, _| fx.state().open_tabs == vec![day(1)]);
    drop(app);

    // Restored on the next start.
    let app = fx.start();
    assert_eq!(app.open_sessions(), vec![day(1)]);
    wait_finished(&app, &p1, &sample_key(0));
}

#[test]
fn run_events_are_reported() {
    let fx = Fixture::new(true);
    let app = fx.start();
    app.send(Command::Open(day(1)));
    let p1 = day(1).part(1);
    let events = wait(&app, 20, |_, evs| {
        evs.iter().any(|e| matches!(e, Event::Run { event: adv_core::run::RunEvent::Finished(_), .. }))
    });
    let lifecycle: Vec<String> = events
        .iter()
        .filter_map(|e| match e {
            Event::Run { part, key, event } if part == &p1 && key == &sample_key(0) => {
                Some(format!("{event:?}").split(['(', ' ', '{']).next().unwrap().to_string())
            }
            _ => None,
        })
        .collect();
    assert_eq!(lifecycle, ["Started", "Spawned", "Finished"], "output lines are coalesced");
    assert!(events.iter().any(|e| matches!(e, Event::SessionChanged(id) if id == &day(1))));
}

#[test]
fn watcher_reruns_samples_after_source_change() {
    let fx = Fixture::new(true);
    let app = fx.start();
    app.send(Command::Open(day(1)));
    let p1 = day(1).part(1);
    let (_, _, first) = wait_finished(&app, &p1, &sample_key(0));
    // Give the watcher a moment to be armed, then edit the source.
    std::thread::sleep(Duration::from_millis(300));
    write(&fx.root.join(SOL).join("main.txt"), "v2\n");
    let mut rerun = None;
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut touched = Instant::now();
    wait(&app, 12, |a, _| {
        // Some file systems coalesce early events; touch again every 2 s until we see a re-run.
        if Instant::now() < deadline && touched.elapsed() > Duration::from_secs(2) {
            write(&fx.root.join(SOL).join("main.txt"), &format!("{:?}\n", Instant::now()));
            touched = Instant::now();
        }
        rerun = finished(a, &p1, &sample_key(0)).filter(|(_, _, at)| *at > first);
        rerun.is_some()
    });
    assert_eq!(rerun.unwrap().0, Some(Verdict::Pass));
    assert!(!has_run(&app, &p1, &real_key()), "watcher never runs the real input");
}

#[test]
fn real_run_only_when_commanded() {
    let fx = Fixture::new(true);
    let app = fx.start();
    app.send(Command::Open(day(1)));
    let p1 = day(1).part(1);
    wait_finished(&app, &p1, &sample_key(0));
    assert!(!has_run(&app, &p1, &real_key()));
    app.send(Command::RunReal { part: p1.clone(), solution: None });
    let (verdict, answer, _) = wait_finished(&app, &p1, &real_key());
    assert_eq!(answer.as_deref(), Some("60"));
    assert_eq!(verdict, Some(Verdict::Unknown));
    app.with_session(&day(1), |s| {
        assert!(s.has_real_input);
        assert!(s.input_shape.is_some());
    });
    assert!(fx.project.cache_dir().join("aoc/2025/01/input.txt").is_file());
}

#[test]
fn submit_correct_advances_state() {
    let fx = Fixture::new(true);
    fx.provider.script.lock().unwrap().push_back(SubmitOutcome::Correct);
    let app = fx.start();
    app.send(Command::Open(day(1)));
    let p1 = day(1).part(1);
    wait_finished(&app, &p1, &sample_key(0));
    app.send(Command::Submit { part: p1.clone(), answer: "60".into() });
    wait(&app, 10, |_, evs| evs.iter().any(|e| matches!(e, Event::Submitted { outcome: SubmitOutcome::Correct, .. })));
    // Description refreshed (part 2 appears), tree shows the star.
    wait(&app, 10, |a, _| {
        let visible = a.with_session(&day(1), |s| s.visible_parts()).unwrap_or(0);
        let t = a.tree();
        visible == 2 && t.sets[0].puzzles[0].parts[0].solved && t.sets[0].puzzles[0].stars == Some(1)
    });
    wait(&app, 10, |_, _| fx.state().is_solved(&p1));
    let st = fx.state();
    assert_eq!(st.solved.get(&p1.to_string()).map(String::as_str), Some("60"));
    assert_eq!(st.submissions[&p1.to_string()][0].result, SubmissionResult::Correct);
    // Re-submitting an accepted answer is not sent.
    app.send(Command::Submit { part: p1.clone(), answer: "60".into() });
    wait(&app, 10, |_, evs| evs.iter().any(|e| matches!(e, Event::Notice(m) if m.contains("already accepted"))));
    assert_eq!(fx.provider.submitted.lock().unwrap().len(), 1);
}

#[test]
fn submit_refuses_known_wrong_answers() {
    let fx = Fixture::new(true);
    fx.provider
        .script
        .lock()
        .unwrap()
        .push_back(SubmitOutcome::Wrong { hint: Some(Hint::TooLow), wait: Some(Duration::from_secs(60)) });
    let app = fx.start();
    let p1 = day(1).part(1);
    app.send(Command::Submit { part: p1.clone(), answer: "5".into() });
    wait(&app, 10, |_, evs| evs.iter().any(|e| matches!(e, Event::Submitted { .. })));
    app.send(Command::Submit { part: p1.clone(), answer: "3".into() });
    let evs = wait(&app, 10, |_, evs| evs.iter().any(|e| matches!(e, Event::Error(_))));
    let msg = evs.iter().find_map(|e| if let Event::Error(m) = e { Some(m.clone()) } else { None }).unwrap();
    assert!(msg.contains("too low"), "{msg}");
    app.send(Command::Submit { part: p1.clone(), answer: "5".into() });
    wait(&app, 10, |_, evs| evs.iter().any(|e| matches!(e, Event::Error(m) if m.contains("already rejected"))));
    assert_eq!(fx.provider.submitted.lock().unwrap().len(), 1, "refused answers are not sent");
    wait(&app, 10, |_, _| fx.state().submissions.get(&p1.to_string()).is_some_and(|v| v.len() == 1));
    assert_eq!(fx.state().submissions[&p1.to_string()][0].result, SubmissionResult::TooLow);
}

#[test]
fn submit_rate_limited_is_recorded() {
    let fx = Fixture::new(true);
    fx.provider.script.lock().unwrap().push_back(SubmitOutcome::RateLimited { wait: Some(Duration::from_secs(30)) });
    let app = fx.start();
    let p1 = day(1).part(1);
    app.send(Command::Submit { part: p1.clone(), answer: "61".into() });
    let evs = wait(&app, 10, |_, evs| evs.iter().any(|e| matches!(e, Event::Submitted { .. })));
    assert!(evs.iter().any(|e| matches!(e,
        Event::Submitted { outcome: SubmitOutcome::RateLimited { wait: Some(w) }, answer, .. }
            if *w == Duration::from_secs(30) && answer == "61")));
    wait(&app, 10, |_, _| fx.state().submissions.contains_key(&p1.to_string()));
    let st = fx.state();
    assert_eq!(st.submissions[&p1.to_string()][0].result, SubmissionResult::RateLimited);
    assert!(!st.is_solved(&p1));
}

fn user_samples(fx: &Fixture) -> SampleSet {
    SampleSet::load(&fx.project.puzzles_dir().join("aoc/2025/01/samples.toml")).unwrap()
}

fn merged_len(app: &AppCore) -> usize {
    app.with_session(&day(1), |s| s.samples.samples.len()).unwrap_or(0)
}

fn badge(app: &AppCore) -> Option<Verdict> {
    app.tree().sets[0].puzzles[0].parts[0].solutions[0].sample_verdict.clone()
}

/// `(verdict, answer, started_at, stale)` of a finished run.
type Rec = (Option<Verdict>, Option<String>, DateTime<Utc>, bool);

fn rec(app: &AppCore, part: u8, i: usize) -> Option<Rec> {
    app.with_session(&day(1), |s| {
        s.run(part, &sample_key(i))
            .filter(|r| !r.running)
            .map(|r| (r.verdict.clone(), r.outcome.as_ref().and_then(|o| o.answer.clone()), r.started_at, r.stale))
    })
    .flatten()
}

#[test]
fn set_sample_adds_without_running_and_keeps_fetched() {
    let fx = Fixture::new(true);
    let app = fx.start();
    app.send(Command::Open(day(1)));
    let p1 = day(1).part(1);
    let (_, _, started) = wait_finished(&app, &p1, &sample_key(0));
    let extra = Sample::new("5\n5\n", SampleSource::User).with(1, "10");
    app.send(Command::SetSample { puzzle: day(1), index: None, sample: extra });
    wait(&app, 10, |a, _| merged_len(a) == 2);
    std::thread::sleep(Duration::from_millis(300));
    assert!(!has_run(&app, &p1, &sample_key(1)), "adding a sample does not run it");
    assert_eq!(rec(&app, 1, 0).unwrap().2, started, "nothing re-ran");
    app.with_session(&day(1), |s| {
        assert_eq!(s.samples.for_part(1).iter().map(|p| p.index).collect::<Vec<_>>(), vec![0, 1]);
        assert_eq!(s.samples.for_part(2).len(), 1, "the addition is a part 1 sample only");
    })
    .unwrap();
    let user = user_samples(&fx);
    assert_eq!(user.samples.len(), 1, "only the addition is stored, the fetched sample is not copied");
    assert_eq!(user.samples[0].expected_for(1), Some("10"));
    assert!(user.hidden.is_empty());
    // Running it explicitly works on the merged index.
    app.send(Command::RunSample { part: p1.clone(), solution: None, sample: Some(1) });
    assert_eq!(wait_finished(&app, &p1, &sample_key(1)).0, Some(Verdict::Pass));
}

#[test]
fn editing_expected_rejudges_and_editing_input_marks_stale() {
    let fx = Fixture::new(true);
    let app = fx.start();
    app.send(Command::Open(day(1)));
    let p1 = day(1).part(1);
    let (verdict, _, started) = wait_finished(&app, &p1, &sample_key(0));
    assert_eq!(verdict, Some(Verdict::Pass));
    wait(&app, 10, |a, _| badge(a) == Some(Verdict::Pass));

    // Only the answer changes: judged again, not re-run.
    let edited = Sample::new("1\n2\n3\n", SampleSource::User).with(1, "7").with(2, "3");
    app.send(Command::SetSample { puzzle: day(1), index: Some(0), sample: edited });
    wait(&app, 10, |a, _| rec(a, 1, 0).is_some_and(|r| matches!(r.0, Some(Verdict::Fail { .. }))));
    let (_, answer, at, stale) = rec(&app, 1, 0).unwrap();
    assert_eq!((answer.as_deref(), at, stale), (Some("6"), started, false));
    wait(&app, 10, |a, _| matches!(badge(a), Some(Verdict::Fail { .. })));
    let user = user_samples(&fx);
    assert_eq!(user.samples.len(), 1);
    assert!(user.samples[0].replaces.is_some(), "an edited copy of the fetched sample");
    assert_eq!(user.hidden.len(), 2, "the fetched original is hidden for both parts");
    assert_eq!(merged_len(&app), 1, "the copy takes the original's place");

    // The input changes: the result is kept but stale.
    let edited = Sample::new("1\n2\n4\n", SampleSource::User).with(1, "7").with(2, "4");
    app.send(Command::SetSample { puzzle: day(1), index: Some(0), sample: edited });
    wait(&app, 10, |a, _| rec(a, 1, 0).is_some_and(|r| r.3));
    let (verdict, answer, at, _) = rec(&app, 1, 0).unwrap();
    assert_eq!((answer.as_deref(), at), (Some("6"), started));
    assert!(matches!(verdict, Some(Verdict::Fail { .. })));
    assert_eq!(user_samples(&fx).samples.len(), 1, "the copy is edited in place");

    // A new run clears the mark.
    app.send(Command::RunSample { part: p1.clone(), solution: None, sample: Some(0) });
    wait(&app, 20, |a, _| rec(a, 1, 0).is_some_and(|r| r.2 != started));
    let (verdict, answer, _, stale) = rec(&app, 1, 0).unwrap();
    assert_eq!((verdict, answer.as_deref(), stale), (Some(Verdict::Pass), Some("7"), false));
}

#[test]
fn removing_samples_shifts_results_and_reset_restores() {
    let fx = Fixture::new(true);
    write(
        &fx.project.puzzles_dir().join("aoc/2025/01/samples.toml"),
        "[[sample]]\ninput = \"5\\n5\\n\"\nsource = \"user\"\nexpected = { \"1\" = \"10\" }\n\n\
         [[sample]]\ninput = \"1\\n1\\n\"\nsource = \"user\"\nexpected = { \"1\" = \"2\" }\n",
    );
    let app = fx.start();
    app.send(Command::Open(day(1)));
    let p1 = day(1).part(1);
    for i in 0..3 {
        wait_finished(&app, &p1, &sample_key(i));
    }
    wait(&app, 10, |a, _| merged_len(a) == 3);
    let started = rec(&app, 1, 2).unwrap().2;

    // Removing a user sample deletes it; the later result moves down.
    app.send(Command::RemoveSample { part: p1.clone(), index: 1 });
    wait(&app, 10, |a, _| merged_len(a) == 2);
    wait(&app, 10, |a, _| !has_run(a, &p1, &sample_key(2)));
    let (verdict, answer, at, _) = rec(&app, 1, 1).unwrap();
    assert_eq!((verdict, answer.as_deref(), at), (Some(Verdict::Pass), Some("2"), started));
    assert_eq!(user_samples(&fx).samples.len(), 1);

    // Removing the fetched sample from part 1 hides it there; it stays a part 2 sample.
    app.send(Command::RemoveSample { part: p1.clone(), index: 0 });
    wait(&app, 10, |a, _| !has_run(a, &p1, &sample_key(0)));
    app.with_session(&day(1), |s| {
        assert_eq!(s.samples.for_part(1).iter().map(|p| p.index).collect::<Vec<_>>(), vec![1]);
        assert_eq!(s.samples.for_part(2).iter().map(|p| p.index).collect::<Vec<_>>(), vec![0]);
    })
    .unwrap();
    assert!(has_run(&app, &p1, &sample_key(1)), "the other result stays");
    assert_eq!(user_samples(&fx).hidden.len(), 1);

    // Reset: the fetched sample is back, the addition stays.
    app.send(Command::ResetSamples(day(1)));
    wait(&app, 10, |a, _| a.with_session(&day(1), |s| s.samples.for_part(1).len() == 2).unwrap_or(false));
    let user = user_samples(&fx);
    assert!(user.hidden.is_empty());
    assert_eq!(user.samples.len(), 1);
    assert!(!has_run(&app, &p1, &sample_key(0)), "reset does not run anything");
}

#[test]
fn refetch_keeps_user_additions_and_results() {
    let fx = Fixture::new(true);
    let app = fx.start();
    app.send(Command::Open(day(1)));
    let p1 = day(1).part(1);
    wait_finished(&app, &p1, &sample_key(0));
    app.send(Command::SetSample {
        puzzle: day(1),
        index: None,
        sample: Sample::new("4\n", SampleSource::User).with(1, "4"),
    });
    wait(&app, 10, |a, _| merged_len(a) == 2);
    app.send(Command::RunSample { part: p1.clone(), solution: None, sample: Some(1) });
    let (_, _, started) = wait_finished(&app, &p1, &sample_key(1));

    // A better extractor finds a second sample (before the user's).
    let mut better = fetched_samples();
    better.samples.push(Sample::new("2\n2\n", SampleSource::Extracted).with(1, "4"));
    *fx.provider.samples.lock().unwrap() = better;
    app.send(Command::Fetch(day(1)));
    wait(&app, 10, |a, _| merged_len(a) == 3);
    app.with_session(&day(1), |s| {
        let inputs: Vec<&str> = s.samples.samples.iter().map(|x| x.input.as_str()).collect();
        assert_eq!(inputs, vec!["1\n2\n3\n", "2\n2\n", "4\n"]);
    })
    .unwrap();
    assert_eq!(user_samples(&fx).samples.len(), 1);
    // The user sample's result followed it to its new index.
    wait(&app, 10, |a, _| rec(a, 1, 2).is_some());
    let (_, answer, at, _) = rec(&app, 1, 2).unwrap();
    assert_eq!((answer.as_deref(), at), (Some("4"), started));
    assert!(!has_run(&app, &p1, &sample_key(1)), "the new fetched sample has not run");
}

#[test]
fn scaffold_creates_solution_and_tree_updates() {
    let fx = Fixture::new(true);
    write(
        &fx.root.join("templates/fake/adv.toml.tmpl"),
        &format!(
            "name = \"{{{{name}}}}\"\n[run]\ncommand = ['{FAKE}']\n[[solves]]\nyear = {{{{year}}}}\nday = {{{{day}}}}\nparts = {{{{parts}}}}\n"
        ),
    );
    write(&fx.root.join("templates/fake/notes.txt"), "hello\n");
    let app = fx.start();
    assert_eq!(app.templates(), vec!["fake".to_string()]);
    app.send(Command::Scaffold(ScaffoldRequest {
        template: "fake".into(),
        name: "scaf".into(),
        event: "aoc".into(),
        year: YEAR,
        day: 2,
        parts: vec![1],
        dest: None,
        parse_hint: None,
    }));
    let evs = wait(&app, 10, |_, evs| evs.iter().any(|e| matches!(e, Event::Scaffolded { .. } | Event::Error(_))));
    let dir = evs.iter().find_map(|e| if let Event::Scaffolded { dir } = e { Some(dir.clone()) } else { None });
    let dir = dir.unwrap_or_else(|| panic!("{evs:?}"));
    assert!(dir.join("adv.toml").is_file());
    assert!(dir.ends_with("solutions/scaf"));
    wait(&app, 10, |a, _| {
        let t = a.tree();
        t.sets[0].puzzles[1].parts[0].solutions.iter().any(|s| s.name == "scaf")
    });
    let d = app.new_solution_defaults();
    assert_eq!(d.template.as_deref(), Some("fake"));
    assert_eq!(d.parent.as_deref(), dir.parent());
}

/// Solutions created outside the solution roots, or added with "open folder", are remembered
/// and discovered; the parent folder used last becomes the next default.
#[test]
fn created_and_added_solutions_are_remembered() {
    let fx = Fixture::new(true);
    write(
        &fx.root.join("templates/fake/adv.toml.tmpl"),
        &format!(
            "name = \"{{{{name}}}}\"\n[run]\ncommand = ['{FAKE}']\n[[solves]]\nyear = {{{{year}}}}\nday = {{{{day}}}}\nparts = {{{{parts}}}}\n"
        ),
    );
    let elsewhere = fx.root.join("elsewhere");
    let has = |a: &AppCore, day_index: usize, name: &str| {
        a.tree().sets[0].puzzles[day_index].parts[0].solutions.iter().any(|s| s.name == name)
    };
    {
        let app = fx.start();
        app.send(Command::Scaffold(ScaffoldRequest {
            template: "fake".into(),
            name: "away".into(),
            event: "aoc".into(),
            year: YEAR,
            day: 2,
            parts: vec![1],
            dest: Some(elsewhere.join("away")),
            parse_hint: None,
        }));
        wait(&app, 10, |a, _| has(a, 1, "away"));
        assert_eq!(app.new_solution_defaults().parent, Some(elsewhere.clone()));

        // One folder holding two solutions, and a folder that is itself a solution.
        write(&fx.root.join("other/a/adv.toml"), &manifest("other-a", 3, "[1]", ""));
        write(&fx.root.join("other/b/adv.toml"), &manifest("other-b", 3, "[1]", ""));
        write(&fx.root.join("single/adv.toml"), &manifest("single", 4, "[1]", ""));
        app.send(Command::AddSolutions(fx.root.join("other")));
        app.send(Command::AddSolutions(fx.root.join("single")));
        app.send(Command::AddSolutions(fx.root.join("empty-folder")));
        let evs = wait(&app, 10, |a, evs| {
            has(a, 2, "other-a")
                && has(a, 2, "other-b")
                && has(a, 3, "single")
                && evs.iter().any(|e| matches!(e, Event::NoSolutionsFound(d) if d.ends_with("empty-folder")))
        });
        assert!(evs.iter().any(|e| matches!(e, Event::Notice(m) if m.contains("added 2 solutions"))), "{evs:?}");
    }
    // Remembered across restarts (the state file).
    let app = fx.start();
    assert!(has(&app, 1, "away") && has(&app, 2, "other-a") && has(&app, 3, "single"));
    assert_eq!(app.new_solution_defaults().template.as_deref(), Some("fake"));
}

/// A solution directory added to the configuration by the UI is picked up on `ReloadConfig`;
/// `ForgetSolution` drops a remembered one.
#[test]
fn reload_config_and_forget() {
    let fx = Fixture::new(true);
    let has = |a: &AppCore, day_index: usize, name: &str| {
        a.tree().sets[0].puzzles[day_index].parts[0].solutions.iter().any(|s| s.name == name)
    };
    write(&fx.root.join("more/x/adv.toml"), &manifest("in-more", 3, "[1]", ""));
    write(&fx.root.join("lone/adv.toml"), &manifest("lone", 4, "[1]", ""));
    let app = fx.start();
    assert!(!has(&app, 2, "in-more"));
    let mut p = app.project();
    assert!(p.add_solution_root(&fx.root.join("more"), adv_core::config::ConfigLevel::Local).unwrap());
    app.send(Command::ReloadConfig);
    wait(&app, 10, |a, _| has(a, 2, "in-more"));
    assert_eq!(app.project().solution_roots().len(), 2);

    app.send(Command::AddSolutions(fx.root.join("lone")));
    wait(&app, 10, |a, _| has(a, 3, "lone"));
    app.send(Command::ForgetSolution(fx.root.join("lone")));
    wait(&app, 10, |a, _| !has(a, 3, "lone"));
    app.send(Command::ForgetSolution(fx.root.join("lone")));
    wait(&app, 10, |_, evs| evs.iter().any(|e| matches!(e, Event::Error(m) if m.contains("not a remembered"))));

    // A broken configuration is reported and the previous one stays in effect.
    std::fs::write(fx.root.join(".adv/config.toml"), "solution_roots = 3").unwrap();
    app.send(Command::ReloadConfig);
    wait(&app, 10, |_, evs| evs.iter().any(|e| matches!(e, Event::Error(m) if m.contains("not reloaded"))));
    assert!(has(&app, 2, "in-more"));
}

#[test]
fn auth_required_once_then_login() {
    let fx = Fixture::new(false);
    let app = fx.start();
    app.send(Command::Open(day(1)));
    app.send(Command::Open(day(2)));
    wait(&app, 10, |a, _| {
        a.with_session(&day(2), |s| s.last_error.is_some()).unwrap_or(false)
            && a.with_session(&day(1), |s| s.last_error.is_some()).unwrap_or(false)
    });
    std::thread::sleep(Duration::from_millis(100));
    app.drain_events();
    // A further failure in the same occurrence does not repeat AuthRequired.
    app.send(Command::Fetch(day(1)));
    std::thread::sleep(Duration::from_millis(300));
    let later = app.drain_events();
    assert!(!later.iter().any(|e| matches!(e, Event::AuthRequired)), "{later:?}");

    app.send(Command::Login { token: "bad".into() });
    wait(&app, 10, |_, evs| evs.iter().any(|e| matches!(e, Event::Error(m) if m.contains("login failed"))));
    app.send(Command::Login { token: "good".into() });
    wait(&app, 10, |_, evs| evs.iter().any(|e| matches!(e, Event::LoggedIn { user: Some(u) } if u == "tester")));
    assert_eq!(fx.store.token.lock().unwrap().as_deref(), Some("good"));
    // Descriptions of open sessions are loaded after the login.
    wait(&app, 10, |a, _| a.with_session(&day(1), |s| s.description.is_some()).unwrap_or(false));
}

#[test]
fn auth_required_emitted_exactly_once() {
    let fx = Fixture::new(false);
    let app = fx.start();
    app.send(Command::Open(day(1)));
    app.send(Command::Open(day(2)));
    app.send(Command::Open(day(3)));
    let evs = wait(&app, 10, |a, _| {
        [1, 2, 3].iter().all(|d| a.with_session(&day(*d), |s| s.last_error.is_some()).unwrap_or(false))
    });
    std::thread::sleep(Duration::from_millis(200));
    let all: Vec<Event> = evs.into_iter().chain(app.drain_events()).collect();
    assert_eq!(all.iter().filter(|e| matches!(e, Event::AuthRequired)).count(), 1, "{all:?}");
}

#[test]
fn auth_required_with_real_provider_and_no_token() {
    let fx = Fixture::new(false);
    let aoc =
        adv_provider::aoc::AocProvider::new(fx.project.config.aoc.clone(), fx.project.cache_dir(), Arc::new(|| None));
    let services = Services { provider: Arc::new(aoc), validator: Arc::new(FakeValidator), store: fx.store.clone() };
    let app = AppCore::start_with_services(fx.project.clone(), AppOptions::default(), services).unwrap();
    // A past, unlocked puzzle with nothing cached: the provider fails before any request.
    app.send(Command::Open(PuzzleId::aoc(2024, 1)));
    wait(&app, 10, |_, evs| evs.iter().any(|e| matches!(e, Event::AuthRequired)));
}

#[test]
fn offline_makes_no_provider_calls() {
    let fx = Fixture::new(true);
    let app = fx.start_opts(true);
    app.send(Command::Open(day(1)));
    wait(&app, 10, |_, evs| evs.iter().any(|e| matches!(e, Event::Notice(m) if m.contains("no samples"))));
    app.send(Command::RunReal { part: day(1).part(1), solution: None });
    wait(&app, 10, |_, evs| evs.iter().any(|e| matches!(e, Event::Error(m) if m.contains("offline"))));
    app.select_set(YEAR);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(fx.provider.calls.load(Ordering::SeqCst), 0);
}

#[test]
fn pick_solution_and_cancel() {
    let fx = Fixture::new(true);
    let slow = "solutions/2025/day01/slow";
    write(&fx.root.join(slow).join("adv.toml"), &manifest("slow", 1, "[1]", ", 'sleep=30000'"));
    let app = fx.start();
    app.send(Command::Open(day(1)));
    let p1 = day(1).part(1);
    // "fake" sorts first, so it is the default.
    wait_finished(&app, &p1, &sample_key(0));
    let slow_key = RunKey { solution: SolutionId(slow.into()), input: InputKindKey::Sample(0) };
    app.send(Command::PickSolution { part: p1.clone(), solution: SolutionId(slow.into()) });
    wait(&app, 10, |a, _| a.with_session(&day(1), |s| s.run(1, &slow_key).is_some_and(|r| r.running)).unwrap_or(false));
    wait(&app, 10, |_, _| fx.state().last_solution_for(&p1) == Some(&SolutionId(slow.into())));
    std::thread::sleep(Duration::from_millis(300));
    app.send(Command::Cancel { part: p1.clone() });
    let started = Instant::now();
    wait(&app, 10, |a, _| {
        a.with_session(&day(1), |s| {
            s.run(1, &slow_key).is_some_and(|r| {
                matches!(r.outcome.as_ref().map(|o| &o.status), Some(adv_core::run::RunStatus::Cancelled))
            })
        })
        .unwrap_or(false)
    });
    assert!(started.elapsed() < Duration::from_secs(10));
    app.send(Command::Close(day(1)));
    wait(&app, 10, |a, _| a.open_sessions().is_empty());
}

// ------------------------------------------------------------------ progress cache & fetching

#[test]
fn cached_sets_are_known_immediately_without_fetching() {
    let fx = Fixture::new(true);
    let at: DateTime<Utc> = "2026-11-01T12:00:00Z".parse().unwrap();
    fx.cache(YEAR, &[(1, 2), (2, 0)], at);
    fx.checked_on(Some(today()));
    for offline in [false, true] {
        let app = fx.start_opts(offline);
        let set = tree_set(&app, YEAR);
        assert_eq!(set.progress, ProgressStatus::Known);
        assert_eq!(set.fetched_at, Some(at));
        assert_eq!(set.puzzles[0].stars, Some(2));
        assert_eq!(set.puzzles[1].stars, Some(0), "known zero");
        assert_eq!(set.puzzles[2].stars, Some(0));
        assert!(set.puzzles[0].parts.iter().all(|p| p.solved), "stars mark parts solved");
        app.select_set(YEAR);
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(tree_set(&app, YEAR).progress, ProgressStatus::Known);
    }
    assert_eq!(fx.fetches(), (0, 0), "cached data is enough");
    assert_eq!(fx.provider.calls.load(Ordering::SeqCst), 0);
}

#[test]
fn uncached_sets_are_fetched_in_background_newest_first_one_at_a_time() {
    let fx = Fixture::new(true);
    *fx.provider.sets.lock().unwrap() = vec![2023, 2024, YEAR];
    *fx.provider.progress_delay.lock().unwrap() = Duration::from_millis(150);
    fx.checked_on(Some(today()));
    let app = fx.start();
    // Observe every status per set while the fetches run.
    let mut seen: HashMap<u32, Vec<ProgressStatus>> = HashMap::new();
    let events = wait(&app, 20, |a, _| {
        let t = a.tree();
        let loading = t.sets.iter().filter(|s| s.progress == ProgressStatus::Loading).count();
        assert!(loading <= 1, "one fetch at a time");
        for s in &t.sets {
            if s.progress != ProgressStatus::Known {
                assert!(s.puzzles.iter().all(|p| p.stars.is_none()), "no data → unknown stars, not 0");
                assert!(s.fetched_at.is_none());
            }
            let v = seen.entry(s.set).or_default();
            if v.last() != Some(&s.progress) {
                v.push(s.progress.clone());
            }
        }
        t.sets.iter().all(|s| s.progress == ProgressStatus::Known)
    });
    assert_eq!(*fx.provider.fetch_log.lock().unwrap(), vec![YEAR, 2024, 2023], "newest first");
    assert_eq!(fx.provider.max_in_flight.load(Ordering::SeqCst), 1);
    assert_eq!(fx.fetches(), (3, 0));
    // The oldest set waited (Unknown) while newer ones loaded, then went through Loading.
    assert_eq!(seen[&2023], vec![ProgressStatus::Unknown, ProgressStatus::Loading, ProgressStatus::Known]);
    for set in [2024, YEAR] {
        let v = &seen[&set];
        assert!(v.ends_with(&[ProgressStatus::Loading, ProgressStatus::Known]), "{set}: {v:?}");
    }
    assert!(events.iter().filter(|e| matches!(e, Event::TreeChanged)).count() >= 6, "TreeChanged per transition");
    let set = tree_set(&app, 2023);
    assert!(set.fetched_at.is_some());
    assert_eq!(set.puzzles[0].stars, Some(0));
    // Fetched sets aren't fetched again by select_set.
    app.select_set(2023);
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(fx.fetches(), (3, 0));
}

#[test]
fn unauthenticated_sets_stay_unknown_with_one_auth_required() {
    let fx = Fixture::new(false);
    *fx.provider.sets.lock().unwrap() = vec![2024, YEAR];
    let app = fx.start();
    wait(&app, 10, |_, evs| evs.iter().any(|e| matches!(e, Event::AuthRequired)));
    app.select_set(2024);
    app.send(Command::RefreshSet(YEAR));
    std::thread::sleep(Duration::from_millis(400));
    let later = app.drain_events();
    assert!(!later.iter().any(|e| matches!(e, Event::AuthRequired)), "{later:?}");
    for s in app.tree().sets {
        assert_eq!(s.progress, ProgressStatus::Unknown, "{}", s.set);
        assert!(s.puzzles.iter().all(|p| p.stars.is_none()));
    }
    assert_eq!(fx.provider.calls.load(Ordering::SeqCst), 0, "no provider calls without a token");
    assert_eq!(fx.state().last_new_challenge_check, None, "the daily check waits for a login");

    // After a login the missing sets and the daily check run.
    app.send(Command::Login { token: "good".into() });
    wait(&app, 10, |a, _| a.tree().sets.iter().all(|s| s.progress == ProgressStatus::Known));
    wait(&app, 10, |_, _| fx.state().last_new_challenge_check == Some(today()));
}

#[test]
fn daily_new_challenge_check_runs_once_per_local_day() {
    let fx = Fixture::new(true);
    *fx.provider.sets.lock().unwrap() = vec![2024, YEAR];
    let at: DateTime<Utc> = "2026-11-01T12:00:00Z".parse().unwrap();
    fx.cache(2024, &[(1, 2)], at);
    fx.cache(YEAR, &[(1, 1)], at);
    *fx.provider.progress_delay.lock().unwrap() = Duration::from_millis(300);
    let app = fx.start();
    // While the daily check is in flight, the cached stars and fetched_at stay visible.
    wait(&app, 10, |a, _| {
        let s = tree_set(a, YEAR);
        s.progress == ProgressStatus::Loading && s.puzzles[0].stars == Some(1) && s.fetched_at == Some(at)
    });
    wait(&app, 10, |_, _| fx.state().last_new_challenge_check == Some(today()));
    wait(&app, 10, |a, _| tree_set(a, YEAR).fetched_at.is_some_and(|t| t > at));
    assert_eq!(fx.fetches(), (0, 1), "only the newest set is force-refreshed");
    assert_eq!(*fx.provider.fetch_log.lock().unwrap(), vec![YEAR]);
    assert_eq!(tree_set(&app, 2024).fetched_at, Some(at));
    drop(app);

    // Second start on the same day: nothing is fetched.
    let app = fx.start();
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(fx.fetches(), (0, 1));
    drop(app);

    // A new day: checked again. A missing newest set is fetched once, not twice.
    fx.checked_on(Some(today() - chrono::Days::new(1)));
    fx.provider.cache.lock().unwrap().remove(&YEAR);
    let app = fx.start();
    wait(&app, 10, |_, _| fx.state().last_new_challenge_check == Some(today()));
    wait(&app, 10, |a, _| tree_set(a, YEAR).progress == ProgressStatus::Known);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(fx.fetches(), (0, 2));
}

#[test]
fn refresh_set_shows_loading_and_forces_a_fetch() {
    let fx = Fixture::new(true);
    let at: DateTime<Utc> = "2026-11-01T12:00:00Z".parse().unwrap();
    fx.cache(YEAR, &[(1, 0)], at);
    fx.checked_on(Some(today()));
    *fx.provider.progress_delay.lock().unwrap() = Duration::from_millis(300);
    fx.provider.part1_solved.store(true, Ordering::SeqCst); // solved elsewhere
    let app = fx.start();
    assert_eq!(tree_set(&app, YEAR).puzzles[0].stars, Some(0));
    app.send(Command::RefreshSet(YEAR));
    wait(&app, 10, |a, _| {
        let s = tree_set(a, YEAR);
        // Cached stars stay visible while loading.
        s.progress == ProgressStatus::Loading && s.puzzles[0].stars == Some(0) && s.fetched_at == Some(at)
    });
    wait(&app, 10, |a, _| tree_set(a, YEAR).progress == ProgressStatus::Known);
    let s = tree_set(&app, YEAR);
    assert_eq!(s.puzzles[0].stars, Some(1));
    assert!(s.fetched_at.is_some_and(|t| t > at));
    assert!(!s.puzzles[0].locked && s.puzzles[3].locked, "available puzzles re-derived");
    assert_eq!(fx.fetches(), (0, 1), "RefreshSet ignores the cache");
}

#[test]
fn failed_fetch_keeps_cached_stars() {
    let fx = Fixture::new(true);
    let at: DateTime<Utc> = "2026-11-01T12:00:00Z".parse().unwrap();
    fx.cache(YEAR, &[(1, 2)], at);
    fx.checked_on(Some(today()));
    fx.provider.fail_progress.store(true, Ordering::SeqCst);
    let app = fx.start();
    app.send(Command::RefreshSet(YEAR));
    let evs = wait(&app, 10, |a, _| matches!(tree_set(a, YEAR).progress, ProgressStatus::Failed(_)));
    let s = tree_set(&app, YEAR);
    let ProgressStatus::Failed(msg) = &s.progress else { unreachable!() };
    assert!(msg.contains("boom"), "{msg}");
    assert_eq!(s.puzzles[0].stars, Some(2));
    assert_eq!(s.fetched_at, Some(at));
    std::thread::sleep(Duration::from_millis(100));
    let evs: Vec<Event> = evs.into_iter().chain(app.drain_events()).collect();
    assert!(evs.iter().any(|e| matches!(e, Event::Error(m) if m.contains("boom"))), "{evs:?}");

    // A failure without cached data (startup fetch) stays "unknown stars".
    let fx2 = Fixture::new(true);
    fx2.checked_on(Some(today()));
    fx2.provider.fail_progress.store(true, Ordering::SeqCst);
    let app2 = fx2.start();
    let evs = wait(&app2, 10, |a, _| matches!(tree_set(a, YEAR).progress, ProgressStatus::Failed(_)));
    assert!(tree_set(&app2, YEAR).puzzles.iter().all(|p| p.stars.is_none()));
    let evs: Vec<Event> = evs.into_iter().chain(app2.drain_events()).collect();
    assert!(evs.iter().any(|e| matches!(e, Event::Error(m) if m.contains("progress"))), "{evs:?}");
}

#[test]
fn downloaded_flips_after_open_fetches_the_description() {
    let fx = Fixture::new(true);
    fx.cache(YEAR, &[], Utc::now());
    fx.checked_on(Some(today()));
    let app = fx.start();
    assert!(app.tree().sets[0].puzzles.iter().all(|p| !p.downloaded), "nothing read yet");
    app.send(Command::Open(day(2)));
    let evs = wait(&app, 10, |a, _| a.tree().sets[0].puzzles[1].downloaded);
    assert!(evs.iter().any(|e| matches!(e, Event::TreeChanged)));
    assert!(!app.tree().sets[0].puzzles[0].downloaded);
    app.send(Command::Close(day(2)));
    drop(app);
    // Known from the cache on the next start.
    let app = fx.start();
    assert!(app.tree().sets[0].puzzles[1].downloaded);
    assert!(!app.tree().sets[0].puzzles[2].downloaded);
}

// ------------------------------------------------------------------ leaderboards

fn lb_fetches(fx: &Fixture) -> Vec<String> {
    fx.provider.lb.lock().unwrap().fetches.clone()
}

fn lb_settled(app: &AppCore, set: u32) -> bool {
    let v = app.leaderboards(set);
    v.status == ProgressStatus::Known && !v.joining
}

#[test]
fn leaderboards_load_on_view_and_are_debounced() {
    let fx = Fixture::new(true);
    fx.checked_on(Some(today()));
    let app = fx.start();
    // Nothing is fetched until someone looks.
    std::thread::sleep(Duration::from_millis(100));
    assert!(lb_fetches(&fx).is_empty());
    assert_eq!(app.leaderboards(YEAR).status, ProgressStatus::Unknown);
    assert!(!app.leaderboards(YEAR).listed);

    app.send(Command::ViewLeaderboards(YEAR));
    let evs =
        wait(&app, 10, |a, _| lb_settled(a, YEAR) && a.leaderboards(YEAR).boards.iter().all(|b| b.data.is_some()));
    assert!(evs.iter().any(|e| matches!(e, Event::LeaderboardsChanged)));
    let v = app.leaderboards(YEAR);
    assert_eq!((v.me.as_deref(), v.boards.len()), (Some("7"), 1));
    assert_eq!(v.boards[0].position(&v), Some((2, 3)));
    assert_eq!(v.best_position().map(|(b, p)| (b.board.name.clone(), p)), Some(("Flock".into(), (2, 3))));
    assert!(v.next_refresh(Utc::now()).is_some(), "just fetched: inside the window");
    assert_eq!(lb_fetches(&fx), vec!["list", "1"]);

    // Looking again inside the window fetches nothing; an explicit refresh explains why.
    app.send(Command::ViewLeaderboards(YEAR));
    app.send(Command::RefreshLeaderboards(YEAR));
    let evs = wait(&app, 10, |_, e| e.iter().any(|e| matches!(e, Event::Notice(_))));
    let notice = evs.iter().find_map(|e| if let Event::Notice(m) = e { Some(m.clone()) } else { None }).unwrap();
    assert!(notice.contains("15 min"), "{notice}");
    assert_eq!(lb_fetches(&fx), vec!["list", "1"]);

    // Another year: the list is account-wide (not fetched again), the standings are per year.
    app.send(Command::ViewLeaderboards(YEAR - 1));
    wait(&app, 10, |a, _| lb_settled(a, YEAR - 1) && a.leaderboards(YEAR - 1).boards[0].data.is_some());
    assert_eq!(lb_fetches(&fx), vec!["list", "1", "1"]);
    assert_eq!(app.leaderboards(YEAR - 1).boards[0].data.as_ref().unwrap().set, YEAR - 1);

    // Past the window the next view fetches again.
    {
        let mut lb = fx.provider.lb.lock().unwrap();
        let old = Utc::now() - chrono::Duration::minutes(20);
        lb.memberships.as_mut().unwrap().1 = old;
        lb.boards.get_mut(&(YEAR, "1".to_string())).unwrap().1 = old;
    }
    drop(app);
    let app = fx.start();
    app.send(Command::ViewLeaderboards(YEAR));
    // Cached standings show at once (before the fetch lands) …
    wait(&app, 10, |a, _| a.leaderboards(YEAR).boards.first().is_some_and(|b| b.data.is_some()));
    wait(&app, 10, |a, _| lb_settled(a, YEAR) && lb_fetches(&fx).len() == 5);
    assert_eq!(lb_fetches(&fx), vec!["list", "1", "1", "list", "1"]);
}

#[test]
fn leaderboards_without_token_ask_for_login_and_offline_fetches_nothing() {
    let fx = Fixture::new(false);
    fx.checked_on(Some(today()));
    let app = fx.start();
    wait(&app, 10, |_, e| e.iter().any(|e| matches!(e, Event::AuthRequired)));
    app.send(Command::Login { token: "good".into() });
    wait(&app, 10, |_, e| e.iter().any(|e| matches!(e, Event::LoggedIn { .. })));
    *fx.store.token.lock().unwrap() = None;
    app.send(Command::ViewLeaderboards(YEAR));
    wait(&app, 10, |_, e| e.iter().any(|e| matches!(e, Event::AuthRequired)));
    assert!(lb_fetches(&fx).is_empty());
    drop(app);

    *fx.store.token.lock().unwrap() = Some("good".into());
    let app = fx.start_opts(true);
    app.send(Command::RefreshLeaderboards(YEAR));
    let evs = wait(&app, 10, |_, e| e.iter().any(|e| matches!(e, Event::Notice(_))));
    assert!(evs.iter().any(|e| matches!(e, Event::Notice(m) if m.contains("offline"))));
    app.send(Command::JoinLeaderboard { code: "2-abc".into(), set: YEAR });
    wait(&app, 10, |_, e| e.iter().filter(|e| matches!(e, Event::Notice(_))).count() >= 1);
    std::thread::sleep(Duration::from_millis(100));
    assert!(lb_fetches(&fx).is_empty());
}

#[test]
fn joining_a_leaderboard_lists_and_loads_it() {
    let fx = Fixture::new(true);
    fx.checked_on(Some(today()));
    let app = fx.start();
    app.send(Command::ViewLeaderboards(YEAR));
    wait(&app, 10, |a, _| lb_settled(a, YEAR) && a.leaderboards(YEAR).listed);

    app.send(Command::JoinLeaderboard { code: "nope".into(), set: YEAR });
    let evs = wait(&app, 10, |_, e| e.iter().any(|e| matches!(e, Event::Error(_))));
    assert!(evs.iter().any(|e| matches!(e, Event::Error(m) if m.contains("doesn't seem to be valid"))));
    assert_eq!(app.leaderboards(YEAR).boards.len(), 1);

    app.send(Command::JoinLeaderboard { code: "2-abc".into(), set: YEAR });
    let evs = wait(&app, 10, |a, _| {
        let v = a.leaderboards(YEAR);
        lb_settled(a, YEAR) && v.boards.len() == 2 && v.boards.iter().all(|b| b.data.is_some())
    });
    assert!(evs.iter().any(|e| matches!(e, Event::Notice(m) if m == "joined Barn")));
    // The new board was fetched; the old one was still inside the window.
    assert_eq!(lb_fetches(&fx), vec!["list", "1", "list", "2"]);
}

#[test]
fn leaderboard_failures_stay_on_the_board() {
    let fx = Fixture::new(true);
    fx.checked_on(Some(today()));
    let app = fx.start();
    fx.provider.fail_progress.store(true, Ordering::SeqCst);
    app.send(Command::ViewLeaderboards(YEAR));
    let evs = wait(&app, 10, |a, _| {
        lb_settled(a, YEAR) && a.leaderboards(YEAR).boards.first().is_some_and(|b| b.error.is_some())
    });
    // A view (not a manual refresh) doesn't raise errors; the board carries it.
    // (The switch also fails the startup progress fetch, which reports its own error.)
    assert!(!evs.iter().any(|e| matches!(e, Event::Error(m) if m.contains("Flock"))));
    assert!(app.leaderboards(YEAR).boards[0].data.is_none());
    // A refresh does report it.
    app.send(Command::RefreshLeaderboards(YEAR));
    let evs = wait(&app, 10, |_, e| e.iter().any(|e| matches!(e, Event::Error(_))));
    assert!(evs.iter().any(|e| matches!(e, Event::Error(m) if m.contains("Flock") && m.contains("boom"))));
}
