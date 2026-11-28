//! # adv-app
//!
//! Shared engine behind the interactive front ends (TUI in `adv-tui`, GUI in `adv-gui`).
//! Owns a tokio runtime on a background thread and wires together discovery ([`adv_core::Registry`]),
//! the watcher, the runner, the provider and persistent state. Front ends send [`Command`]s and,
//! each tick/frame, call [`AppCore::drain_events`] and read the [`TreeModel`] / sessions.
//!
//! Behavior rules:
//! * Opening a puzzle fetches its description (if unlocked and authenticated) and runs the
//!   **samples** of the first unsolved part (or the highest, once all are solved) eagerly.
//! * When the watcher reports a change to a solution, every open session using it re-runs its
//!   samples (cancelling in-flight runs of that session). Real input is **never** run implicitly.
//! * `Submit` is only sent by front ends after explicit user confirmation.
//!
//! A minimal immediate-mode loop (see `GUIDE.md` for the event and command semantics):
//! ```no_run
//! use adv_app::{AppCore, AppOptions, Command, Event};
//! # fn main() -> anyhow::Result<()> {
//! let project = adv_core::Project::find(&std::env::current_dir()?)?;
//! let core = AppCore::start(project, AppOptions::default())?;
//! core.send(Command::Open(adv_core::PuzzleId::aoc(2025, 1)));
//! loop {
//!     for ev in core.drain_events() {
//!         match ev {
//!             Event::AuthRequired => { /* show the login dialog → Command::Login { token } */ }
//!             Event::Error(msg) | Event::Notice(msg) => eprintln!("{msg}"),
//!             _ => {} // everything else just means "redraw"
//!         }
//!     }
//!     let tree = core.tree();
//!     for id in core.open_sessions() {
//!         core.with_session(&id, |s| {
//!             let _ = (&s.description, &s.samples, s.runs.len()); // draw the tab
//!         });
//!     }
//!     # let _ = tree; break;
//! }
//! # Ok(()) }
//! ```
//!
//! **Contract (wave 0); implementation WP 2b.**

use adv_core::provider::{PuzzleDescription, SubmitOutcome};
use adv_core::run::{RunEvent, RunOutcome};
use adv_core::samples::{Sample, SampleSet};
use adv_core::scaffold::ScaffoldRequest;
use adv_core::shape::InputShape;
use adv_core::verdict::Verdict;
use adv_core::{EventId, PartRef, Project, PuzzleId, SolutionId};
use adv_protocol::InputKind;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum Command {
    /// Re-read the configuration, re-run discovery and refresh progress.
    Refresh,
    /// Re-read the configuration levels (after the UI edited them, or the files changed): the
    /// solution directories, templates and verbosities follow; provider settings (`aoc.*`) need
    /// a restart.
    ReloadConfig,
    /// Forget the remembered solutions at or below this directory (nothing is deleted).
    ForgetSolution(PathBuf),
    Open(PuzzleId),
    Close(PuzzleId),
    /// Run samples for a part (all of the part's samples if `sample` is `None`; otherwise the
    /// merged-list index, as in [`InputKindKey::Sample`]). `solution = None` → the session's
    /// selected solution for that part.
    RunSample {
        part: PartRef,
        solution: Option<SolutionId>,
        sample: Option<usize>,
    },
    /// Run the real input (fetching it if needed).
    RunReal {
        part: PartRef,
        solution: Option<SolutionId>,
    },
    Cancel {
        part: PartRef,
    },
    /// Explicitly confirmed by the user.
    Submit {
        part: PartRef,
        answer: String,
    },
    /// Force re-fetch of description (if allowed) and input.
    Fetch(PuzzleId),
    PickSolution {
        part: PartRef,
        solution: SolutionId,
    },
    /// Replace the sample at `index` of the session's merged list (`session.samples`), or add one
    /// (`index = None`). `sample.expected` lists every part it applies to (keep the entries of
    /// parts you are not editing). Editing a fetched sample hides it and stores your copy in its
    /// place. Inputs are unique: if the input already exists (another entry), that sample's
    /// answers are updated instead (the new ones win) and no duplicate is added; an edited
    /// sample whose input now matches another one merges into it.
    /// Persisted to the user samples file; nothing is re-run: results are re-judged
    /// (answer changed) or marked [`RunRecord::stale`] (input changed).
    SetSample {
        puzzle: PuzzleId,
        index: Option<usize>,
        sample: Sample,
    },
    /// Take merged sample `index` away from `part.part`: a user sample with no parts left is
    /// deleted, a fetched one is hidden for that part. Its results are dropped and later sample
    /// indices shift down.
    RemoveSample {
        part: PartRef,
        index: usize,
    },
    /// "Reset to fetched samples": un-hide every fetched sample and drop your edited copies of
    /// them; samples you added are kept.
    ResetSamples(PuzzleId),
    /// "Find samples": ask the `ai.command` LLM (default: the `claude` CLI) to read the
    /// description and add the examples it finds as `ai` samples. An input already present
    /// only gets its answers updated. Nothing is run. Reports with a `Notice` or an `Error`.
    FindSamples(PuzzleId),
    /// Create a solution from a template. On success it is remembered, and its template and
    /// parent folder become the next [`AppCore::new_solution_defaults`].
    Scaffold(ScaffoldRequest),
    /// "Open folder": remember the solution in this directory, or every solution below it, so
    /// it is discovered from now on wherever it lives. A folder without any solution gets
    /// [`Event::NoSolutionsFound`].
    AddSolutions(PathBuf),
    /// Validate + save a session token typed into the UI.
    Login {
        token: String,
    },
    /// Re-fetch a set's progress / available puzzles now (manual refresh), ignoring the cache.
    RefreshSet(u32),
    /// The user is looking at the private leaderboards of a set: show the cached standings at
    /// once, and fetch the boards list and each board's standings that are older than
    /// [`adv_core::leaderboard::LEADERBOARD_MIN_AGE`] (15 min, AoC's limit). Cheap to send
    /// whenever the view opens or its set changes.
    ViewLeaderboards(u32),
    /// The refresh button/key: like [`Command::ViewLeaderboards`], but says so (a `Notice`)
    /// when everything is too recent to fetch again, and reports fetch errors as `Error`s.
    RefreshLeaderboards(u32),
    /// Join a private leaderboard with its join code, then load its standings for `set`.
    JoinLeaderboard {
        code: String,
        set: u32,
    },
}

