//! The background engine: command handling, provider calls, discovery, watcher and state.
//!
//! Lock order (never acquire in the other direction): `Inner::st` → a session `Slot` → the
//! `Shared` UI locks (`tree`, `tabs`, `sessions`, `registry`, `events`). Nothing is held across
//! an `.await`.

use crate::NewSolutionDefaults;
use crate::leaderboards::LbModel;
use crate::runs::{self, RunItem};
use crate::tree::{self, TreeInputs};
use crate::{
    AppOptions, Command, Event, InputKindKey, ProgressStatus, PuzzleSession, RunKey, RunRecord, Scene, Services,
    TreeModel,
};
use adv_auth::{AuthError, SaveTarget, TokenValidator};
use adv_core::provider::{Provider, ProviderError, PuzzleDescription, SetProgress, SubmitOutcome};
use adv_core::run::{RunOutcome, RunStatus, Runner};
use adv_core::samples::{Merged, PartSample, Remap, SampleSet, SampleSource};
use adv_core::scaffold::ScaffoldRequest;
use adv_core::state::{State, Submission, SubmissionResult};
use adv_core::verdict::{Expected, Verdict, judge};
use adv_core::{PartRef, Project, PuzzleId, Registry, SolutionId, SolutionRef};
use adv_watch::{WatchConfig, WatchEvent, Watcher};
use chrono::{DateTime, Utc};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::time::Duration;
use tokio::sync::{Notify, mpsc, watch};

/// Debounce for writing `.adv/state.toml`.
const SAVE_DEBOUNCE: Duration = Duration::from_millis(150);

pub(crate) enum Msg {
    Cmd(Command),
    WantProgress(u32),
    Shutdown,
}

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}
pub(crate) fn read<T>(m: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    m.read().unwrap_or_else(|e| e.into_inner())
}
pub(crate) fn write<T>(m: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    m.write().unwrap_or_else(|e| e.into_inner())
}

type SlotKey = (u8, RunKey);

/// A session plus engine bookkeeping that must change atomically with it.
pub(crate) struct Slot {
    pub session: PuzzleSession,
    /// Generation of the batch that owns each run record; events of older batches are dropped.
    pub gens: HashMap<SlotKey, u64>,
    /// Last reconstructed `scene_at` per run: (generation, frame, scene).
    pub scene_cache: HashMap<SlotKey, (u64, usize, Scene)>,
}

/// State read by the UI thread.
pub(crate) struct Shared {
    pub events: Mutex<Vec<Event>>,
    waker: Option<Arc<dyn Fn() + Send + Sync>>,
    pub tree: RwLock<TreeModel>,
    pub tabs: RwLock<Vec<PuzzleId>>,
    pub sessions: RwLock<HashMap<PuzzleId, Arc<Mutex<Slot>>>>,
    pub registry: RwLock<Arc<Registry>>,
    /// Defaults for the next new-solution dialog (from the state).
    pub new_solution: RwLock<NewSolutionDefaults>,
    /// The project, with the configuration as loaded last.
    pub project: RwLock<Project>,
    /// Private leaderboards (lists and standings); filled on demand.
    pub leaderboards: RwLock<LbModel>,
}

impl Shared {
    pub fn slot(&self, id: &PuzzleId) -> Option<Arc<Mutex<Slot>>> {
        read(&self.sessions).get(id).cloned()
    }
    pub fn emit(&self, ev: Event) {
        self.emit_all(vec![ev]);
    }
    pub fn emit_all(&self, evs: Vec<Event>) {
        if evs.is_empty() {
            return;
        }
        lock(&self.events).extend(evs);
        if let Some(w) = &self.waker {
            w();
        }
    }
}

type BatchKey = (PuzzleId, u8, RunKey);

/// One queued progress fetch. The fetch worker runs them **one at a time**, front first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FetchJob {
    set: u32,
    /// `refresh_progress` (ignore every cache) instead of `progress` (provider TTL applies).
    force: bool,
    /// The daily "new challenges" check: record today's date in the state on success.
    daily: bool,
    /// Started by the engine itself (startup), not by the user. Proactive jobs show `Loading`
    /// only while in flight, and the rest of them are dropped after a network/auth failure.
    proactive: bool,
}

struct EngineState {
    state: State,
    dirty: bool,
    /// In-flight batches per run slot: (generation, cancel switch).
    batches: HashMap<BatchKey, (u64, Arc<watch::Sender<bool>>)>,
    next_gen: u64,
    /// Progress per set: the provider's local cache at startup, then fresh fetches.
    progress: HashMap<u32, SetProgress>,
    /// When each `progress` entry was fetched.
    fetched_at: HashMap<u32, DateTime<Utc>>,
    /// `Loading` / `Failed` overrides; absent = Known/Unknown by `progress`.
    status: HashMap<u32, ProgressStatus>,
    /// Sets already requested without `force` this run (select_set/open fetch at most once).
    progress_requested: HashSet<u32>,
    /// Pending progress fetches and the one in flight.
    queue: VecDeque<FetchJob>,
    in_flight: Option<FetchJob>,
    /// Puzzles whose description is cached ("read").
    downloaded: HashSet<PuzzleId>,
    titles: HashMap<PuzzleId, String>,
    sample_verdicts: HashMap<(PartRef, SolutionId), Verdict>,
    /// `AuthRequired` was emitted and nothing has fixed it since.
    auth_reported: bool,
    reported_manifest_errors: HashSet<String>,
    /// Puzzles with a "Find samples" request in flight.
    finding_samples: HashSet<PuzzleId>,
}

pub(crate) struct Inner {
    pub shared: Arc<Shared>,
    provider: Arc<dyn Provider>,
    validator: Arc<dyn TokenValidator>,
    store: Arc<dyn adv_auth::CredentialStore>,
    pub kinds: adv_viz::KindRegistry,
    offline: bool,
    pub runner: Runner,
    st: Mutex<EngineState>,
    watcher: Mutex<Option<Watcher>>,
    /// Where watcher events go; kept so the watcher can be restarted with new roots.
    watch_tx: Mutex<Option<mpsc::UnboundedSender<WatchEvent>>>,
    save_notify: Notify,
    /// Wakes the progress fetch worker.
    fetch_notify: Notify,
}

type Created = (Arc<Shared>, mpsc::UnboundedSender<Msg>, mpsc::UnboundedReceiver<Msg>, Arc<Inner>);

impl Inner {
    /// Synchronous part of startup: state, discovery, the first tree.
    pub fn create(project: Project, options: AppOptions, services: Services, kinds: adv_viz::KindRegistry) -> Created {
        let mut startup_events = Vec::new();
        let state = State::load(&project.state_path()).unwrap_or_else(|e| {
            startup_events.push(Event::Error(format!("state: {e} (starting with an empty state)")));
            State::default()
        });
        let registry = Registry::discover(&project.root, &project.discovery_roots(&state));
        let new_solution = NewSolutionDefaults::from_state(&project, &state);
        // Known stars show immediately: the provider's local progress cache (no network, no TTL).
        let mut progress = HashMap::new();
        let mut fetched_at = HashMap::new();
        for set in services.provider.sets(Utc::now()) {
            if let Some((p, at)) = services.provider.cached_progress(set) {
                progress.insert(set, p);
                fetched_at.insert(set, at);
            }
        }
        let mut reported = HashSet::new();
        for (path, err) in &registry.errors {
            let msg = format!("{}: {err}", path.display());
            reported.insert(msg.clone());
            startup_events.push(Event::Error(msg));
        }
        let shared = Arc::new(Shared {
            events: Mutex::new(startup_events),
            waker: options.waker.clone(),
            tree: RwLock::new(TreeModel::default()),
            tabs: RwLock::new(Vec::new()),
            sessions: RwLock::new(HashMap::new()),
            registry: RwLock::new(Arc::new(registry)),
            new_solution: RwLock::new(new_solution),
            project: RwLock::new(project.clone()),
            leaderboards: RwLock::new(LbModel::default()),
        });
        let (tx, rx) = mpsc::unbounded_channel();
        let inner = Arc::new(Inner {
            shared: shared.clone(),
            runner: Runner::new(project.root.clone()),
            provider: services.provider,
            validator: services.validator,
            store: services.store,
            kinds,
            offline: options.offline,
            st: Mutex::new(EngineState {
                state,
                dirty: false,
                batches: HashMap::new(),
                next_gen: 0,
                progress,
                fetched_at,
                status: HashMap::new(),
                progress_requested: HashSet::new(),
                queue: VecDeque::new(),
                in_flight: None,
                downloaded: HashSet::new(),
                titles: HashMap::new(),
                sample_verdicts: HashMap::new(),
                auth_reported: false,
                reported_manifest_errors: reported,
                finding_samples: HashSet::new(),
            }),
            watcher: Mutex::new(None),
            watch_tx: Mutex::new(None),
            save_notify: Notify::new(),
            fetch_notify: Notify::new(),
        });
        // A first tree lists every puzzle; then mark the ones whose description is cached.
        let first = inner.build_tree();
        let downloaded: HashSet<PuzzleId> = first
            .sets
            .iter()
            .flat_map(|s| s.puzzles.iter())
            .map(|p| p.id.clone())
            .filter(|id| inner.provider.has_cached_description(id))
            .collect();
        lock(&inner.st).downloaded = downloaded;
        *write(&shared.tree) = inner.build_tree();
        (shared, tx, rx, inner)
    }

