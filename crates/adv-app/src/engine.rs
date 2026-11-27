//! The background engine: command handling, provider calls, discovery, watcher and state.
//!
//! Lock order (never acquire in the other direction): `Inner::st` → a session `Slot` → the
//! `Shared` UI locks (`tree`, `tabs`, `sessions`, `registry`, `events`). Nothing is held across
//! an `.await`.

use crate::runs::{self, RunItem};
use crate::tree::{self, TreeInputs};
use crate::{AppOptions, Command, Event, InputKindKey, PuzzleSession, RunKey, RunRecord, Scene, Services, TreeModel};
use adv_auth::{AuthError, SaveTarget, TokenValidator};
use adv_core::provider::{Provider, ProviderError, PuzzleDescription, SetProgress, SubmitOutcome};
use adv_core::run::Runner;
use adv_core::samples::{Sample, SampleSet};
use adv_core::scaffold::ScaffoldRequest;
use adv_core::state::{State, Submission, SubmissionResult};
use adv_core::verdict::{Expected, Verdict, judge};
use adv_core::{PartRef, Project, PuzzleId, Registry, SolutionId, SolutionRef};
use adv_watch::{WatchConfig, WatchEvent, Watcher};
use chrono::Utc;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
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

struct EngineState {
    state: State,
    dirty: bool,
    /// In-flight batches per run slot: (generation, cancel switch).
    batches: HashMap<BatchKey, (u64, Arc<watch::Sender<bool>>)>,
    next_gen: u64,
    progress: HashMap<u32, SetProgress>,
    progress_requested: HashSet<u32>,
    titles: HashMap<PuzzleId, String>,
    sample_verdicts: HashMap<(PartRef, SolutionId), Verdict>,
    /// `AuthRequired` was emitted and nothing has fixed it since.
    auth_reported: bool,
    reported_manifest_errors: HashSet<String>,
}