#[derive(Debug, Clone)]
pub enum Event {
    TreeChanged,
    SessionChanged(PuzzleId),
    /// Fine-grained run progress (for live redraws); state is already applied to the session.
    Run {
        part: PartRef,
        key: RunKey,
        event: RunEvent,
    },
    Submitted {
        part: PartRef,
        answer: String,
        outcome: SubmitOutcome,
    },
    Scaffolded {
        dir: PathBuf,
    },
    /// [`Command::AddSolutions`] found no `adv.toml` in or below this folder (a UI may offer to
    /// add it as a solution directory or to create a solution there).
    NoSolutionsFound(PathBuf),
    /// [`AppCore::leaderboards`] changed (cache loaded, a fetch started or landed, a join).
    LeaderboardsChanged,
    AuthRequired,
    LoggedIn {
        user: Option<String>,
    },
    Notice(String),
    Error(String),
}

/// Identifies one run slot within a session.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RunKey {
    pub solution: SolutionId,
    pub input: InputKindKey,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum InputKindKey {
    /// Index in the session's merged sample list (`session.samples.samples`), shared by all
    /// parts. Show it to users as the position within the part
    /// ([`SampleSet::position_in_part`]).
    Sample(usize),
    Real,
}

impl InputKindKey {
    pub fn kind(&self) -> InputKind {
        match self {
            InputKindKey::Sample(_) => InputKind::Sample,
            InputKindKey::Real => InputKind::Real,
        }
    }
}