    /// Re-open `state.open_tabs` (must run inside the runtime context). Called by `start`
    /// before it returns, so restored tabs are visible immediately.
    pub fn restore_tabs(self: &Arc<Self>) {
        let tabs = lock(&self.st).state.open_tabs.clone();
        let mut seen = HashSet::new();
        for id in tabs.into_iter().filter(|id| seen.insert(id.clone())) {
            self.open(id, true);
        }
    }

    // ---------------------------------------------------------------- helpers

    fn emit(&self, ev: Event) {
        self.shared.emit(ev);
    }

    pub fn registry(&self) -> Arc<Registry> {
        read(&self.shared.registry).clone()
    }

    /// The project as loaded last ([`Command::ReloadConfig`] re-reads its configuration; the
    /// root and kind never change).
    pub fn project(&self) -> Project {
        read(&self.shared.project).clone()
    }

    fn user_samples_path(&self, id: &PuzzleId) -> PathBuf {
        let p = self.project();
        p.puzzle_dir(&p.puzzles_dir(), id).join("samples.toml")
    }

    /// The provider cache's input file (`.adv/cache/<event>/<set>/<puzzle:02>/input.txt`).
    fn input_path(&self, id: &PuzzleId) -> PathBuf {
        let p = self.project();
        p.puzzle_dir(&p.cache_dir(), id).join("input.txt")
    }

    fn service(&self) -> String {
        self.provider.event().as_str().to_string()
    }