pub(crate) struct Inner {
    pub shared: Arc<Shared>,
    pub project: Project,
    provider: Arc<dyn Provider>,
    validator: Arc<dyn TokenValidator>,
    store: Arc<dyn adv_auth::CredentialStore>,
    pub kinds: adv_viz::KindRegistry,
    offline: bool,
    pub runner: Runner,
    st: Mutex<EngineState>,
    watcher: Mutex<Option<Watcher>>,
    save_notify: Notify,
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
        let registry = Registry::discover(&project.root, &project.solution_roots());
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
        });
        let (tx, rx) = mpsc::unbounded_channel();
        let inner = Arc::new(Inner {
            shared: shared.clone(),
            runner: Runner::new(project.root.clone()),
            project,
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
                progress: HashMap::new(),
                progress_requested: HashSet::new(),
                titles: HashMap::new(),
                sample_verdicts: HashMap::new(),
                auth_reported: false,
                reported_manifest_errors: reported,
            }),
            watcher: Mutex::new(None),
            save_notify: Notify::new(),
        });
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

    fn user_samples_path(&self, id: &PuzzleId) -> PathBuf {
        self.project.puzzle_dir(&self.project.puzzles_dir(), id).join("samples.toml")
    }

    /// The provider cache's input file (`.adv/cache/<event>/<set>/<puzzle:02>/input.txt`).
    fn input_path(&self, id: &PuzzleId) -> PathBuf {
        self.project.puzzle_dir(&self.project.cache_dir(), id).join("input.txt")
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
        if let Err(e) = snapshot.save(&self.project.state_path()) {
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
            ProviderError::NotAuthenticated | ProviderError::SessionExpired => {
                let first = !std::mem::replace(&mut lock(&self.st).auth_reported, true);
                if first {
                    self.emit(Event::AuthRequired);
                }
            }
            ProviderError::Locked(_) => self.emit(Event::Notice(msg)),
            _ => self.emit(Event::Error(msg)),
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
            Command::Refresh => {
                self.rediscover();
                for set in self.open_ids().iter().map(|id| id.set).collect::<BTreeSet<_>>() {
                    self.want_progress(set, true);
                }
            }
            // Placeholder until WP 6a implements the cache-aware refresh (spinner + forced fetch).
            Command::RefreshSet(set) => self.want_progress(set, true),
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
            Command::SetSample { part, index, sample } => {
                let sample = Sample { source: adv_core::samples::SampleSource::User, ..sample };
                self.edit_samples(&part, move |v| {
                    match index {
                        Some(i) if i < v.len() => v[i] = sample,
                        _ => v.push(sample),
                    }
                    Ok(())
                })
            }
            Command::RemoveSample { part, index } => self.edit_samples(&part, move |v| {
                if index < v.len() {
                    v.remove(index);
                    Ok(())
                } else {
                    Err(format!("no sample #{index} to remove"))
                }
            }),
            Command::Scaffold(req) => {
                let me = self.clone();
                tokio::spawn(async move { me.scaffold(req).await });
            }
            Command::Login { token } => {
                let me = self.clone();
                tokio::spawn(async move { me.login(token).await });
            }
        }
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
        self.want_progress(id.set, false);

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
                let tree_changed = self.learn(&d);
                let user = SampleSet::load(&self.user_samples_path(id)).unwrap_or_default();
                self.update_session(id, |s| {
                    s.samples = SampleSet::merged(&d.samples, &user);
                    s.description = Some(d.clone());
                    s.last_error = None;
                });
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
            .filter(|id| self.project.puzzle_dir(&self.project.cache_dir(), id).join("description.html").is_file())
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

    /// Fetch progress for `set` in the background: at most once per set per run unless
    /// `force`, never offline, and only when a token is available.
    fn want_progress(self: &Arc<Self>, set: u32, force: bool) {
        if self.offline {
            return;
        }
        {
            let mut st = lock(&self.st);
            if !st.progress_requested.insert(set) && !force {
                return;
            }
        }
        let me = self.clone();
        tokio::spawn(async move {
            let probe = me.clone();
            let has_token = tokio::task::spawn_blocking(move || probe.has_token()).await.unwrap_or(false);
            if !has_token {
                // Not counted: try again after a login.
                lock(&me.st).progress_requested.remove(&set);
                return;
            }
            match me.provider.progress(set).await {
                Ok(p) => {
                    lock(&me.st).progress.insert(set, p);
                    me.rebuild_tree();
                }
                Err(e) => me.provider_error(None, &format!("progress {set}"), e),
            }
        });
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
        let samples = lock(&slot).session.samples.for_part(part.part).to_vec();
        if samples.is_empty() {
            self.emit(Event::Notice(format!("no samples for {part}")));
            return;
        }
        let indices: Vec<usize> = match sample {
            Some(i) if i < samples.len() => vec![i],
            Some(i) => {
                self.emit(Event::Error(format!("{part} has no sample #{i}")));
                return;
            }
            None => {
                // Drop records of samples that no longer exist.
                let n = samples.len();
                lock(&slot).session.runs.retain(|(p, k), _| {
                    !(*p == part.part && k.solution == sol.id && matches!(k.input, InputKindKey::Sample(i) if i >= n))
                });
                (0..n).collect()
            }
        };
        let items = indices
            .into_iter()
            .map(|i| RunItem {
                key: RunKey { solution: sol.id.clone(), input: InputKindKey::Sample(i) },
                text: samples[i].input.clone(),
                expected: Some(Expected { correct: samples[i].expected.clone(), ..Default::default() }),
            })
            .collect();
        self.start_batch(part.clone(), sol, items, self.project.config.sample_verbosity);
    }

    fn run_real(self: &Arc<Self>, part: PartRef, solution: Option<SolutionId>) {
        let Some(sol) = self.resolve_solution(&part, solution) else { return };
        let me = self.clone();
        tokio::spawn(async move {
            let Some(text) = me.get_input(&part.puzzle).await else { return };
            let key = RunKey { solution: sol.id.clone(), input: InputKindKey::Real };
            let verbosity = me.project.config.real_verbosity;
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

    /// Edit the user overrides of one part (seeded from the session's merged samples on the
    /// first edit), reload the session's samples and re-run them.
    fn edit_samples(self: &Arc<Self>, part: &PartRef, f: impl FnOnce(&mut Vec<Sample>) -> Result<(), String>) {
        let path = self.user_samples_path(&part.puzzle);
        let mut user = match SampleSet::load(&path) {
            Ok(u) => u,
            Err(e) => {
                self.emit(Event::Error(format!("sample overrides: {e}")));
                return;
            }
        };
        let slot = self.shared.slot(&part.puzzle);
        if user.for_part(part.part).is_empty()
            && let Some(slot) = &slot
        {
            *user.for_part_mut(part.part) = lock(slot).session.samples.for_part(part.part).to_vec();
        }
        if let Err(msg) = f(user.for_part_mut(part.part)) {
            self.emit(Event::Error(format!("{part}: {msg}")));
            return;
        }
        if let Err(e) = user.save(&path) {
            self.emit(Event::Error(format!("saving {}: {e}", path.display())));
            return;
        }
        if slot.is_some() {
            self.update_session(&part.puzzle, |s| {
                let extracted = s.description.as_ref().map(|d| d.samples.clone()).unwrap_or_default();
                s.samples = SampleSet::merged(&extracted, &user);
            });
            self.run_samples(part, None, None);
        }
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
            self.want_progress(part.puzzle.set, true);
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
        let project = self.project.clone();
        let res = tokio::task::spawn_blocking(move || adv_core::scaffold::scaffold(&project, &req)).await;
        match res {
            Ok(Ok(dir)) => {
                self.emit(Event::Scaffolded { dir });
                self.rediscover();
            }
            Ok(Err(e)) => self.emit(Event::Error(format!("scaffold: {e}"))),
            Err(e) => self.emit(Event::Error(format!("scaffold: {e}"))),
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
                    self.want_progress(set, true);
                }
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
        let reg = Registry::discover(&self.project.root, &self.project.solution_roots());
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
    let config = WatchConfig { roots: inner.project.solution_roots(), ..Default::default() };
    match Watcher::start(config, (*inner.registry()).clone(), wtx.clone()) {
        Ok(w) => *lock(&inner.watcher) = Some(w),
        Err(e) => inner.emit(Event::Error(format!("watcher: {e} (live re-runs disabled)"))),
    }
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
    inner.load_cached_titles();

    loop {
        tokio::select! {
            m = rx.recv() => match m {
                Some(Msg::Cmd(c)) => inner.command(c),
                Some(Msg::WantProgress(set)) => inner.want_progress(set, false),
                Some(Msg::Shutdown) | None => break,
            },
            Some(w) = wrx.recv() => inner.on_watch(w),
        }
    }

    saver.abort();
    inner.cancel_where(|_| true);
    lock(&inner.watcher).take();
    drop(wtx);
    inner.save_now();
}