/// One run's accumulated state.
pub struct RunRecord {
    pub key: RunKey,
    pub running: bool,
    pub outcome: Option<RunOutcome>,
    pub verdict: Option<Verdict>,
    pub build_log: Vec<String>,
    /// Plain-text stdout lines, stderr lines and protocol `log` messages, in order.
    pub log: Vec<LogLine>,
    pub timeline: adv_viz::Timeline,
    pub started_at: chrono::DateTime<chrono::Utc>,
    /// The sample's input was edited after this run (the result is kept but outdated). A new
    /// run starts a fresh record, which clears it.
    pub stale: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LogLine {
    Stdout(String),
    Stderr(String),
    Log { level: adv_protocol::LogLevel, msg: String },
    Error(String),
}

/// An open puzzle.
pub struct PuzzleSession {
    pub id: PuzzleId,
    pub description: Option<PuzzleDescription>,
    pub samples: SampleSet,
    pub input_shape: Option<InputShape>,
    pub has_real_input: bool,
    /// Selected solution per part.
    pub selected: BTreeMap<u8, SolutionId>,
    /// Latest run per (part, key).
    pub runs: BTreeMap<(u8, RunKey), RunRecord>,
    pub last_error: Option<String>,
}

/// Navigable tree: set → puzzle → part → solutions.
#[derive(Debug, Clone, Default)]
pub struct TreeModel {
    pub sets: Vec<TreeSet>,
}

#[derive(Debug, Clone)]
pub struct TreeSet {
    pub set: u32,
    pub label: String,
    pub puzzles: Vec<TreePuzzle>,
    /// Where this set's progress (stars) stands.
    pub progress: ProgressStatus,
    /// When the shown progress was fetched (from the local cache or the network).
    pub fetched_at: Option<chrono::DateTime<chrono::Utc>>,
}

/// State of a set's progress data. UIs show a spinner for `Loading` and `?` for `Unknown`.
/// `Known` with stale data may coexist with a refresh: then the status is `Loading` and
/// `fetched_at`/stars still hold the cached values.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum ProgressStatus {
    /// Never fetched and not cached.
    #[default]
    Unknown,
    /// A fetch is in flight.
    Loading,
    /// Data is available (cached or fresh).
    Known,
    /// The last fetch failed (message); cached data, if any, is still shown.
    Failed(String),
}

#[derive(Debug, Clone)]
pub struct TreePuzzle {
    pub id: PuzzleId,
    pub title: Option<String>,
    pub locked: bool,
    /// Stars earned; `None` = unknown (progress never fetched), which UIs must show differently
    /// from `Some(0)`.
    pub stars: Option<u8>,
    /// Whether the description has been downloaded ("read"). Unread puzzles are shown differently.
    pub downloaded: bool,
    pub parts: Vec<TreePart>,
}

#[derive(Debug, Clone)]
pub struct TreePart {
    pub part: PartRef,
    pub solved: bool,
    pub solutions: Vec<TreeSolution>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TreeSolution {
    pub id: SolutionId,
    pub name: String,
    pub language: Option<String>,
    /// Verdict of the latest sample run, if any.
    pub sample_verdict: Option<Verdict>,
}

/// The private leaderboards of one set, as [`AppCore::leaderboards`] shows them.
#[derive(Debug, Clone, Default)]
pub struct LeaderboardsView {
    pub set: u32,
    /// `Unknown` until the view was first requested; `Loading` while a fetch runs; `Failed`
    /// when the boards list could not be fetched (cached data, if any, is still here).
    pub status: ProgressStatus,
    /// The boards list has been loaded (from the cache or the site). Until then `boards` being
    /// empty means "don't know yet", not "no boards".
    pub listed: bool,
    /// The user's member id, when the site showed it.
    pub me: Option<String>,
    /// The user's name from the progress pages (to find them when the id is unknown).
    pub user: Option<String>,
    pub boards: Vec<BoardView>,
    /// When the boards list was fetched.
    pub listed_at: Option<chrono::DateTime<chrono::Utc>>,
    /// A [`Command::JoinLeaderboard`] is in flight.
    pub joining: bool,
}

/// One board in a [`LeaderboardsView`].
#[derive(Debug, Clone)]
pub struct BoardView {
    pub board: adv_core::leaderboard::BoardRef,
    /// Standings for the view's set; `None` = not loaded yet.
    pub data: Option<adv_core::leaderboard::Leaderboard>,
    pub fetched_at: Option<chrono::DateTime<chrono::Utc>>,
    /// The last fetch of this board failed.
    pub error: Option<String>,
}

impl BoardView {
    /// The user's `(rank, members)` on this board, when loaded and found.
    pub fn position(&self, view: &LeaderboardsView) -> Option<(usize, usize)> {
        self.data.as_ref()?.position(view.me.as_deref(), view.user.as_deref())
    }
}

impl LeaderboardsView {
    /// The oldest fetch time among the list and the boards (what the next refresh would renew),
    /// `None` when something was never fetched.
    pub fn oldest(&self) -> Option<chrono::DateTime<chrono::Utc>> {
        let mut oldest = self.listed_at?;
        for b in &self.boards {
            oldest = oldest.min(b.fetched_at?);
        }
        Some(oldest)
    }