    /// Mutate the persistent state; it is saved (debounced) afterwards.
    fn with_state<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        let r = {
            let mut st = lock(&self.st);
            st.dirty = true;
            f(&mut st.state)
        };
        self.save_notify.notify_one();
        r
    }

    fn save_now(&self) {
        let snapshot = {
            let mut st = lock(&self.st);
            if !st.dirty {
                return;
            }
            st.dirty = false;
            st.state.clone()
        };
        if let Err(e) = snapshot.save(&self.project().state_path()) {
            self.emit(Event::Error(format!("saving state: {e}")));
        }
    }

    fn build_tree(&self) -> TreeModel {
        let registry = self.registry();
        let st = lock(&self.st);
        tree::build(&TreeInputs {
            provider: &*self.provider,
            registry: &registry,
            state: &st.state,
            progress: &st.progress,
            fetched_at: &st.fetched_at,
            status: &st.status,
            downloaded: &st.downloaded,
            titles: &st.titles,
            verdicts: &st.sample_verdicts,
            now: Utc::now(),
        })
    }

    fn rebuild_tree(&self) {
        let tree = self.build_tree();
        *write(&self.shared.tree) = tree;
        self.emit(Event::TreeChanged);
    }

    fn open_ids(&self) -> Vec<PuzzleId> {
        read(&self.shared.tabs).clone()
    }

    fn sync_tabs_to_state(&self) {
        let tabs = self.open_ids();
        self.with_state(|s| s.open_tabs = tabs);
    }

    fn update_session(&self, id: &PuzzleId, f: impl FnOnce(&mut PuzzleSession)) {
        if let Some(slot) = self.shared.slot(id) {
            f(&mut lock(&slot).session);
            self.emit(Event::SessionChanged(id.clone()));
        }
    }

    /// Report a provider failure: auth problems become one `AuthRequired` per occurrence (until
    /// a login or a successful authenticated call), locks become notices, the rest errors.
    fn provider_error(&self, id: Option<&PuzzleId>, what: &str, e: ProviderError) {
        let msg = format!("{what}: {e}");
        if let Some(id) = id {
            self.update_session(id, |s| s.last_error = Some(msg.clone()));
        }
        match e {
            ProviderError::NotAuthenticated | ProviderError::SessionExpired => self.report_auth(),
            ProviderError::Locked(_) => self.emit(Event::Notice(msg)),
            _ => self.emit(Event::Error(msg)),
        }
    }

    /// Emit `AuthRequired` unless it was already reported and nothing has fixed it since.
    fn report_auth(&self) {
        let first = !std::mem::replace(&mut lock(&self.st).auth_reported, true);
        if first {
            self.emit(Event::AuthRequired);
        }
    }

    fn auth_ok(&self) {
        lock(&self.st).auth_reported = false;
    }

    fn has_token(&self) -> bool {
        matches!(self.store.load(&self.service()), Ok(Some(_)))
    }

    /// Selected solution per part: kept if still valid, else the last used, else the first
    /// candidate. Parts without candidates have no entry. Returns whether anything changed.
    fn fix_selection(&self, reg: &Registry, state: &State, id: &PuzzleId, sel: &mut BTreeMap<u8, SolutionId>) -> bool {
        let mut parts: BTreeSet<u8> = (1..=self.provider.parts_per_puzzle()).collect();
        parts.extend(reg.parts_of(id));
        parts.extend(sel.keys().copied());
        let mut changed = false;
        for p in parts {
            let part = id.part(p);
            let cands = reg.candidates(&part);
            let valid = |s: &SolutionId| cands.iter().any(|c| &c.id == s);
            if sel.get(&p).is_some_and(valid) {
                continue;
            }
            let pick =
                state.last_solution_for(&part).filter(|s| valid(s)).cloned().or(cands.first().map(|c| c.id.clone()));
            changed |= match pick {
                Some(s) => sel.insert(p, s.clone()) != Some(s),
                None => sel.remove(&p).is_some(),
            };
        }
        changed
    }

    // ---------------------------------------------------------------- commands

    fn command(self: &Arc<Self>, cmd: Command) {
        match cmd {
            Command::ReloadConfig => {
                self.reload_config();
            }
            Command::ForgetSolution(dir) => self.forget_solutions(&dir),
            Command::Refresh => {
                if !self.reload_config() {
                    self.rediscover();
                }
                for set in self.open_ids().iter().map(|id| id.set).collect::<BTreeSet<_>>() {
                    self.request_progress(set, true);
                }
            }
            Command::RefreshSet(set) => {
                if self.offline {
                    self.emit(Event::Notice("offline: refreshing is disabled".into()));
                } else {
                    self.request_progress(set, true);
                }
            }
            Command::Open(id) => self.open(id, false),
            Command::Close(id) => self.close(&id),
            Command::RunSample { part, solution, sample } => self.run_samples(&part, solution, sample),
            Command::RunReal { part, solution } => self.run_real(part, solution),
            Command::Cancel { part } => self.cancel_where(|k| k.0 == part.puzzle && k.1 == part.part),
            Command::Submit { part, answer } => {
                let me = self.clone();
                tokio::spawn(async move { me.submit(part, answer).await });
            }
            Command::Fetch(id) => {
                let me = self.clone();
                tokio::spawn(async move { me.fetch(id).await });
            }
            Command::PickSolution { part, solution } => self.pick(part, solution),
            Command::SetSample { puzzle, index, sample } => {
                self.edit_samples(&puzzle, move |user, ex| user.set_sample(ex, index, sample))
            }
            Command::RemoveSample { part, index } => {
                self.edit_samples(&part.puzzle, move |user, ex| user.remove_sample(ex, index, part.part))
            }
            Command::ResetSamples(puzzle) => self.edit_samples(&puzzle, |user, ex| Ok(user.reset(ex))),
            Command::FindSamples(puzzle) => {
                let me = self.clone();
                tokio::spawn(async move { me.find_samples(puzzle).await });
            }
            Command::Scaffold(req) => {
                let me = self.clone();
                tokio::spawn(async move { me.scaffold(req).await });
            }
            Command::AddSolutions(dir) => {
                let me = self.clone();
                tokio::spawn(async move { me.add_solutions(dir).await });
            }
            Command::Login { token } => {
                let me = self.clone();
                tokio::spawn(async move { me.login(token).await });
            }
            Command::ViewLeaderboards(set) => self.view_leaderboards(set, false),
            Command::RefreshLeaderboards(set) => self.view_leaderboards(set, true),
            Command::JoinLeaderboard { code, set } => self.join_leaderboard(code, set),
        }
    }

    // ---------------------------------------------------------------- leaderboards

    fn lb_changed(&self) {
        self.emit(Event::LeaderboardsChanged);
    }

    /// Show the cached standings of `set` (first time only), then fetch whatever is past the
    /// debounce window. `manual` = the refresh key/button: explain when nothing can be fetched,
    /// and report errors as `Error`s (they always show on the board).
    fn view_leaderboards(self: &Arc<Self>, set: u32, manual: bool) {
        let user = {
            let st = lock(&self.st);
            st.progress
                .get(&set)
                .and_then(|p| p.user.clone())
                .or_else(|| st.progress.values().find_map(|p| p.user.clone()))
        };
        {
            let mut lb = write(&self.shared.leaderboards);
            if user.is_some() {
                lb.user = user;
            }
            if lb.memberships.is_none() {
                lb.memberships = self.provider.cached_memberships();
            }
            if lb.loaded.insert(set) {
                let ids: Vec<String> =
                    lb.memberships.iter().flat_map(|(m, _)| m.boards.iter().map(|b| b.id.clone())).collect();
                for id in ids {
                    if let Some(c) = self.provider.cached_leaderboard(set, &id) {
                        lb.boards.insert((set, id), c);
                    }
                }
            }
        }
        self.lb_changed();
        if self.offline {
            if manual {
                self.emit(Event::Notice("offline: refreshing is disabled".into()));
            }
            return;
        }
        let now = Utc::now();
        {
            let lb = read(&self.shared.leaderboards);
            if lb.status.get(&set) == Some(&ProgressStatus::Loading) {
                if manual {
                    self.emit(Event::Notice(format!("{set} leaderboards are already being refreshed")));
                }
                return;
            }
            if !lb.due(set, now) {
                if manual {
                    let view = lb.view(set);
                    let ago = view.oldest().map(|t| adv_core::leaderboard::short_duration(now - t));
                    let wait = view.next_refresh(now).map(|t| adv_core::leaderboard::wait_duration(t - now));
                    self.emit(Event::Notice(format!(
                        "{set} leaderboards were updated {} ago; AoC asks for at most one refresh every 15 min (next in {})",
                        ago.unwrap_or_else(|| "moments".into()),
                        wait.unwrap_or_else(|| "a moment".into()),
                    )));
                }
                return;
            }
        }
        if !self.has_token() {
            self.report_auth();
            return;
        }
        write(&self.shared.leaderboards).status.insert(set, ProgressStatus::Loading);
        self.lb_changed();
        let me = self.clone();
        tokio::spawn(async move { me.fetch_leaderboards(set, manual).await });
    }

    /// The list, then each board's standings for `set`, one at a time (the provider throttles
    /// and debounces each).
    async fn fetch_leaderboards(&self, set: u32, manual: bool) {
        let boards = match self.provider.memberships().await {
            Ok((m, at)) => {
                self.auth_ok();
                let boards = m.boards.clone();
                write(&self.shared.leaderboards).memberships = Some((m, at));
                self.lb_changed();
                boards
            }
            Err(e) => {
                write(&self.shared.leaderboards).status.insert(set, ProgressStatus::Failed(e.to_string()));
                self.lb_changed();
                self.lb_error(&e, manual, "leaderboards");
                return;
            }
        };
        for b in boards {
            let key = (set, b.id.clone());
            match self.provider.leaderboard(set, &b.id).await {
                Ok(data) => {
                    let mut lb = write(&self.shared.leaderboards);
                    lb.errors.remove(&key);
                    lb.boards.insert(key, data);
                }
                Err(e) => {
                    let auth = matches!(e, ProviderError::NotAuthenticated | ProviderError::SessionExpired);
                    write(&self.shared.leaderboards).errors.insert(key, e.to_string());
                    self.lb_error(&e, manual, &b.name);
                    if auth {
                        break;
                    }
                }
            }
            self.lb_changed();
        }
        write(&self.shared.leaderboards).status.remove(&set);
        self.lb_changed();
    }

    fn lb_error(&self, e: &ProviderError, manual: bool, what: &str) {
        match e {
            ProviderError::NotAuthenticated | ProviderError::SessionExpired => self.report_auth(),
            _ if manual => self.emit(Event::Error(format!("{what}: {e}"))),
            _ => {}
        }
    }

    fn join_leaderboard(self: &Arc<Self>, code: String, set: u32) {
        if self.offline {
            self.emit(Event::Notice("offline: joining is disabled".into()));
            return;
        }
        if !self.has_token() {
            self.report_auth();
            return;
        }
        write(&self.shared.leaderboards).joining = true;
        self.lb_changed();
        let me = self.clone();
        tokio::spawn(async move {
            let res = me.provider.join_leaderboard(&code).await;
            {
                let mut lb = write(&me.shared.leaderboards);
                lb.joining = false;
                // The provider re-fetched the list; pick it up whatever the outcome.
                if let Some(m) = me.provider.cached_memberships() {
                    lb.memberships = Some(m);
                }
            }
            match res {
                Ok(b) => {
                    me.auth_ok();
                    me.emit(Event::Notice(format!("joined {}", b.name)));
                    // The new board has no standings yet, so this fetches them.
                    me.view_leaderboards(set, false);
                }
                Err(ProviderError::NotAuthenticated | ProviderError::SessionExpired) => me.report_auth(),
                Err(e) => me.emit(Event::Error(format!("join leaderboard: {e}"))),
            }
            me.lb_changed();
        });
    }

    fn open(self: &Arc<Self>, id: PuzzleId, restoring: bool) {
        if self.shared.slot(&id).is_some() {
            self.emit(Event::SessionChanged(id));
            return;
        }
        let locked = !self.provider.is_unlocked(&id, Utc::now());
        let user = SampleSet::load(&self.user_samples_path(&id)).unwrap_or_else(|e| {
            self.emit(Event::Error(format!("sample overrides: {e}")));
            SampleSet::default()
        });
        let reg = self.registry();
        let mut selected = BTreeMap::new();
        {
            let st = lock(&self.st);
            self.fix_selection(&reg, &st.state, &id, &mut selected);
        }
        let session = PuzzleSession {
            id: id.clone(),
            description: None,
            samples: SampleSet::merged(&SampleSet::default(), &user),
            input_shape: None,
            has_real_input: self.input_path(&id).is_file(),
            selected,
            runs: BTreeMap::new(),
            last_error: None,
        };
        let slot = Slot { session, gens: HashMap::new(), scene_cache: HashMap::new() };
        write(&self.shared.sessions).insert(id.clone(), Arc::new(Mutex::new(slot)));
        write(&self.shared.tabs).push(id.clone());
        if !restoring {
            self.sync_tabs_to_state();
        }
        self.emit(Event::SessionChanged(id.clone()));
        self.request_progress(id.set, false);

        let me = self.clone();
        tokio::spawn(async move {
            me.refresh_input_info(&id).await;
            if !locked && !me.offline {
                me.load_description(&id, false).await;
            }
            me.eager_run(&id);
        });
    }

    fn close(&self, id: &PuzzleId) {
        self.cancel_where(|k| &k.0 == id);
        let removed = write(&self.shared.sessions).remove(id).is_some();
        write(&self.shared.tabs).retain(|t| t != id);
        if removed {
            self.sync_tabs_to_state();
            self.emit(Event::SessionChanged(id.clone()));
        }
    }

    fn cancel_where(&self, pred: impl Fn(&BatchKey) -> bool) {
        let st = lock(&self.st);
        for (_, (_, cancel)) in st.batches.iter().filter(|(k, _)| pred(k)) {
            let _ = cancel.send(true);
        }
    }

    /// Re-read the cached input's existence and shape.
    async fn refresh_input_info(&self, id: &PuzzleId) {
        let Ok(text) = tokio::fs::read_to_string(self.input_path(id)).await else { return };
        let shape = adv_core::shape::sniff(&text);
        self.update_session(id, |s| {
            s.has_real_input = true;
            s.input_shape = Some(shape);
        });
    }

    /// Remember the title and any accepted answers shown in a description. Returns whether the
    /// tree needs a rebuild.
    fn learn(&self, d: &PuzzleDescription) -> bool {
        let mut st = lock(&self.st);
        let mut changed = st.titles.insert(d.id.clone(), d.title.clone()).as_ref() != Some(&d.title);
        for p in &d.parts {
            let Some(answer) = p.answer.as_deref().map(str::trim).filter(|a| !a.is_empty()) else { continue };
            let part = d.id.part(p.part);
            if !st.state.is_solved(&part) {
                st.state.solved.insert(part.to_string(), answer.to_string());
                st.dirty = true;
                changed = true;
            }
        }
        drop(st);
        self.save_notify.notify_one();
        changed
    }

    async fn load_description(&self, id: &PuzzleId, refresh: bool) -> Option<PuzzleDescription> {
        match self.provider.description(id, refresh).await {
            Ok(d) => {
                let mut tree_changed = self.learn(&d);
                if self.provider.has_cached_description(id) {
                    tree_changed |= lock(&self.st).downloaded.insert(id.clone());
                }
                let user = SampleSet::load(&self.user_samples_path(id)).unwrap_or_default();
                // Carry results over by sample identity (a re-fetch may add or drop samples).
                let old_extracted = self.extracted_samples(id);
                self.update_session(id, |s| {
                    s.samples = SampleSet::merged(&d.samples, &user);
                    s.description = Some(d.clone());
                    s.last_error = None;
                });
                let old = SampleSet::merge(&old_extracted, &user);
                let new = SampleSet::merge(&d.samples, &user);
                if old != new {
                    self.remap_runs(id, &old, &new, &Remap::default());
                }
                if tree_changed {
                    self.rebuild_tree();
                }
                Some(d)
            }
            Err(e) => {
                self.provider_error(Some(id), "description", e);
                None
            }
        }
    }

    /// Titles from descriptions already in the provider cache (no network for cached pages).
    fn load_cached_titles(self: &Arc<Self>) {
        if self.offline {
            return;
        }
        let now = Utc::now();
        let ids: Vec<PuzzleId> = read(&self.shared.tree)
            .sets
            .iter()
            .flat_map(|s| s.puzzles.iter())
            .filter(|p| !p.locked)
            .map(|p| p.id.clone())
            .filter(|id| self.provider.is_unlocked(id, now))
            .filter(|id| lock(&self.st).downloaded.contains(id))
            .collect();
        if ids.is_empty() {
            return;
        }
        let me = self.clone();
        tokio::spawn(async move {
            let mut changed = false;
            for id in ids {
                if let Ok(d) = me.provider.description(&id, false).await {
                    changed |= me.learn(&d);
                }
            }
            if changed {
                me.rebuild_tree();
            }
        });
    }

    // ---------------------------------------------------------------- progress fetching

    /// The user wants `set`'s progress (opened a puzzle, selected the set, refreshed, submitted).
    /// Without `force`, a set that already has data (cached or fetched) is left alone, and an
    /// unknown one is fetched at most once per run. With `force` it is always re-fetched with
    /// `refresh_progress`. Either way the job goes to the **front** of the queue and the set shows
    /// `Loading` right away. Never offline.
    pub(crate) fn request_progress(self: &Arc<Self>, set: u32, force: bool) {
        if self.offline {
            return;
        }
        {
            let mut st = lock(&self.st);
            if !force && (st.progress.contains_key(&set) || !st.progress_requested.insert(set)) {
                return;
            }
        }
        if self.enqueue(FetchJob { set, force, daily: false, proactive: false }, true) {
            lock(&self.st).status.insert(set, ProgressStatus::Loading);
            self.rebuild_tree();
        }
    }

    /// Queue a fetch unless an equivalent one is in flight (a queued job for the same set is
    /// merged into the new one and moved). Returns whether anything was queued.
    fn enqueue(&self, mut job: FetchJob, front: bool) -> bool {
        {
            let mut st = lock(&self.st);
            if st.in_flight.is_some_and(|f| f.set == job.set && (f.force || !job.force) && (f.daily || !job.daily)) {
                return false;
            }
            if let Some(pos) = st.queue.iter().position(|j| j.set == job.set) {
                let old = st.queue.remove(pos).expect("position is valid");
                job.force |= old.force;
                job.daily |= old.daily;
                job.proactive &= old.proactive;
            }
            if front {
                st.queue.push_front(job);
            } else {
                st.queue.push_back(job);
            }
        }
        self.fetch_notify.notify_one();
        true
    }

    /// Startup (and after a login): fetch every set the cache knows nothing about, newest first,
    /// and once per local day force-refresh the newest set (new puzzles appear there; a new set
    /// is revealed by `provider.sets(now)`). Without a token: one `AuthRequired`, sets stay
    /// `Unknown`, and the daily check waits for a login.
    pub(crate) fn proactive_fetches(self: &Arc<Self>) {
        if self.offline {
            return;
        }
        let mut sets = self.provider.sets(Utc::now());
        sets.sort_unstable_by(|a, b| b.cmp(a));
        sets.dedup();
        let Some(&newest) = sets.first() else { return };
        let today = chrono::Local::now().date_naive();
        let (daily, missing) = {
            let st = lock(&self.st);
            let daily = st.state.last_new_challenge_check != Some(today);
            let missing: Vec<u32> = sets.iter().copied().filter(|s| !st.progress.contains_key(s)).collect();
            (daily, missing)
        };
        if !daily && missing.is_empty() {
            return;
        }
        let me = self.clone();
        tokio::spawn(async move {
            let probe = me.clone();
            if !tokio::task::spawn_blocking(move || probe.has_token()).await.unwrap_or(false) {
                me.report_auth();
                return;
            }
            if daily {
                me.enqueue(FetchJob { set: newest, force: true, daily: true, proactive: true }, false);
            }
            for set in missing.into_iter().filter(|s| !(daily && *s == newest)) {
                let fresh = lock(&me.st).progress_requested.insert(set);
                if fresh {
                    me.enqueue(FetchJob { set, force: false, daily: false, proactive: true }, false);
                }
            }
        });
    }

    /// Runs queued progress fetches one at a time (the provider throttles anyway, and this keeps
    /// the order: user requests first, then the startup fetches newest first).
    async fn fetch_worker(self: Arc<Self>) {
        loop {
            let job = {
                let mut st = lock(&self.st);
                let job = st.queue.pop_front();
                st.in_flight = job;
                job
            };
            match job {
                Some(job) => {
                    self.run_fetch(job).await;
                    lock(&self.st).in_flight = None;
                }
                None => self.fetch_notify.notified().await,
            }
        }
    }

    async fn run_fetch(&self, job: FetchJob) {
        let set = job.set;
        let has_token = {
            let store = self.store.clone();
            let service = self.service();
            tokio::task::spawn_blocking(move || matches!(store.load(&service), Ok(Some(_)))).await.unwrap_or(false)
        };
        if !has_token {
            // Not counted as tried: fetched after a login. The status falls back to Known/Unknown.
            {
                let mut st = lock(&self.st);
                st.progress_requested.remove(&set);
                st.status.remove(&set);
            }
            self.rebuild_tree();
            self.report_auth();
            return;
        }
        lock(&self.st).status.insert(set, ProgressStatus::Loading);
        self.rebuild_tree();
        let res = if job.force { self.provider.refresh_progress(set).await } else { self.provider.progress(set).await };
        match res {
            Ok(p) => {
                let downloaded: Vec<PuzzleId> = (1..=self.provider.puzzles_in_set(set))
                    .map(|n| PuzzleId { event: self.provider.event(), set, puzzle: n })
                    .filter(|id| self.provider.has_cached_description(id))
                    .collect();
                {
                    let mut st = lock(&self.st);
                    st.progress.insert(set, p);
                    st.fetched_at.insert(set, Utc::now());
                    st.status.remove(&set);
                    st.downloaded.extend(downloaded);
                    if job.daily {
                        st.state.last_new_challenge_check = Some(chrono::Local::now().date_naive());
                        st.dirty = true;
                    }
                }
                if job.daily {
                    self.save_notify.notify_one();
                }
                self.auth_ok();
                // Rebuilding also re-derives the available puzzles (`sets(now)`, `is_unlocked`).
                self.rebuild_tree();
            }
            Err(e) => {
                let drop_rest = job.proactive
                    && matches!(
                        e,
                        ProviderError::Network(_) | ProviderError::SessionExpired | ProviderError::NotAuthenticated
                    );
                {
                    let mut st = lock(&self.st);
                    st.status.insert(set, ProgressStatus::Failed(e.to_string()));
                    if drop_rest {
                        // Don't hammer a down site / dead session: the other startup fetches are
                        // dropped (those sets stay Unknown; select_set or RefreshSet retries).
                        let dropped: Vec<u32> = st.queue.iter().filter(|j| j.proactive).map(|j| j.set).collect();
                        st.queue.retain(|j| !j.proactive);
                        for s in dropped {
                            st.progress_requested.remove(&s);
                        }
                    }
                }
                self.rebuild_tree();
                self.provider_error(None, &format!("progress {set}"), e);
            }
        }
    }

    /// The input text for a real run: the provider (fetching if needed) or, offline, the cache.
    async fn get_input(&self, id: &PuzzleId) -> Option<String> {
        let text = if self.offline {
            match tokio::fs::read_to_string(self.input_path(id)).await {
                Ok(t) => t,
                Err(_) => {
                    self.emit(Event::Error(format!("{id}: no cached input (offline)")));
                    return None;
                }
            }
        } else {
            match self.provider.input(id).await {
                Ok(t) => t,
                Err(e) => {
                    self.provider_error(Some(id), "input", e);
                    return None;
                }
            }
        };
        let shape = adv_core::shape::sniff(&text);
        self.update_session(id, |s| {
            s.has_real_input = true;
            s.input_shape = Some(shape);
        });
        Some(text)
    }

    /// The real-input knowledge for `part`: submission history, else the description's
    /// accepted answer.
    pub fn real_expected(&self, part: &PartRef) -> Expected {
        let mut e = lock(&self.st).state.expected_real(part);
        if e.correct.is_none()
            && let Some(slot) = self.shared.slot(&part.puzzle)
        {
            let g = lock(&slot);
            e.correct = g
                .session
                .description
                .as_ref()
                .and_then(|d| d.parts.iter().find(|p| p.part == part.part))
                .and_then(|p| p.answer.clone());
        }
        e
    }

    /// Samples of the part the user is working on: the **first** unsolved, visible part that has a
    /// selected solution (parts are solved in order, so an unsolved part 1 comes before part 2);
    /// if every such part is solved, the highest one with a selected solution.
    fn eager_run(self: &Arc<Self>, id: &PuzzleId) {
        let Some(slot) = self.shared.slot(id) else { return };
        let (parts, visible) = {
            let g = lock(&slot);
            let parts: Vec<u8> = g.session.selected.keys().copied().collect();
            (parts, g.session.description.as_ref().map(|_| g.session.visible_parts()))
        };
        let part = {
            let st = lock(&self.st);
            parts
                .iter()
                .copied()
                .find(|p| !st.state.is_solved(&id.part(*p)) && visible.is_none_or(|v| *p <= v))
                .or(parts.iter().copied().max())
        };
        if let Some(p) = part {
            self.run_samples(&id.part(p), None, None);
        }
    }

    fn resolve_solution(&self, part: &PartRef, explicit: Option<SolutionId>) -> Option<SolutionRef> {
        let Some(slot) = self.shared.slot(&part.puzzle) else {
            self.emit(Event::Error(format!("{} is not open", part.puzzle)));
            return None;
        };
        let chosen = explicit.or_else(|| lock(&slot).session.selected.get(&part.part).cloned());
        let Some(id) = chosen else {
            self.emit(Event::Notice(format!("no solution for {part}")));
            return None;
        };
        let found = self.registry().get(&id).cloned();
        if found.is_none() {
            self.emit(Event::Error(format!("unknown solution {id}")));
        }
        found
    }

    pub fn run_samples(self: &Arc<Self>, part: &PartRef, solution: Option<SolutionId>, sample: Option<usize>) {
        let Some(sol) = self.resolve_solution(part, solution) else { return };
        let Some(slot) = self.shared.slot(&part.puzzle) else { return };
        let samples = lock(&slot).session.samples.for_part(part.part);
        if samples.is_empty() {
            self.emit(Event::Notice(format!("no samples for {part}")));
            return;
        }
        let chosen: Vec<PartSample> = match sample {
            Some(i) => match samples.into_iter().find(|s| s.index == i) {
                Some(s) => vec![s],
                None => {
                    self.emit(Event::Error(format!("{part} has no sample #{i}")));
                    return;
                }
            },
            None => {
                // Drop records of samples that no longer apply to this part.
                let live: BTreeSet<usize> = samples.iter().map(|s| s.index).collect();
                lock(&slot).session.runs.retain(|(p, k), _| {
                    !(*p == part.part
                        && k.solution == sol.id
                        && matches!(k.input, InputKindKey::Sample(i) if !live.contains(&i)))
                });
                samples
            }
        };
        let items = chosen
            .into_iter()
            .map(|s| RunItem {
                key: RunKey { solution: sol.id.clone(), input: InputKindKey::Sample(s.index) },
                text: s.input,
                expected: Some(Expected { correct: s.expected, ..Default::default() }),
            })
            .collect();
        self.start_batch(part.clone(), sol, items, self.project().config.sample_verbosity);
    }

    fn run_real(self: &Arc<Self>, part: PartRef, solution: Option<SolutionId>) {
        let Some(sol) = self.resolve_solution(&part, solution) else { return };
        let me = self.clone();
        tokio::spawn(async move {
            let Some(text) = me.get_input(&part.puzzle).await else { return };
            let key = RunKey { solution: sol.id.clone(), input: InputKindKey::Real };
            let verbosity = me.project().config.real_verbosity;
            me.start_batch(part, sol, vec![RunItem { key, text, expected: None }], verbosity);
        });
    }

    /// Register fresh run records for `items` (cancelling whatever ran in those slots) and spawn
    /// one task that runs them in order.
    pub fn start_batch(self: &Arc<Self>, part: PartRef, sol: SolutionRef, items: Vec<RunItem>, verbosity: u8) {
        let Some(slot) = self.shared.slot(&part.puzzle) else { return };
        let (cancel_tx, cancel_rx) = watch::channel(false);
        let cancel_tx = Arc::new(cancel_tx);
        let generation = {
            let mut st = lock(&self.st);
            st.next_gen += 1;
            let generation = st.next_gen;
            let mut g = lock(&slot);
            for it in &items {
                let bk = (part.puzzle.clone(), part.part, it.key.clone());
                if let Some((_, old)) = st.batches.insert(bk, (generation, cancel_tx.clone())) {
                    let _ = old.send(true);
                }
                let sk = (part.part, it.key.clone());
                g.gens.insert(sk.clone(), generation);
                g.scene_cache.remove(&sk);
                g.session.runs.insert(sk, RunRecord::new(it.key.clone(), self.kinds.clone()));
            }
            generation
        };
        self.emit(Event::SessionChanged(part.puzzle.clone()));
        tokio::spawn(runs::batch(self.clone(), part, sol, items, generation, cancel_rx, verbosity));
    }

    /// Forget the cancel switches of a finished batch.
    pub fn batch_done(&self, part: &PartRef, keys: &[RunKey], generation: u64) {
        let mut st = lock(&self.st);
        for k in keys {
            let bk = (part.puzzle.clone(), part.part, k.clone());
            if st.batches.get(&bk).is_some_and(|(g, _)| *g == generation) {
                st.batches.remove(&bk);
            }
        }
    }

    /// Recompute the tree badge of one (part, solution) after a sample run finished.
    pub fn sample_finished(&self, part: &PartRef, solution: &SolutionId) {
        let Some(slot) = self.shared.slot(&part.puzzle) else { return };
        let verdict = {
            let g = lock(&slot);
            tree::aggregate(
                g.session
                    .runs_for(part.part)
                    .filter(|r| &r.key.solution == solution && matches!(r.key.input, InputKindKey::Sample(_)))
                    .filter_map(|r| r.verdict.as_ref()),
            )
        };
        {
            let mut st = lock(&self.st);
            let key = (part.clone(), solution.clone());
            if st.sample_verdicts.get(&key) == verdict.as_ref() {
                return;
            }
            match verdict {
                Some(v) => st.sample_verdicts.insert(key, v),
                None => st.sample_verdicts.remove(&key),
            };
        }
        self.rebuild_tree();
    }

    fn pick(self: &Arc<Self>, part: PartRef, solution: SolutionId) {
        if !self.registry().candidates(&part).iter().any(|c| c.id == solution) {
            self.emit(Event::Error(format!("{solution} does not solve {part}")));
            return;
        }
        if self.shared.slot(&part.puzzle).is_none() {
            self.emit(Event::Error(format!("{} is not open", part.puzzle)));
            return;
        }
        self.update_session(&part.puzzle, |s| {
            s.selected.insert(part.part, solution.clone());
        });
        self.with_state(|s| s.set_last_solution(&part, solution));
        self.run_samples(&part, None, None);
    }

    /// The fetched samples the session's merged list was built from (none before the
    /// description is loaded, or when the puzzle is not open).
    fn extracted_samples(&self, id: &PuzzleId) -> SampleSet {
        self.shared
            .slot(id)
            .and_then(|slot| lock(&slot).session.description.as_ref().map(|d| d.samples.clone()))
            .unwrap_or_default()
    }

    /// Edit the user samples file (`f(user, extracted)`), save it, refresh the session's merged
    /// samples and carry the run results over. Nothing is run.
    fn edit_samples(
        self: &Arc<Self>,
        id: &PuzzleId,
        f: impl FnOnce(&mut SampleSet, &SampleSet) -> Result<Remap, String>,
    ) {
        let path = self.user_samples_path(id);
        let mut user = match SampleSet::load(&path) {
            Ok(u) => u,
            Err(e) => {
                self.emit(Event::Error(format!("sample overrides: {e}")));
                return;
            }
        };
        let extracted = self.extracted_samples(id);
        let old = SampleSet::merge(&extracted, &user);
        let remap = match f(&mut user, &extracted) {
            Ok(r) => r,
            Err(msg) => {
                self.emit(Event::Error(format!("{id}: {msg}")));
                return;
            }
        };
        if let Err(e) = user.save(&path) {
            self.emit(Event::Error(format!("saving {}: {e}", path.display())));
            return;
        }
        let new = SampleSet::merge(&extracted, &user);
        self.update_session(id, |s| s.samples = new.set.clone());
        self.remap_runs(id, &old, &new, &remap);
    }

    /// Move sample run records from the `old` merged list's indices to `new`'s (by identity):
    /// a record whose sample is gone or no longer applies to its part is dropped; one whose input
    /// changed is marked stale; one whose expected answer changed is judged again. Records that
    /// were running and have to move are cancelled. Updates the tree badges.
    fn remap_runs(&self, id: &PuzzleId, old: &Merged, new: &Merged, remap: &Remap) {
        let Some(slot) = self.shared.slot(id) else { return };
        let map = old.index_map(new, remap);
        let mut touched: BTreeSet<(u8, SolutionId)> = BTreeSet::new();
        let mut cancel: Vec<SlotKey> = Vec::new();
        {
            let mut g = lock(&slot);
            let Slot { session, gens, scene_cache } = &mut *g;
            let keys: Vec<SlotKey> =
                session.runs.keys().filter(|(_, k)| matches!(k.input, InputKindKey::Sample(_))).cloned().collect();
            let mut moved = Vec::new();
            for key in keys {
                let (part, InputKindKey::Sample(i)) = (key.0, &key.1.input) else { continue };
                let i = *i;
                touched.insert((part, key.1.solution.clone()));
                let Some(mut rec) = session.runs.remove(&key) else { continue };
                let generation = gens.remove(&key);
                let scene = scene_cache.remove(&key);
                let target = map.get(i).copied().flatten().filter(|n| new.set.samples[*n].applies(part));
                let Some(n) = target else {
                    if rec.running {
                        cancel.push(key);
                    }
                    continue;
                };
                let (before, after) = (&old.set.samples[i], &new.set.samples[n]);
                let mut keep_gen = true;
                if n != i && rec.running {
                    // The in-flight run reports to the old slot; stop it.
                    cancel.push(key.clone());
                    rec.running = false;
                    rec.outcome = Some(RunOutcome {
                        status: RunStatus::Cancelled,
                        answer: None,
                        duration: std::time::Duration::ZERO,
                    });
                    rec.verdict = None;
                    keep_gen = false;
                }
                if before.hash() != after.hash() {
                    rec.stale = true;
                }
                if before.expected_for(part) != after.expected_for(part)
                    && !rec.running
                    && let Some(o) = &rec.outcome
                    && matches!(o.status, RunStatus::Exited { .. })
                {
                    let expected =
                        Expected { correct: after.expected_for(part).map(str::to_string), ..Default::default() };
                    rec.verdict = Some(judge(o.answer.as_deref(), &expected));
                }
                let new_key = (part, RunKey { solution: key.1.solution.clone(), input: InputKindKey::Sample(n) });
                rec.key = new_key.1.clone();
                moved.push((new_key, rec, generation.filter(|_| keep_gen), scene.filter(|_| keep_gen)));
            }
            for (k, rec, generation, scene) in moved {
                if let Some(gn) = generation {
                    gens.insert(k.clone(), gn);
                }
                if let Some(sc) = scene {
                    scene_cache.insert(k.clone(), sc);
                }
                session.runs.insert(k, rec);
            }
        }
        if !cancel.is_empty() {
            let st = lock(&self.st);
            for (part, key) in &cancel {
                if let Some((_, c)) = st.batches.get(&(id.clone(), *part, key.clone())) {
                    let _ = c.send(true);
                }
            }
        }
        self.emit(Event::SessionChanged(id.clone()));
        for (part, sol) in touched {
            self.sample_finished(&id.part(part), &sol);
        }
    }

    /// "Find samples" ([`Command::FindSamples`]): ask the configured LLM command about the
    /// description and add what it finds (see [`crate::ai`]). One request per puzzle at a time.
    async fn find_samples(self: Arc<Self>, id: PuzzleId) {
        let Some(desc) = self.shared.slot(&id).and_then(|slot| lock(&slot).session.description.clone()) else {
            self.emit(Event::Error(format!("{id}: open the puzzle and fetch its description first")));
            return;
        };
        if !lock(&self.st).finding_samples.insert(id.clone()) {
            self.emit(Event::Notice(format!("{id}: already looking for samples")));
            return;
        }
        let argv = self.project().config.ai.command.clone();
        let program = argv.first().cloned().unwrap_or_default();
        self.emit(Event::Notice(format!("{id}: asking `{program}` for samples…")));
        let result = match crate::ai::ask(&argv, &crate::ai::prompt(&desc)).await {
            Ok(stdout) => crate::ai::parse_reply(&stdout),
            Err(e) => Err(e),
        };
        lock(&self.st).finding_samples.remove(&id);
        let found = match result {
            Ok(f) => f,
            Err(e) => {
                self.emit(Event::Error(format!("{id}: {e}")));
                return;
            }
        };
        let (samples, dropped) = crate::ai::validate(found, &desc);
        let (mut added, mut extended, mut derived) = (0, 0, 0);
        for mut s in samples {
            // Decide against the current merged list; the edit looks the entry up again.
            let current = self.shared.slot(&id).map(|slot| lock(&slot).session.samples.clone()).unwrap_or_default();
            let hash = s.hash();
            let existing = current.samples.iter().find(|m| m.hash() == hash);
            // A worked-out answer never replaces one that is already there (stated, or yours).
            if s.source == SampleSource::AiDerived
                && let Some(e) = existing
            {
                s.expected.retain(|p, _| e.expected_for(*p).is_none());
                if s.expected.is_empty() {
                    continue;
                }
            }
            // An input that is already there only gets its answers updated (`set_sample` merges
            // by input); skip the save when that would change nothing.
            let new = existing.is_none();
            if let Some(e) = existing
                && !adv_core::samples::overlay(&mut e.clone(), &s)
            {
                continue;
            }
            if s.source == SampleSource::AiDerived {
                derived += 1;
            }
            self.edit_samples(&id, move |user, ex| user.set_sample(ex, None, s));
            if new { added += 1 } else { extended += 1 }
        }
        let mut msg = match (added, extended) {
            (0, 0) => format!("{id}: no new samples found"),
            (a, 0) => format!("{id}: added {a} sample{}", plural(a)),
            (0, e) => format!("{id}: added answers to {e} existing sample{}", plural(e)),
            (a, e) => format!("{id}: added {a} sample{}, answers to {e} more", plural(a)),
        };
        if derived > 0 {
            msg.push_str(&format!(
                "; {derived} with answers worked out from the rules (not stated in the text, marked ≈): check them"
            ));
        }
        if dropped > 0 {
            msg.push_str(&format!(" ({dropped} suggestion{} not found in the text, skipped)", plural(dropped)));
        }
        self.emit(Event::Notice(msg));
    }

    async fn submit(self: Arc<Self>, part: PartRef, answer: String) {
        let answer = answer.trim().to_string();
        match judge(Some(&answer), &self.real_expected(&part)) {
            Verdict::KnownWrong { reason } => {
                self.emit(Event::Error(format!("not submitting {answer:?} for {part}: {reason}")));
                return;
            }
            Verdict::Fail { expected } => {
                self.emit(Event::Error(format!(
                    "not submitting {answer:?} for {part}: the accepted answer is {expected:?}"
                )));
                return;
            }
            Verdict::Pass => {
                self.emit(Event::Notice(format!("{part}: {answer:?} was already accepted; not submitting")));
                return;
            }
            Verdict::NoAnswer => {
                self.emit(Event::Error(format!("{part}: empty answer")));
                return;
            }
            Verdict::Unknown => {}
        }
        if self.offline {
            self.emit(Event::Error("offline: submitting is disabled".into()));
            return;
        }
        let outcome = match self.provider.submit(&part, &answer).await {
            Ok(o) => o,
            Err(e) => return self.provider_error(Some(&part.puzzle), "submit", e),
        };
        self.auth_ok();
        let result = match &outcome {
            SubmitOutcome::Correct => SubmissionResult::Correct,
            SubmitOutcome::Wrong { hint: Some(adv_core::provider::Hint::TooHigh), .. } => SubmissionResult::TooHigh,
            SubmitOutcome::Wrong { hint: Some(adv_core::provider::Hint::TooLow), .. } => SubmissionResult::TooLow,
            SubmitOutcome::Wrong { hint: None, .. } => SubmissionResult::Wrong,
            SubmitOutcome::RateLimited { .. } => SubmissionResult::RateLimited,
            SubmitOutcome::WrongLevel => SubmissionResult::WrongLevel,
        };
        let correct = result == SubmissionResult::Correct;
        self.with_state(|s| {
            s.record_submission(&part, Submission { answer: answer.clone(), at: Utc::now(), result: result.clone() });
            if correct {
                s.cursor = Some(part.clone());
            }
        });
        self.emit(Event::Submitted { part: part.clone(), answer, outcome: outcome.clone() });
        if matches!(outcome, SubmitOutcome::Correct | SubmitOutcome::WrongLevel) {
            if self.shared.slot(&part.puzzle).is_some() {
                self.load_description(&part.puzzle, true).await;
            }
            self.request_progress(part.puzzle.set, true);
            self.rebuild_tree();
        }
    }

    async fn fetch(self: Arc<Self>, id: PuzzleId) {
        if self.offline {
            self.emit(Event::Error("offline: fetching is disabled".into()));
            return;
        }
        if !self.provider.is_unlocked(&id, Utc::now()) {
            self.emit(Event::Notice(format!("{id} is still locked")));
            return;
        }
        if self.load_description(&id, true).await.is_some() && self.get_input(&id).await.is_some() {
            self.auth_ok();
            self.emit(Event::Notice(format!("{id}: description and input fetched")));
        }
    }

    async fn scaffold(self: Arc<Self>, req: ScaffoldRequest) {
        let project = self.project();
        let template = req.template.clone();
        let res = tokio::task::spawn_blocking(move || adv_core::scaffold::scaffold(&project, &req)).await;
        match res {
            Ok(Ok(dir)) => {
                self.with_state(|s| s.record_scaffold(&template, &dir));
                self.emit(Event::Scaffolded { dir });
                self.known_solutions_changed();
            }
            Ok(Err(e)) => self.emit(Event::Error(format!("scaffold: {e}"))),
            Err(e) => self.emit(Event::Error(format!("scaffold: {e}"))),
        }
    }

    /// "Open folder": remember the solution in `dir`, or every solution below it.
    async fn add_solutions(self: Arc<Self>, dir: PathBuf) {
        let scan_dir = dir.clone();
        let found = tokio::task::spawn_blocking(move || adv_core::registry::scan(&scan_dir)).await.unwrap_or_default();
        if found.is_empty() {
            return self.emit(Event::NoSolutionsFound(dir));
        }
        let added = self.with_state(|s| found.iter().filter(|d| s.remember_solution(d)).count());
        let msg = match (found.len(), added) {
            (_, 0) => format!("{}: already known", dir.display()),
            (1, _) => format!("added the solution in {}", found[0].display()),
            (n, a) if a == n => format!("added {n} solutions from {}", dir.display()),
            (n, a) => format!("added {a} new of {n} solutions in {}", dir.display()),
        };
        self.emit(Event::Notice(msg));
        if added > 0 {
            self.known_solutions_changed();
        }
    }

    /// Re-read the configuration levels. On success the new-solution defaults, the watcher and
    /// discovery follow the new configuration (returns `true`); on failure an error is emitted
    /// and the previous configuration stays. Provider settings (`aoc.*`) are fixed at start.
    fn reload_config(&self) -> bool {
        let mut project = self.project();
        let before = project.config.clone();
        if let Err(e) = project.reload() {
            self.emit(Event::Error(format!("configuration not reloaded: {e}")));
            return false;
        }
        let aoc_changed = project.config.aoc != before.aoc;
        *write(&self.shared.project) = project;
        if aoc_changed {
            self.emit(Event::Notice("Advent of Code settings (aoc.*) take effect after a restart".into()));
        }
        self.known_solutions_changed();
        true
    }

    /// Forget the remembered solutions at or below `dir` (nothing is deleted).
    fn forget_solutions(&self, dir: &std::path::Path) {
        let forgot = self.with_state(|s| {
            let gone: Vec<PathBuf> = s.known_solutions.iter().filter(|k| k.starts_with(dir)).cloned().collect();
            for k in &gone {
                s.forget_solution(k);
            }
            gone.len()
        });
        if forgot == 0 {
            return self.emit(Event::Error(format!("{} is not a remembered solution", dir.display())));
        }
        self.emit(Event::Notice(match forgot {
            1 => format!("forgot {}", dir.display()),
            n => format!("forgot {n} solutions in {}", dir.display()),
        }));
        self.known_solutions_changed();
    }

    /// The remembered solutions or new-solution defaults changed: refresh the defaults, watch the
    /// new directories and rediscover.
    fn known_solutions_changed(&self) {
        let defaults = NewSolutionDefaults::from_state(&self.project(), &lock(&self.st).state);
        *write(&self.shared.new_solution) = defaults;
        self.start_watcher();
        self.rediscover();
    }

    /// (Re)start the file watcher on [`Project::discovery_roots`].
    fn start_watcher(&self) {
        let Some(tx) = lock(&self.watch_tx).clone() else { return };
        let project = self.project();
        let roots = project.discovery_roots(&lock(&self.st).state);
        let config = WatchConfig { roots, ..Default::default() };
        // Drop the old watcher first so two never report the same change.
        lock(&self.watcher).take();
        match Watcher::start(config, (*self.registry()).clone(), tx) {
            Ok(w) => *lock(&self.watcher) = Some(w),
            Err(e) => self.emit(Event::Error(format!("watcher: {e} (live re-runs disabled)"))),
        }
    }

    async fn login(self: Arc<Self>, token: String) {
        let service = self.service();
        let capture = Capture { inner: self.validator.clone(), user: Mutex::new(None) };
        let res = adv_auth::login_with_token(&*self.store, &capture, &service, &token, &SaveTarget::Keyring).await;
        let res = match res {
            // Validated, but there is no usable keyring: fall back to the token file.
            Err(AuthError::Keyring(_)) => {
                let user = lock(&capture.user).clone().flatten();
                let token = adv_auth::normalize_token(&token);
                self.store.save(&service, &token, &SaveTarget::File(None)).map(|_| user)
            }
            other => other,
        };
        match res {
            Ok(user) => {
                {
                    let mut st = lock(&self.st);
                    st.auth_reported = false;
                }
                self.emit(Event::LoggedIn { user });
                let open = self.open_ids();
                for set in open.iter().map(|id| id.set).collect::<BTreeSet<_>>() {
                    self.request_progress(set, true);
                }
                // Whatever the startup could not fetch without a token (missing sets, daily check).
                self.proactive_fetches();
                let now = Utc::now();
                for id in open {
                    let missing = self.shared.slot(&id).is_some_and(|s| lock(&s).session.description.is_none());
                    if missing && self.provider.is_unlocked(&id, now) {
                        self.load_description(&id, false).await;
                    }
                }
            }
            Err(e) => self.emit(Event::Error(format!("login failed: {e}"))),
        }
    }

    // ---------------------------------------------------------------- discovery & watcher

    fn rediscover(&self) {
        let project = self.project();
        let roots = project.discovery_roots(&lock(&self.st).state);
        let reg = Registry::discover(&project.root, &roots);
        let new_errors: Vec<String> = {
            let mut st = lock(&self.st);
            let current: HashSet<String> = reg.errors.iter().map(|(p, e)| format!("{}: {e}", p.display())).collect();
            let fresh = current.difference(&st.reported_manifest_errors).cloned().collect();
            st.reported_manifest_errors = current;
            fresh
        };
        for e in new_errors {
            self.emit(Event::Error(e));
        }
        if let Some(w) = lock(&self.watcher).as_ref() {
            w.set_registry(reg.clone());
        }
        let reg = Arc::new(reg);
        *write(&self.shared.registry) = reg.clone();
        let sessions: Vec<(PuzzleId, Arc<Mutex<Slot>>)> =
            read(&self.shared.sessions).iter().map(|(k, v)| (k.clone(), v.clone())).collect();
        for (id, slot) in sessions {
            let changed = {
                let st = lock(&self.st);
                let mut g = lock(&slot);
                self.fix_selection(&reg, &st.state, &id, &mut g.session.selected)
            };
            if changed {
                self.emit(Event::SessionChanged(id));
            }
        }
        self.rebuild_tree();
    }

    fn on_watch(self: &Arc<Self>, ev: WatchEvent) {
        match ev {
            WatchEvent::SolutionsChanged(ids) => {
                let sessions: Vec<(PuzzleId, Arc<Mutex<Slot>>)> =
                    read(&self.shared.sessions).iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                for (id, slot) in sessions {
                    let parts: Vec<u8> =
                        lock(&slot).session.selected.iter().filter(|(_, s)| ids.contains(s)).map(|(p, _)| *p).collect();
                    for p in parts {
                        self.run_samples(&id.part(p), None, None);
                    }
                }
            }
            WatchEvent::ManifestsChanged => self.rediscover(),
            WatchEvent::Error(e) => self.emit(Event::Error(format!("watcher: {e}"))),
        }
    }
}