    /// When a refresh can fetch something again (`None` = now).
    pub fn next_refresh(&self, now: chrono::DateTime<chrono::Utc>) -> Option<chrono::DateTime<chrono::Utc>> {
        let at = adv_core::leaderboard::next_refresh(self.oldest()?);
        (at > now).then_some(at)
    }

    /// The board the user is on, ranked best, else the first: a one-line summary for headers.
    pub fn best_position(&self) -> Option<(&BoardView, (usize, usize))> {
        self.boards.iter().filter_map(|b| Some((b, b.position(self)?))).min_by_key(|(_, (rank, _))| *rank)
    }
}

#[derive(Clone, Default)]
pub struct AppOptions {
    /// Called from the background thread whenever new events are available (egui repaint).
    pub waker: Option<std::sync::Arc<dyn Fn() + Send + Sync>>,
    /// View kinds for timelines. `None` = `KindRegistry::builtin()`. Front ends pass builtin +
    /// `adv_viz_custom::register_kinds`.
    pub kinds: Option<adv_viz::KindRegistry>,
    /// Disable network access (tests).
    pub offline: bool,
}

pub mod ai;
pub mod days;
mod engine;
mod leaderboards;
mod runs;
mod tree;

pub use adv_core::provider::Labels;

/// What a new-solution dialog starts with ([`AppCore::new_solution_defaults`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NewSolutionDefaults {
    /// The template used last, if any (it may no longer exist).
    pub template: Option<String>,
    /// The parent folder: the one used last while it exists, else the configured default
    /// (`new_solution_dir`, else the first solution root). `None`: nothing configured.
    pub parent: Option<PathBuf>,
}

impl NewSolutionDefaults {
    pub fn from_state(project: &Project, state: &adv_core::state::State) -> Self {
        Self { template: state.last_template.clone(), parent: project.new_solution_parent(state) }
    }

    /// Index of the remembered template in `templates`, else 0.
    pub fn template_index(&self, templates: &[String]) -> usize {
        self.template.as_ref().and_then(|t| templates.iter().position(|x| x == t)).unwrap_or(0)
    }
}
pub use adv_viz::Scene;

use adv_auth::{CredentialStore, DefaultStore, TokenValidator};
use adv_core::Registry;
use adv_core::provider::{Provider, ProviderError};
use adv_provider::aoc::{AocProvider, TokenFn};
use engine::{Msg, Shared, lock, read};
use std::sync::Arc;

/// The external services the engine talks to. [`AppCore::start`] builds the real ones
/// ([`AocProvider`], [`DefaultStore`], an [`AocProvider::validate_token`] adapter); tests inject
/// fakes through [`AppCore::start_with_services`].
#[derive(Clone)]
pub struct Services {
    pub provider: Arc<dyn Provider>,
    /// Validates tokens for [`Command::Login`].
    pub validator: Arc<dyn TokenValidator>,
    /// Where tokens are loaded from (to decide whether background progress fetches are worth
    /// trying) and saved to by [`Command::Login`]. The service id is `provider.event()`.
    pub store: Arc<dyn CredentialStore>,
}

/// [`TokenValidator`] adapter around [`AocProvider::validate_token`].
pub struct AocValidator(pub AocProvider);

#[async_trait::async_trait]
impl TokenValidator for AocValidator {
    async fn validate(&self, token: &str) -> Result<Option<String>, adv_auth::AuthError> {
        match self.0.validate_token(token).await {
            Ok(user) => Ok(user),
            Err(ProviderError::SessionExpired | ProviderError::NotAuthenticated) => Err(adv_auth::AuthError::Invalid),
            Err(e) => Err(adv_auth::AuthError::Validation(e.to_string())),
        }
    }
}

/// The engine. See the crate docs and `GUIDE.md` ("Using AppCore from a UI").
///
/// All accessors are synchronous, never await and hold internal locks only briefly, so they are
/// safe to call every frame. Dropping the `AppCore` stops the background thread, kills running
/// solutions and flushes the state file.
pub struct AppCore {
    shared: Arc<Shared>,
    tx: tokio::sync::mpsc::UnboundedSender<Msg>,
    thread: Option<std::thread::JoinHandle<()>>,
    kinds: adv_viz::KindRegistry,
    labels: Labels,
    parts_per_puzzle: u8,
    provider: Arc<dyn Provider>,
}

impl AppCore {
    /// Start the engine for a project with the real Advent of Code provider and the default
    /// credential store (env → token file → keyring).
    pub fn start(project: Project, options: AppOptions) -> anyhow::Result<Self> {
        let store = DefaultStore::default();
        let token: TokenFn = Arc::new(move || store.load(EventId::AOC).ok().flatten().map(|c| c.token));
        let provider = AocProvider::new(project.config.aoc.clone(), project.cache_dir(), token);
        Self::start_with(project, options, Arc::new(provider))
    }

    /// Like [`start`](Self::start) but with an injected provider (the credential store and the
    /// login validator are still the real ones).
    pub fn start_with(project: Project, options: AppOptions, provider: Arc<dyn Provider>) -> anyhow::Result<Self> {
        let validator =
            AocValidator(AocProvider::new(project.config.aoc.clone(), project.cache_dir(), Arc::new(|| None)));
        let services = Services { provider, validator: Arc::new(validator), store: Arc::new(DefaultStore::default()) };
        Self::start_with_services(project, options, services)
    }

    /// Start with every external service injected (tests, other events).
    ///
    /// Discovery, the state file and the initial [`TreeModel`] are loaded synchronously, so
    /// [`tree`](Self::tree) is populated as soon as this returns. Everything else (watcher,
    /// restoring tabs, descriptions, progress) happens on the background thread.
    pub fn start_with_services(project: Project, options: AppOptions, services: Services) -> anyhow::Result<Self> {
        let kinds = options.kinds.clone().unwrap_or_else(adv_viz::KindRegistry::builtin);
        let labels = services.provider.labels();
        let parts_per_puzzle = services.provider.parts_per_puzzle();
        let provider = services.provider.clone();
        let rt = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("adv-app-worker")
            .enable_all()
            .build()?;
        let (shared, tx, rx, inner) = engine::Inner::create(project.clone(), options, services, kinds.clone());
        {
            let _ctx = rt.enter();
            inner.restore_tabs();
        }
        let thread = std::thread::Builder::new().name("adv-app".into()).spawn(move || {
            rt.block_on(engine::run(inner, rx));
            rt.shutdown_timeout(std::time::Duration::from_secs(2));
        })?;
        Ok(Self { shared, tx, thread: Some(thread), kinds, labels, parts_per_puzzle, provider })
    }

    /// Non-blocking.
    pub fn send(&self, cmd: Command) {
        let _ = self.tx.send(Msg::Cmd(cmd));
    }

    /// All events since the last call (oldest first).
    pub fn drain_events(&self) -> Vec<Event> {
        std::mem::take(&mut *lock(&self.shared.events))
    }

    /// Current tree (a clone; a few hundred small nodes).
    pub fn tree(&self) -> TreeModel {
        read(&self.shared.tree).clone()
    }

    /// Open sessions, in tab order.
    pub fn open_sessions(&self) -> Vec<PuzzleId> {
        read(&self.shared.tabs).clone()
    }

    /// Read a session under its lock. Keep `f` short: run tasks wait for this lock.
    pub fn with_session<R>(&self, id: &PuzzleId, f: impl FnOnce(&PuzzleSession) -> R) -> Option<R> {
        let slot = self.shared.slot(id)?;
        let guard = lock(&slot);
        Some(f(&guard.session))
    }

    /// The project, with the configuration as loaded last (a clone; see
    /// [`Command::ReloadConfig`]).
    pub fn project(&self) -> Project {
        engine::read(&self.shared.project).clone()
    }

    /// View-kind registry used for timelines (builtin + custom kinds).
    pub fn kinds(&self) -> &adv_viz::KindRegistry {
        &self.kinds
    }

    /// Hierarchy labels of the provider ("Advent of Code" / "Year" / "Day").
    pub fn provider_labels(&self) -> Labels {
        self.labels.clone()
    }

    /// Parts per puzzle of the provider (AoC: 2).
    pub fn parts_per_puzzle(&self) -> u8 {
        self.parts_per_puzzle
    }

    /// The provider's web page for a puzzle (for an "open in browser" action).
    pub fn web_url(&self, id: &PuzzleId) -> String {
        self.provider.web_url(id)
    }

    /// The private leaderboards of `set` as known now (a clone; no IO). Send
    /// [`Command::ViewLeaderboards`] when the user opens the view so they get loaded/refreshed.
    pub fn leaderboards(&self, set: u32) -> LeaderboardsView {
        read(&self.shared.leaderboards).view(set)
    }