/// Records the user name a validator returned, so the keyring fallback can report it.
struct Capture {
    inner: Arc<dyn TokenValidator>,
    user: Mutex<Option<Option<String>>>,
}

#[async_trait::async_trait]
impl TokenValidator for Capture {
    async fn validate(&self, token: &str) -> Result<Option<String>, AuthError> {
        let user = self.inner.validate(token).await?;
        *lock(&self.user) = Some(user.clone());
        Ok(user)
    }
}

/// The engine's main loop (runs inside `block_on` on the background thread).
pub(crate) async fn run(inner: Arc<Inner>, mut rx: mpsc::UnboundedReceiver<Msg>) {
    let (wtx, mut wrx) = mpsc::unbounded_channel();
    *lock(&inner.watch_tx) = Some(wtx.clone());
    inner.start_watcher();
    let saver = {
        let me = inner.clone();
        tokio::spawn(async move {
            loop {
                me.save_notify.notified().await;
                tokio::time::sleep(SAVE_DEBOUNCE).await;
                me.save_now();
            }
        })
    };
    let fetcher = tokio::spawn(inner.clone().fetch_worker());
    inner.load_cached_titles();
    inner.proactive_fetches();

    loop {
        tokio::select! {
            m = rx.recv() => match m {
                Some(Msg::Cmd(c)) => inner.command(c),
                Some(Msg::WantProgress(set)) => inner.request_progress(set, false),
                Some(Msg::Shutdown) | None => break,
            },
            Some(w) = wrx.recv() => inner.on_watch(w),
        }
    }

    saver.abort();
    fetcher.abort();
    inner.cancel_where(|_| true);
    lock(&inner.watcher).take();
    lock(&inner.watch_tx).take();
    drop(wtx);
    inner.save_now();
}

/// "s" unless `n == 1`.
fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}