    /// The site's page of a board's standings (for an "open in browser" action).
    pub fn leaderboard_url(&self, set: u32, id: &str) -> Option<String> {
        self.provider.leaderboard_url(set, id)
    }

    /// The current solution registry (cheap `Arc` clone), e.g. for a solution picker.
    pub fn registry(&self) -> Arc<Registry> {
        read(&self.shared.registry).clone()
    }

    /// Defaults for a new-solution dialog: the template and parent folder used last (or the
    /// configured default folder).
    pub fn new_solution_defaults(&self) -> NewSolutionDefaults {
        read(&self.shared.new_solution).clone()
    }

    /// Template names available for [`Command::Scaffold`].
    pub fn templates(&self) -> Vec<String> {
        adv_core::scaffold::list_templates(&self.project())
    }

    /// Tell the engine the user is looking at `set` (e.g. it was expanded or selected in the
    /// tree): its progress (stars) is fetched in the background, at most once per set per run,
    /// and only when a token is available. Sets of open puzzles are fetched automatically.
    pub fn select_set(&self, set: u32) {
        let _ = self.tx.send(Msg::WantProgress(set));
    }

    /// A clone of a run's scene: the live scene (`frame = None`) or the scene right after frame
    /// `i`. Prefer [`with_scene`](Self::with_scene), which avoids the clone.
    pub fn scene_for(&self, part: &PartRef, key: &RunKey, frame: Option<usize>) -> Option<Scene> {
        self.with_scene(part, key, frame, Scene::clone)
    }

    /// Borrow a run's scene under the session lock. For `frame = Some(i)` the reconstructed
    /// scene is cached per run (one entry), so calling this every UI frame for the same index is
    /// cheap; changing the index costs one `Timeline::scene_at` (~ms). `None` if the run, or that
    /// frame (thinned away / out of range), does not exist.
    pub fn with_scene<R>(
        &self,
        part: &PartRef,
        key: &RunKey,
        frame: Option<usize>,
        f: impl FnOnce(&Scene) -> R,
    ) -> Option<R> {
        let slot = self.shared.slot(&part.puzzle)?;
        let mut guard = lock(&slot);
        let engine::Slot { session, gens, scene_cache } = &mut *guard;
        let k = (part.part, key.clone());
        let rec = session.runs.get(&k)?;
        match frame {
            None => Some(f(rec.timeline.live())),
            Some(i) => {
                let generation = gens.get(&k).copied().unwrap_or(0);
                let hit = matches!(scene_cache.get(&k), Some((g, fi, _)) if *g == generation && *fi == i);
                if !hit {
                    let scene = rec.timeline.scene_at(i)?;
                    scene_cache.insert(k.clone(), (generation, i, scene));
                }
                scene_cache.get(&k).map(|(_, _, s)| f(s))
            }
        }
    }
}

impl Drop for AppCore {
    fn drop(&mut self) {
        let _ = self.tx.send(Msg::Shutdown);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl RunRecord {
    /// A fresh, running record with an empty timeline.
    pub fn new(key: RunKey, kinds: adv_viz::KindRegistry) -> Self {
        Self {
            key,
            running: true,
            outcome: None,
            verdict: None,
            build_log: Vec::new(),
            log: Vec::new(),
            timeline: adv_viz::Timeline::new(kinds, adv_viz::TimelineConfig::default()),
            started_at: chrono::Utc::now(),
            stale: false,
        }
    }
}

impl PuzzleSession {
    /// Latest run for `(part, key)`.
    pub fn run(&self, part: u8, key: &RunKey) -> Option<&RunRecord> {
        self.runs.get(&(part, key.clone()))
    }

    /// All runs of one part, in key order (per solution: samples, then the real run).
    pub fn runs_for(&self, part: u8) -> impl Iterator<Item = &RunRecord> {
        self.runs.iter().filter(move |((p, _), _)| *p == part).map(|(_, r)| r)
    }

    /// Whether any run of `part` is still in flight.
    pub fn is_running(&self, part: u8) -> bool {
        self.runs_for(part).any(|r| r.running)
    }

    /// Parts visible in the description (1 when there is no description yet).
    pub fn visible_parts(&self) -> u8 {
        self.description.as_ref().map(|d| d.parts.len() as u8).unwrap_or(0).max(1)
    }
}
