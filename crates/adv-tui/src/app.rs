//! UI state ([`App`]), the actions that change it and the pure [`update`] function.
//!
//! Nothing here touches the terminal or the engine directly: engine reads go through snapshots
//! ([`TabSnapshot`], [`App::tree`]) refreshed by [`App::sync`], and engine writes are queued as
//! [`Effect`]s that the event loop executes.

use crate::list::{self, ListUi, RowKey};
use crate::modal::{LbModal, Modal, ModalResult, SampleForm, ScaffoldForm, YearPicker};
use adv_app::{
    AppCore, Command, Event, InputKindKey, LeaderboardsView, ProgressStatus, PuzzleSession, RunKey, RunRecord,
    TreeModel,
};
use adv_core::provider::{Hint, PuzzleDescription, SubmitOutcome};
use adv_core::run::RunOutcome;
use adv_core::samples::{Sample, SampleSet, SampleSource};
use adv_core::state::State;
use adv_core::verdict::Verdict;
use adv_core::{PartRef, PuzzleId, SolutionId};
use adv_viz_tui::{TuiCtx, TuiRegistry};
use chrono::{DateTime, Utc};
use crossterm::event::{KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::layout::{Position, Rect};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::time::{Duration, Instant};

/// Playback speeds (frames per second) selectable with `+`/`-`.
pub const SPEEDS: [u32; 7] = [1, 2, 5, 10, 20, 30, 60];
/// Index of the default speed (10 fps).
pub const DEFAULT_SPEED: usize = 3;
/// Lines moved by PgUp/PgDn.
pub const PAGE: i32 = 10;

/// Sub-views of a puzzle tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum View {
    Description,
    Output,
    Log,
    Runs,
}

impl View {
    pub const ALL: [View; 4] = [View::Description, View::Output, View::Log, View::Runs];
    pub fn index(self) -> usize {
        Self::ALL.iter().position(|v| *v == self).unwrap_or(0)
    }
    pub fn title(self) -> &'static str {
        match self {
            View::Description => "Description",
            View::Output => "Output",
            View::Log => "Log",
            View::Runs => "Runs",
        }
    }
    pub fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % 4]
    }
    pub fn prev(self) -> Self {
        Self::ALL[(self.index() + 3) % 4]
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    Tree,
    Pane,
}

/// Something the event loop must do outside the pure state machine.
#[derive(Debug)]
pub enum Effect {
    Send(Command),
    /// `core.select_set(set)` (progress fetch for a browsed set).
    SelectSet(u32),
    /// Suspend the TUI and edit this sample in `$EDITOR`, then send `SetSample`.
    EditExternal {
        part: PartRef,
        index: Option<usize>,
        sample: Sample,
    },
}

/// Inputs of [`update`]: raw terminal/engine input plus the semantic actions keys map to.
#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)] // transient values; `Core` carries an engine event as is
pub enum Action {
    Key(KeyEvent),
    Mouse(MouseEvent),
    Resize,
    Tick(Instant),
    Core(Event),
    ModalKey(KeyEvent),
    Quit,
    Help,
    // puzzle list (left pane)
    TreeMove(i32),
    /// Collapse a multi-solution day (on a solution row: go to its day).
    TreeCollapse,
    /// Expand a multi-solution day (when expanded: move into its solutions).
    TreeExpand,
    Activate,
    /// Show the year `n` steps away: positive = newer (`>`), negative = older (`<`).
    YearStep(i32),
    /// Open the year picker (`y`).
    YearPicker,
    /// Show this year.
    SetYear(u32),
    /// Re-fetch the shown year's progress and puzzles (`u`, F5, click `⟳`): `RefreshSet`.
    RefreshYear,
    /// Show the private leaderboards of the shown year (`L`).
    Leaderboards,
    // focus / tabs / views
    FocusTree,
    FocusPane,
    SetView(View),
    NextView,
    PrevView,
    NextTab,
    PrevTab,
    CloseTab,
    // scrolling
    Scroll {
        dx: i32,
        dy: i32,
    },
    ScrollTop,
    ScrollBottom,
    // timeline
    Scrub(i64),
    ScrubStart,
    /// Jump to the end and follow the live frame again.
    ScrubEnd,
    TogglePlay,
    Speed(i32),
    ToggleCompact,
    CycleViewFocus,
    // run selector
    CycleInput(i32),
    TogglePart,
    // engine commands
    RunSamples,
    RunReal,
    Submit,
    PickSolution,
    Fetch,
    NewSolution,
    // runs view
    RunsMove(i32),
    RunSelected,
    EditSample,
    AddSample,
    RemoveSample,
    /// Back to the fetched samples (confirm first: it drops your edits of them).
    ResetSamples,
    /// Ask the LLM (`ai.command`) for the samples in the description.
    FindSamples,
}

/// The bottom-line message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Status {
    pub text: String,
    pub error: bool,
}

/// Clickable regions recorded by the last draw (for mouse handling).
#[derive(Debug, Clone, Default)]
pub struct Hits {
    /// Inner area of the list pane (row 0 = `list.offset`).
    pub tree: Rect,
    /// The `◂` / `▸` arrows and the year label in the list pane's title.
    pub year_prev: Option<Rect>,
    pub year_next: Option<Rect>,
    pub year_label: Option<Rect>,
    /// The `⟳` refresh button in the list title.
    pub year_refresh: Option<Rect>,
    /// Rows of the year picker: (area, index into `YearPicker::visible`).
    pub year_rows: Vec<(Rect, usize)>,
    pub pane: Rect,
    pub tabs: Vec<(Rect, usize)>,
    pub views: Vec<(Rect, View)>,
    pub content: Rect,
    pub timeline: Option<Rect>,
    pub sel_part: Option<Rect>,
    pub sel_solution: Option<Rect>,
    pub sel_inputs: Vec<(Rect, InputKindKey)>,
    pub runs_rows: Vec<(Rect, usize)>,
}

fn hit(r: Rect, m: &MouseEvent) -> bool {
    r.contains(Position { x: m.column, y: m.row })
}

/// UI summary of one run (cheap to keep per frame; refreshed incrementally).
#[derive(Debug, Clone)]
pub struct RunSummary {
    pub key: RunKey,
    pub running: bool,
    pub verdict: Option<Verdict>,
    pub outcome: Option<RunOutcome>,
    pub started_at: DateTime<Utc>,
    /// Completed frames.
    pub frames: usize,
    pub first_available: usize,
    /// Labelled frames `(index, label)`, sorted.
    pub labels: Vec<(usize, String)>,
    pub log_len: usize,
    pub build_len: usize,
    /// The sample's input changed since this run ([`RunRecord::stale`]).
    pub stale: bool,
}

impl RunSummary {
    pub fn new(r: &RunRecord) -> Self {
        let mut s = Self {
            key: r.key.clone(),
            running: r.running,
            verdict: None,
            outcome: None,
            started_at: r.started_at,
            frames: 0,
            first_available: 0,
            labels: Vec::new(),
            log_len: 0,
            build_len: 0,
            stale: false,
        };
        s.update(r);
        s
    }

    /// Refresh from the record; frame labels are read incrementally.
    pub fn update(&mut self, r: &RunRecord) {
        self.running = r.running;
        self.stale = r.stale;
        self.verdict = r.verdict.clone();
        self.outcome = r.outcome.clone();
        let len = r.timeline.len();
        if len < self.frames {
            self.frames = 0;
            self.labels.clear();
        }
        for i in self.frames..len {
            if let Some(l) = r.timeline.frame_label(i) {
                self.labels.push((i, l.to_string()));
            }
        }
        self.frames = len;
        self.first_available = r.timeline.first_available().min(len);
        self.log_len = r.log.len();
        self.build_len = r.build_log.len();
    }
}

/// What the UI keeps of a [`PuzzleSession`].
#[derive(Debug, Clone, Default)]
pub struct TabSnapshot {
    pub loaded: bool,
    pub description: Option<PuzzleDescription>,
    pub samples: SampleSet,
    pub has_real_input: bool,
    pub selected: BTreeMap<u8, SolutionId>,
    pub runs: BTreeMap<(u8, RunKey), RunSummary>,
    pub last_error: Option<String>,
    pub visible_parts: u8,
}

impl TabSnapshot {
    pub fn from_session(s: &PuzzleSession) -> Self {
        let mut snap = Self::default();
        snap.refresh(s);
        snap
    }

    pub fn refresh(&mut self, s: &PuzzleSession) {
        self.loaded = true;
        let stamp = |d: &Option<PuzzleDescription>| d.as_ref().map(|d| (d.fetched_at, d.parts.len()));
        if stamp(&self.description) != stamp(&s.description) {
            self.description = s.description.clone();
        }
        if self.samples != s.samples {
            self.samples = s.samples.clone();
        }
        self.has_real_input = s.has_real_input;
        self.selected = s.selected.clone();
        self.last_error = s.last_error.clone();
        self.visible_parts = s.visible_parts();
        self.runs.retain(|k, _| s.runs.contains_key(k));
        for (k, r) in &s.runs {
            match self.runs.get_mut(k) {
                Some(sum) if sum.started_at == r.started_at => sum.update(r),
                _ => {
                    self.runs.insert(k.clone(), RunSummary::new(r));
                }
            }
        }
    }

    pub fn title(&self) -> Option<&str> {
        self.description.as_ref().map(|d| d.title.as_str())
    }
}

/// One open puzzle tab and its UI state.
#[derive(Debug)]
pub struct TabState {
    pub id: PuzzleId,
    pub snap: TabSnapshot,
    pub view: View,
    /// Explicit part (`t`); `None` = the part of the latest run.
    pub part: Option<u8>,
    /// Explicit input (`i`, Runs view); `None` = automatic (latest real run, else the first
    /// running / failing sample, else sample 1).
    pub input: Option<InputKindKey>,
    /// Scrubbed frame; `None` = follow the live frame.
    pub scrub: Option<usize>,
    pub playing: bool,
    /// The run the scrub state belongs to (reset when it changes or restarts).
    pub shown: Option<(u8, RunKey, DateTime<Utc>)>,
    /// One render context per view id.
    pub ctxs: BTreeMap<String, TuiCtx>,
    /// Compact-grid override applied to every view of the tab (`c`).
    pub compact: Option<bool>,
    pub focused_view: Option<String>,
    /// View ids of the last drawn scene (in declaration order).
    pub view_ids: Vec<String>,
    pub desc_scroll: u16,
    /// `None` = follow the tail.
    pub log_scroll: Option<u16>,
    /// Largest log scroll at the last draw.
    pub log_max: u16,
    pub runs_cursor: usize,
}

impl TabState {
    pub fn new(id: PuzzleId) -> Self {
        Self {
            id,
            snap: TabSnapshot::default(),
            view: View::Output,
            part: None,
            input: None,
            scrub: None,
            playing: false,
            shown: None,
            ctxs: BTreeMap::new(),
            compact: None,
            focused_view: None,
            view_ids: Vec::new(),
            desc_scroll: 0,
            log_scroll: None,
            log_max: 0,
            runs_cursor: 0,
        }
    }

    /// The part the tab shows, when it knows one: explicit (`t`, a run) or the part of the
    /// latest run. This is the list row's part override.
    pub fn shown_part(&self) -> Option<u8> {
        self.part.or_else(|| self.snap.runs.iter().max_by_key(|(_, r)| r.started_at).map(|((p, _), _)| *p))
    }

    /// The part the run selector shows.
    pub fn current_part(&self) -> u8 {
        self.shown_part().unwrap_or(1)
    }

    pub fn part_ref(&self) -> PartRef {
        self.id.part(self.current_part())
    }

    /// The solution the selector shows for `part`: the session's selection, else any run's.
    pub fn solution_for(&self, part: u8) -> Option<SolutionId> {
        self.snap
            .selected
            .get(&part)
            .cloned()
            .or_else(|| self.snap.runs.keys().find(|(p, _)| *p == part).map(|(_, k)| k.solution.clone()))
    }

    /// Selectable inputs for `part`: every sample, then the real input.
    pub fn inputs(&self, part: u8) -> Vec<InputKindKey> {
        self.snap
            .samples
            .for_part(part)
            .iter()
            .map(|s| InputKindKey::Sample(s.index))
            .chain([InputKindKey::Real])
            .collect()
    }

    /// Merged index of the `pos`-th sample (0-based) of `part`.
    pub fn sample_index(&self, part: u8, pos: usize) -> Option<usize> {
        self.snap.samples.for_part(part).get(pos).map(|s| s.index)
    }

    pub fn current_input(&self, part: u8, sol: &SolutionId) -> InputKindKey {
        if let Some(i) = &self.input {
            return i.clone();
        }
        let runs: Vec<&RunSummary> =
            self.snap.runs.iter().filter(|((p, k), _)| *p == part && &k.solution == sol).map(|(_, r)| r).collect();
        let latest_sample =
            runs.iter().filter(|r| matches!(r.key.input, InputKindKey::Sample(_))).map(|r| r.started_at).max();
        if let Some(real) = runs.iter().find(|r| r.key.input == InputKindKey::Real)
            && latest_sample.is_none_or(|t| real.started_at >= t)
        {
            return InputKindKey::Real;
        }
        let mut samples: Vec<&&RunSummary> =
            runs.iter().filter(|r| matches!(r.key.input, InputKindKey::Sample(_))).collect();
        samples.sort_by_key(|r| r.key.input.clone());
        if let Some(r) = samples.iter().find(|r| r.running) {
            return r.key.input.clone();
        }
        if let Some(r) = samples.iter().find(|r| !matches!(r.verdict, Some(Verdict::Pass))) {
            return r.key.input.clone();
        }
        InputKindKey::Sample(self.sample_index(part, 0).unwrap_or(0))
    }

    /// `(part, key)` of the run the Output/Log views show.
    pub fn current_key(&self) -> Option<(u8, RunKey)> {
        let part = self.current_part();
        let solution = self.solution_for(part)?;
        let input = self.current_input(part, &solution);
        Some((part, RunKey { solution, input }))
    }

    pub fn current_run(&self) -> Option<&RunSummary> {
        let k = self.current_key()?;
        self.snap.runs.get(&k)
    }

    /// Reset the scrubber when the shown run changes (another key, or a restart).
    pub fn sync_shown(&mut self) {
        let cur = self.current_key().map(|(p, k)| {
            let at = self.snap.runs.get(&(p, k.clone())).map(|r| r.started_at).unwrap_or_default();
            (p, k, at)
        });
        if cur != self.shown {
            self.shown = cur;
            self.scrub = None;
            self.playing = false;
        }
    }

    /// `(len, current index)` for the timeline bar.
    pub fn timeline_pos(&self) -> (usize, usize) {
        let len = self.current_run().map_or(0, |r| r.frames);
        (len, self.scrub.unwrap_or(len.saturating_sub(1)).min(len.saturating_sub(1)))
    }

    /// Whether the timeline follows the live frame.
    pub fn following(&self) -> bool {
        self.scrub.is_none()
    }

    pub fn any_running(&self) -> bool {
        self.snap.runs.values().any(|r| r.running)
    }

    /// The scroll target of the Output view: the focused view, else the first one.
    pub fn focused_ctx(&mut self) -> Option<&mut TuiCtx> {
        let id = self.focused_view.clone().or_else(|| self.view_ids.first().cloned())?;
        Some(self.ctxs.entry(id).or_default())
    }
}

/// The whole UI state.
pub struct App {
    pub tree: TreeModel,
    /// The left pane: one year, one row per day.
    pub list: ListUi,
    pub tabs: Vec<TabState>,
    pub active: usize,
    pub focus: Focus,
    pub modal: Option<Modal>,
    pub status: Option<Status>,
    pub effects: Vec<Effect>,
    pub quit: bool,
    /// Something changed since the last draw.
    pub dirty: bool,
    /// Index into [`SPEEDS`].
    pub speed: usize,
    pub parts_per_puzzle: u8,
    /// Event id for scaffolding and login (`aoc`).
    pub event: String,
    /// Title of the tree pane (provider event label).
    pub event_label: String,
    pub templates: Vec<String>,
    /// Remembered new-solution template and folder.
    pub new_solution: adv_app::NewSolutionDefaults,
    /// `$VISUAL`/`$EDITOR` for sample editing; `None` = the in-app editor.
    pub editor: Option<String>,
    pub tui: TuiRegistry,
    /// `.adv/state.toml` as of the last reload (known answers for the Runs view).
    pub state: Option<State>,
    pub hits: Hits,
    /// Puzzle to open and focus on the first tree load (its year is the default year).
    pub initial_open: Option<PuzzleId>,
    pub pending_open: HashSet<PuzzleId>,
    pub pending_close: HashSet<PuzzleId>,
    pub pending_login: bool,
    pub selected_sets: HashSet<u32>,
    pub tree_initialized: bool,
    pub tree_dirty: bool,
    pub tabs_dirty: bool,
    pub state_dirty: bool,
    pub sessions_dirty: HashSet<PuzzleId>,
    pub last_step: Option<Instant>,
    pub last_live_redraw: Option<Instant>,
    /// Spinner frame (index into [`SPINNER`]), advanced by `Tick` while a set is `Loading`.
    pub spin: usize,
    pub last_spin: Option<Instant>,
    /// The leaderboards shown by the open [`Modal::Leaderboards`] (refreshed by `sync`).
    pub leaderboards: Option<LeaderboardsView>,
    pub lb_dirty: bool,
}

/// Braille spinner frames shown while a set's progress is `Loading`.
pub const SPINNER: [&str; 10] = ["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];
/// Time per spinner frame.
pub const SPIN_INTERVAL: Duration = Duration::from_millis(100);

impl App {
    pub fn new(tui: TuiRegistry, parts_per_puzzle: u8) -> Self {
        Self {
            tree: TreeModel::default(),
            list: ListUi::default(),
            tabs: Vec::new(),
            active: 0,
            focus: Focus::Tree,
            modal: None,
            status: None,
            effects: Vec::new(),
            quit: false,
            dirty: true,
            speed: DEFAULT_SPEED,
            parts_per_puzzle,
            event: adv_core::EventId::AOC.to_string(),
            event_label: "Advent of Code".into(),
            templates: Vec::new(),
            new_solution: Default::default(),
            editor: None,
            tui,
            state: None,
            hits: Hits::default(),
            initial_open: None,
            pending_open: HashSet::new(),
            pending_close: HashSet::new(),
            pending_login: false,
            selected_sets: HashSet::new(),
            tree_initialized: false,
            tree_dirty: true,
            tabs_dirty: true,
            state_dirty: true,
            sessions_dirty: HashSet::new(),
            last_step: None,
            last_live_redraw: None,
            spin: 0,
            last_spin: None,
            leaderboards: None,
            lb_dirty: false,
        }
    }

    pub fn take_effects(&mut self) -> Vec<Effect> {
        std::mem::take(&mut self.effects)
    }

    pub fn send(&mut self, cmd: Command) {
        self.effects.push(Effect::Send(cmd));
    }

    pub fn notice(&mut self, text: impl Into<String>) {
        self.status = Some(Status { text: text.into(), error: false });
    }

    pub fn error(&mut self, text: impl Into<String>) {
        self.status = Some(Status { text: text.into(), error: true });
    }

    pub fn tab(&self) -> Option<&TabState> {
        self.tabs.get(self.active)
    }

    pub fn tab_mut(&mut self) -> Option<&mut TabState> {
        self.tabs.get_mut(self.active)
    }

    /// The current spinner frame.
    pub fn spinner(&self) -> &'static str {
        SPINNER[self.spin % SPINNER.len()]
    }

    /// Progress status of a set (`Unknown` if it isn't in the tree).
    pub fn set_progress(&self, set: u32) -> ProgressStatus {
        self.tree.sets.iter().find(|s| s.set == set).map(|s| s.progress.clone()).unwrap_or_default()
    }

    pub fn fps(&self) -> u32 {
        SPEEDS[self.speed.min(SPEEDS.len() - 1)]
    }

    /// Ask the engine for a set's progress (once per set).
    pub fn want_set(&mut self, set: u32) {
        if self.selected_sets.insert(set) {
            self.effects.push(Effect::SelectSet(set));
        }
    }

    /// Replace the tree and rebuild the list. On the first non-empty tree, the cursor goes to
    /// the `initial_open` puzzle.
    pub fn set_tree(&mut self, tree: TreeModel) {
        self.tree = tree;
        if let Some(Modal::Years(p)) = &mut self.modal {
            p.set_items(adv_app::days::sets(&self.tree));
        }
        self.rebuild_list();
        if !self.tree_initialized && !self.tree.sets.is_empty() {
            self.tree_initialized = true;
            if let Some(id) = self.initial_open.clone() {
                self.list.focus(&RowKey::Day(id));
            }
        }
    }

    /// Recompute the list: the year (the user's choice, else the year of `initial_open`, else
    /// [`adv_app::days::default_set`]'s fallbacks) and its rows, with each open tab's part as
    /// the row's part override. Asks the engine for the shown year's progress.
    pub fn rebuild_list(&mut self) {
        let overrides: HashMap<PuzzleId, u8> =
            self.tabs.iter().filter_map(|t| t.shown_part().map(|p| (t.id.clone(), p))).collect();
        let fallback = self.initial_open.as_ref().map(|p| p.set);
        self.list.rebuild(&self.tree, fallback, &overrides);
        if let Some(set) = self.list.set {
            self.want_set(set);
        }
    }

    /// Show `set` in the list (the user's choice for this session).
    pub fn set_year(&mut self, set: u32) {
        if self.list.set != Some(set) {
            self.list.cursor = 0;
            self.list.rows.clear();
        }
        self.list.chosen = Some(set);
        self.rebuild_list();
    }

    /// Reconcile the tab list with the engine's open sessions (in engine order), keeping tabs
    /// opened/closed locally whose command the engine has not processed yet.
    pub fn set_tab_ids(&mut self, ids: Vec<PuzzleId>) {
        let active_id = self.tab().map(|t| t.id.clone());
        self.pending_open.retain(|p| !ids.contains(p));
        self.pending_close.retain(|p| ids.contains(p));
        let mut old: Vec<TabState> = std::mem::take(&mut self.tabs);
        let mut take =
            |id: &PuzzleId, sessions_dirty: &mut HashSet<PuzzleId>| match old.iter().position(|t| &t.id == id) {
                Some(i) => old.remove(i),
                None => {
                    sessions_dirty.insert(id.clone());
                    TabState::new(id.clone())
                }
            };
        let mut tabs = Vec::new();
        for id in ids.iter().filter(|id| !self.pending_close.contains(id)) {
            tabs.push(take(id, &mut self.sessions_dirty));
        }
        let pending: Vec<PuzzleId> = self.pending_open.iter().cloned().collect();
        for id in pending {
            if !tabs.iter().any(|t| t.id == id) {
                tabs.push(take(&id, &mut self.sessions_dirty));
            }
        }
        self.tabs = tabs;
        self.active = active_id
            .and_then(|id| self.tabs.iter().position(|t| t.id == id))
            .unwrap_or(self.active)
            .min(self.tabs.len().saturating_sub(1));
        self.rebuild_list();
    }

    /// Refresh snapshots from the engine (only what events marked dirty).
    pub fn sync(&mut self, core: &AppCore) {
        if self.tree_dirty {
            self.tree_dirty = false;
            self.set_tree(core.tree());
            self.templates = core.templates();
            self.new_solution = core.new_solution_defaults();
        }
        if self.tabs_dirty {
            self.tabs_dirty = false;
            self.set_tab_ids(core.open_sessions());
        }
        if !self.sessions_dirty.is_empty() {
            let dirty = std::mem::take(&mut self.sessions_dirty);
            for tab in self.tabs.iter_mut().filter(|t| dirty.contains(&t.id)) {
                core.with_session(&tab.id, |s| tab.snap.refresh(s));
                tab.sync_shown();
            }
            // The latest run's part is the list row's override.
            self.rebuild_list();
            self.dirty = true;
        }
        if self.state_dirty {
            self.state_dirty = false;
            self.state = State::load(&core.project().state_path()).ok();
        }
        if self.lb_dirty {
            self.lb_dirty = false;
            self.leaderboards = self.lb_set().map(|set| core.leaderboards(set));
            self.dirty = true;
        }
    }

    /// The year of the open leaderboard overlay.
    pub fn lb_set(&self) -> Option<u32> {
        match &self.modal {
            Some(Modal::Leaderboards(m)) => Some(m.set),
            _ => None,
        }
    }

    /// Open the leaderboard overlay on `set` (or move it there) and ask the engine to load it.
    pub fn show_leaderboards(&mut self, set: u32) {
        match &mut self.modal {
            Some(Modal::Leaderboards(m)) => {
                if m.set != set {
                    *m = LbModal { join: m.join.take(), ..LbModal::new(set) };
                }
            }
            _ => self.modal = Some(Modal::Leaderboards(LbModal::new(set))),
        }
        if self.leaderboards.as_ref().is_some_and(|v| v.set != set) {
            self.leaderboards = None;
        }
        self.lb_dirty = true;
        self.send(Command::ViewLeaderboards(set));
    }

    /// Open (or focus) a puzzle tab.
    pub fn open_puzzle(&mut self, id: PuzzleId) {
        self.want_set(id.set);
        match self.tabs.iter().position(|t| t.id == id) {
            Some(i) => self.active = i,
            None => {
                self.pending_close.remove(&id);
                self.pending_open.insert(id.clone());
                self.tabs.push(TabState::new(id.clone()));
                self.active = self.tabs.len() - 1;
                self.send(Command::Open(id));
            }
        }
    }

    pub fn open_login(&mut self) {
        self.pending_login = false;
        self.modal =
            Some(Modal::Login { instructions: adv_auth::manual_instructions(&self.event), token: String::new() });
    }

    /// Fold an engine event into the state (marks what [`sync`](Self::sync) must refresh).
    pub fn on_event(&mut self, ev: Event) {
        self.dirty = true;
        match ev {
            Event::TreeChanged => {
                self.tree_dirty = true;
                self.tabs_dirty = true;
                self.state_dirty = true;
            }
            Event::SessionChanged(id) => {
                self.sessions_dirty.insert(id);
                self.tabs_dirty = true;
            }
            Event::Run { part, .. } => {
                self.sessions_dirty.insert(part.puzzle);
            }
            Event::Submitted { part, answer, outcome } => {
                self.state_dirty = true;
                self.tree_dirty = true;
                // A solved part moves its tab (and so the list row) on to the next part.
                if matches!(outcome, SubmitOutcome::Correct)
                    && part.part < self.parts_per_puzzle
                    && let Some(t) = self.tabs.iter_mut().find(|t| t.id == part.puzzle)
                    && t.current_part() == part.part
                {
                    t.part = Some(part.part + 1);
                    t.input = None;
                    t.runs_cursor = 0;
                    t.sync_shown();
                }
                let (msg, err) = submit_message(&outcome);
                let text = format!("{} part {}: {answer} → {msg}", part.puzzle, part.part);
                self.status = Some(Status { text, error: err });
            }
            Event::Scaffolded { dir } => {
                self.tree_dirty = true;
                self.notice(format!("created {}", dir.display()));
            }
            Event::AuthRequired => {
                if self.modal.is_none() {
                    self.open_login();
                } else if !matches!(self.modal, Some(Modal::Login { .. })) {
                    self.pending_login = true;
                }
            }
            Event::LoggedIn { user } => {
                self.notice(match user {
                    Some(u) => format!("logged in as {u}"),
                    None => "logged in".into(),
                });
            }
            Event::LeaderboardsChanged => self.lb_dirty = true,
            Event::Notice(m) => self.notice(m),
            Event::Error(m) => self.error(m),
            Event::NoSolutionsFound(dir) => self.error(format!("no solutions (adv.toml) found in {}", dir.display())),
        }
    }
}

/// Text for a submit outcome; `true` = shown as an error.
pub fn submit_message(o: &SubmitOutcome) -> (String, bool) {
    let wait = |w: &Option<Duration>| w.map(|d| format!(" (wait {}s)", d.as_secs())).unwrap_or_default();
    match o {
        SubmitOutcome::Correct => ("correct! ★".into(), false),
        SubmitOutcome::Wrong { hint, wait: w } => {
            let h = match hint {
                Some(Hint::TooHigh) => ", too high",
                Some(Hint::TooLow) => ", too low",
                None => "",
            };
            (format!("wrong{h}{}", wait(w)), true)
        }
        SubmitOutcome::RateLimited { wait: w } => (format!("rate limited{}", wait(w)), true),
        SubmitOutcome::WrongLevel => ("not the current level (already solved or locked)".into(), true),
    }
}

/// Map a key to an action given the current focus, view and modal.
pub fn action_for_key(app: &App, k: KeyEvent) -> Option<Action> {
    if k.kind == KeyEventKind::Release {
        return None;
    }
    if app.modal.is_some() {
        return Some(Action::ModalKey(k));
    }
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    let shift = k.modifiers.contains(KeyModifiers::SHIFT);
    // Global keys.
    let global = match k.code {
        KeyCode::Char('c') if ctrl => Some(Action::Quit),
        KeyCode::Left if ctrl => Some(Action::PrevTab),
        KeyCode::Right if ctrl => Some(Action::NextTab),
        KeyCode::Char('q') => Some(Action::Quit),
        KeyCode::Char('?') => Some(Action::Help),
        KeyCode::Tab if app.focus == Focus::Tree => Some(Action::FocusPane),
        KeyCode::Tab => Some(Action::NextView),
        KeyCode::BackTab => Some(Action::PrevView),
        KeyCode::Char(c @ '1'..='4') => Some(Action::SetView(View::ALL[(c as u8 - b'1') as usize])),
        KeyCode::Esc => Some(Action::FocusTree),
        KeyCode::Char('w') => Some(Action::CloseTab),
        KeyCode::Char('r') => Some(Action::RunSamples),
        KeyCode::Char('R') => Some(Action::RunReal),
        KeyCode::Char('S') => Some(Action::Submit),
        KeyCode::Char('p') => Some(Action::PickSolution),
        KeyCode::Char('f') => Some(Action::Fetch),
        KeyCode::Char('n') => Some(Action::NewSolution),
        KeyCode::Char('c') => Some(Action::ToggleCompact),
        KeyCode::Char(' ') => Some(Action::TogglePlay),
        KeyCode::Char('+') | KeyCode::Char('=') => Some(Action::Speed(1)),
        KeyCode::Char('-') => Some(Action::Speed(-1)),
        KeyCode::Char('[') => Some(Action::Scrub(-1)),
        KeyCode::Char(']') => Some(Action::Scrub(1)),
        KeyCode::Char('i') => Some(Action::CycleInput(1)),
        KeyCode::Char('I') => Some(Action::CycleInput(-1)),
        KeyCode::Char('t') => Some(Action::TogglePart),
        KeyCode::Char('v') => Some(Action::CycleViewFocus),
        KeyCode::Char('<') => Some(Action::YearStep(-1)),
        KeyCode::Char('>') => Some(Action::YearStep(1)),
        KeyCode::Char('y') => Some(Action::YearPicker),
        KeyCode::Char('u') | KeyCode::F(5) => Some(Action::RefreshYear),
        KeyCode::Char('L') => Some(Action::Leaderboards),
        _ => None,
    };
    if global.is_some() {
        return global;
    }
    if app.focus == Focus::Tree || app.tabs.is_empty() {
        return match k.code {
            KeyCode::Up | KeyCode::Char('k') => Some(Action::TreeMove(-1)),
            KeyCode::Down | KeyCode::Char('j') => Some(Action::TreeMove(1)),
            KeyCode::PageUp => Some(Action::TreeMove(-PAGE)),
            KeyCode::PageDown => Some(Action::TreeMove(PAGE)),
            KeyCode::Home => Some(Action::TreeMove(i32::MIN)),
            KeyCode::End => Some(Action::TreeMove(i32::MAX)),
            KeyCode::Left | KeyCode::Char('h') => Some(Action::TreeCollapse),
            KeyCode::Right | KeyCode::Char('l') => Some(Action::TreeExpand),
            KeyCode::Enter => Some(Action::Activate),
            _ => None,
        };
    }
    let view = app.tab().map_or(View::Output, |t| t.view);
    let common = match k.code {
        KeyCode::Up => Some(Action::Scroll { dx: 0, dy: -1 }),
        KeyCode::Down => Some(Action::Scroll { dx: 0, dy: 1 }),
        KeyCode::PageUp => Some(Action::Scroll { dx: 0, dy: -PAGE }),
        KeyCode::PageDown => Some(Action::Scroll { dx: 0, dy: PAGE }),
        KeyCode::Enter => Some(Action::RunSamples),
        _ => None,
    };
    match view {
        View::Output => match k.code {
            KeyCode::Left if shift => Some(Action::Scroll { dx: -1, dy: 0 }),
            KeyCode::Right if shift => Some(Action::Scroll { dx: 1, dy: 0 }),
            KeyCode::Left => Some(Action::Scrub(-1)),
            KeyCode::Right => Some(Action::Scrub(1)),
            KeyCode::Home => Some(Action::ScrubStart),
            KeyCode::End => Some(Action::ScrubEnd),
            _ => common,
        },
        View::Description | View::Log => match k.code {
            KeyCode::Home => Some(Action::ScrollTop),
            KeyCode::End => Some(Action::ScrollBottom),
            KeyCode::Left => Some(Action::Scroll { dx: -1, dy: 0 }),
            KeyCode::Right => Some(Action::Scroll { dx: 1, dy: 0 }),
            _ => common,
        },
        View::Runs => match k.code {
            KeyCode::Up => Some(Action::RunsMove(-1)),
            KeyCode::Down => Some(Action::RunsMove(1)),
            KeyCode::Home => Some(Action::RunsMove(i32::MIN)),
            KeyCode::End => Some(Action::RunsMove(i32::MAX)),
            KeyCode::Enter => Some(Action::RunSelected),
            KeyCode::Char('e') => Some(Action::EditSample),
            KeyCode::Char('a') => Some(Action::AddSample),
            KeyCode::Char('x') | KeyCode::Delete => Some(Action::RemoveSample),
            KeyCode::Char('X') => Some(Action::ResetSamples),
            KeyCode::Char('A') => Some(Action::FindSamples),
            _ => common,
        },
    }
}

fn add_u16(v: u16, d: i32) -> u16 {
    (v as i64 + d as i64).clamp(0, u16::MAX as i64) as u16
}

/// The pure state machine: apply one action.
pub fn update(app: &mut App, action: Action) {
    let tick = matches!(action, Action::Tick(_));
    if !tick {
        app.dirty = true;
    }
    update_inner(app, action);
    if !tick {
        // The list rows follow the tabs (open puzzles, the part each tab shows).
        app.rebuild_list();
    }
}

fn update_inner(app: &mut App, action: Action) {
    match action {
        Action::Key(k) => {
            if let Some(a) = action_for_key(app, k) {
                update(app, a);
            }
        }
        Action::ModalKey(k) => {
            let Some(m) = app.modal.as_mut() else { return };
            let year = match m.key(k) {
                ModalResult::Stay => return,
                ModalResult::Effects(effects) => return app.effects.extend(effects),
                ModalResult::YearStep(d) => {
                    match app.list.neighbour(&app.tree, d) {
                        Some(set) => {
                            app.set_year(set);
                            app.show_leaderboards(set);
                        }
                        None => app.notice(if d > 0 { "no newer year" } else { "no older year" }),
                    }
                    return;
                }
                ModalResult::Close(effects) => {
                    app.effects.extend(effects);
                    None
                }
                ModalResult::Year(set) => Some(set),
            };
            if matches!(app.modal, Some(Modal::Leaderboards(_))) {
                app.leaderboards = None;
            }
            app.modal = None;
            if let Some(set) = year {
                app.set_year(set);
            }
            if app.pending_login {
                app.open_login();
            }
        }
        Action::Mouse(m) => mouse(app, m),
        Action::Resize => {}
        Action::Tick(now) => tick(app, now),
        Action::Core(ev) => app.on_event(ev),
        Action::Quit => app.quit = true,
        Action::Help => app.modal = Some(Modal::Help),
        Action::TreeMove(d) => tree_move(app, d),
        Action::TreeCollapse => {
            if let Some(row) = app.list.current().cloned() {
                match &row.key {
                    RowKey::Solution(p, _) => {
                        app.list.focus(&RowKey::Day(p.clone()));
                    }
                    RowKey::Day(p) => {
                        app.list.expanded.remove(p);
                        app.rebuild_list();
                    }
                }
            }
        }
        Action::TreeExpand => {
            if let Some(row) = app.list.current().cloned()
                && let RowKey::Day(p) = &row.key
                && app.list.day_of(&row).is_some_and(|d| d.expandable())
            {
                if app.list.expanded.insert(p.clone()) {
                    app.rebuild_list();
                } else {
                    tree_move(app, 1);
                }
            }
        }
        Action::Activate => activate(app),
        Action::YearStep(d) => match app.list.neighbour(&app.tree, d) {
            Some(set) => app.set_year(set),
            None if app.list.set.is_some() => app.notice(if d > 0 { "no newer year" } else { "no older year" }),
            None => {}
        },
        Action::YearPicker => {
            let items = adv_app::days::sets(&app.tree);
            if items.is_empty() {
                return app.notice("nothing discovered yet");
            }
            app.modal = Some(Modal::Years(YearPicker::new(items, app.list.set)));
        }
        Action::SetYear(set) => app.set_year(set),
        Action::RefreshYear => {
            let Some(set) = app.list.set else { return app.notice("nothing to refresh") };
            let label =
                app.tree.sets.iter().find(|s| s.set == set).map_or_else(|| set.to_string(), |s| s.label.clone());
            if app.set_progress(set) == ProgressStatus::Loading {
                return app.notice(format!("{label} is already being refreshed"));
            }
            app.send(Command::RefreshSet(set));
            app.notice(format!("refreshing {label}…"));
        }
        Action::Leaderboards => {
            let Some(set) = app.list.set else { return app.notice("no year to show leaderboards for") };
            app.show_leaderboards(set);
        }
        Action::FocusTree => app.focus = Focus::Tree,
        Action::FocusPane => {
            if !app.tabs.is_empty() {
                app.focus = Focus::Pane;
            }
        }
        Action::SetView(v) => {
            if let Some(t) = app.tab_mut() {
                t.view = v;
                app.focus = Focus::Pane;
            }
        }
        Action::NextView => {
            if let Some(t) = app.tab_mut() {
                t.view = t.view.next();
            }
        }
        Action::PrevView => {
            if let Some(t) = app.tab_mut() {
                t.view = t.view.prev();
                app.focus = Focus::Pane;
            }
        }
        Action::NextTab => {
            if !app.tabs.is_empty() {
                app.active = (app.active + 1) % app.tabs.len();
            }
        }
        Action::PrevTab => {
            if !app.tabs.is_empty() {
                app.active = (app.active + app.tabs.len() - 1) % app.tabs.len();
            }
        }
        Action::CloseTab => {
            if app.active < app.tabs.len() {
                let tab = app.tabs.remove(app.active);
                app.pending_open.remove(&tab.id);
                app.pending_close.insert(tab.id.clone());
                app.send(Command::Close(tab.id));
                app.active = app.active.min(app.tabs.len().saturating_sub(1));
                if app.tabs.is_empty() {
                    app.focus = Focus::Tree;
                }
            }
        }
        Action::Scroll { dx, dy } => scroll(app, dx, dy),
        Action::ScrollTop => {
            if let Some(t) = app.tab_mut() {
                match t.view {
                    View::Description => t.desc_scroll = 0,
                    View::Log => t.log_scroll = Some(0),
                    View::Output => {
                        if let Some(c) = t.focused_ctx() {
                            c.scroll.1 = 0;
                        }
                    }
                    View::Runs => t.runs_cursor = 0,
                }
            }
        }
        Action::ScrollBottom => {
            if let Some(t) = app.tab_mut() {
                match t.view {
                    View::Description => t.desc_scroll = u16::MAX,
                    View::Log => t.log_scroll = None,
                    View::Output => {
                        if let Some(c) = t.focused_ctx() {
                            c.scroll.1 = u16::MAX;
                        }
                    }
                    View::Runs => t.runs_cursor = usize::MAX,
                }
            }
        }
        Action::Scrub(d) => {
            if let Some(t) = app.tab_mut() {
                scrub_by(t, d);
            }
        }
        Action::ScrubStart => {
            if let Some(t) = app.tab_mut()
                && let Some(r) = t.current_run()
                && r.frames > 0
            {
                t.scrub = Some(r.first_available);
                t.playing = false;
            }
        }
        Action::ScrubEnd => {
            if let Some(t) = app.tab_mut() {
                t.scrub = None;
                t.playing = false;
            }
        }
        Action::TogglePlay => {
            app.last_step = None;
            if let Some(t) = app.tab_mut() {
                if t.playing {
                    t.playing = false;
                } else if let Some(r) = t.current_run()
                    && r.frames > 0
                {
                    let (first, last) = (r.first_available, r.frames - 1);
                    if t.scrub.is_none_or(|i| i >= last) {
                        t.scrub = Some(first);
                    }
                    t.playing = true;
                }
            }
        }
        Action::Speed(d) => {
            app.speed = (app.speed as i32 + d).clamp(0, SPEEDS.len() as i32 - 1) as usize;
            let fps = app.fps();
            app.notice(format!("playback speed {fps} fps"));
        }
        Action::ToggleCompact => {
            if let Some(t) = app.tab_mut() {
                t.compact = match t.compact {
                    Some(true) => Some(false),
                    _ => Some(true),
                };
                let on = t.compact == Some(true);
                app.notice(if on { "compact grids: on" } else { "compact grids: off (1:1 cells)" });
            }
        }
        Action::CycleViewFocus => {
            if let Some(t) = app.tab_mut()
                && !t.view_ids.is_empty()
            {
                let cur = t.focused_view.as_ref().and_then(|f| t.view_ids.iter().position(|v| v == f)).unwrap_or(0);
                let next = (cur + 1) % t.view_ids.len();
                t.focused_view = Some(t.view_ids[next].clone());
            }
        }
        Action::CycleInput(d) => {
            if let Some(t) = app.tab_mut() {
                let part = t.current_part();
                let inputs = t.inputs(part);
                let cur = t.current_key().map(|(_, k)| k.input).unwrap_or(InputKindKey::Sample(0));
                let i = inputs.iter().position(|x| *x == cur).unwrap_or(0) as i32;
                let n = inputs.len() as i32;
                t.input = Some(inputs[((i + d) % n + n) as usize % n as usize].clone());
                t.sync_shown();
            }
        }
        Action::TogglePart => {
            if let Some(t) = app.tab_mut() {
                let n = t.snap.visible_parts.max(1);
                let p = t.current_part();
                t.part = Some(if p >= n { 1 } else { p + 1 });
                t.input = None;
                t.runs_cursor = 0;
                t.sync_shown();
            }
        }
        Action::RunSamples => run_samples(app, None),
        Action::RunReal => {
            let Some(t) = app.tab_mut() else { return app.notice("open a puzzle first (Enter in the list)") };
            let part = t.part_ref();
            t.part = Some(part.part);
            t.input = Some(InputKindKey::Real);
            t.sync_shown();
            app.send(Command::RunReal { part: part.clone(), solution: None });
            app.notice(format!("running part {} on the real input…", part.part));
        }
        Action::Submit => submit(app),
        Action::PickSolution => pick(app),
        Action::Fetch => {
            let id = match (app.focus, app.list.current()) {
                (Focus::Tree, Some(row)) => Some(row.key.puzzle().clone()),
                _ => None,
            }
            .or_else(|| app.tab().map(|t| t.id.clone()));
            match id {
                Some(id) => {
                    app.notice(format!("fetching {id}…"));
                    app.send(Command::Fetch(id));
                }
                None => app.notice("select a puzzle to fetch"),
            }
        }
        Action::NewSolution => new_solution(app),
        Action::RunsMove(d) => {
            if let Some(t) = app.tab_mut() {
                let max = t.snap.samples.for_part(t.current_part()).len();
                t.runs_cursor = (t.runs_cursor.min(max) as i64 + d as i64).clamp(0, max as i64) as usize;
            }
        }
        Action::RunSelected => {
            let Some(t) = app.tab() else { return };
            match t.sample_index(t.current_part(), t.runs_cursor) {
                None => update(app, Action::RunReal),
                Some(i) => run_samples(app, Some(i)),
            }
        }
        Action::EditSample => edit_sample(app, false),
        Action::AddSample => edit_sample(app, true),
        Action::RemoveSample => {
            let Some(t) = app.tab() else { return };
            let part = t.part_ref();
            let pos = t.runs_cursor;
            let Some(index) = t.sample_index(part.part, pos) else {
                return app.notice("select a sample to remove");
            };
            // Fetched samples (and your edited copies of them) come back with a reset (X), so
            // they go at once; a sample you added is gone for good, so that one asks first.
            let restorable = t
                .snap
                .samples
                .samples
                .get(index)
                .is_some_and(|s| s.source == SampleSource::Extracted || s.replaces.is_some());
            let cmd = Command::RemoveSample { part: part.clone(), index };
            if restorable {
                app.send(cmd);
                app.notice(format!("removed sample {} from part {} (X restores fetched samples)", pos + 1, part.part));
            } else {
                app.modal = Some(Modal::Confirm {
                    title: "Remove sample".into(),
                    lines: vec![
                        format!("Remove sample {} of {} part {}?", pos + 1, part.puzzle, part.part),
                        "You added this sample; a reset does not bring it back.".into(),
                    ],
                    on_yes: vec![Effect::Send(cmd)],
                });
            }
        }
        Action::ResetSamples => {
            let Some(t) = app.tab() else { return };
            let puzzle = t.part_ref().puzzle;
            app.modal = Some(Modal::Confirm {
                title: "Reset samples".into(),
                lines: vec![
                    format!("Reset the samples of {puzzle} to the fetched ones?"),
                    "Removed fetched samples come back and your edits of them are dropped;".into(),
                    "samples you added are kept.".into(),
                ],
                on_yes: vec![Effect::Send(Command::ResetSamples(puzzle))],
            });
        }
        Action::FindSamples => {
            let Some(t) = app.tab() else { return };
            let puzzle = t.part_ref().puzzle;
            app.send(Command::FindSamples(puzzle));
        }
    }
}

fn tree_move(app: &mut App, d: i32) {
    let n = app.list.rows.len();
    if n == 0 {
        return;
    }
    let cur = app.list.cursor as i64;
    app.list.cursor = (cur + d as i64).clamp(0, n as i64 - 1) as usize;
}

/// Enter on a list row. A day opens (or focuses) its tab, showing the row's part, and, if the tab
/// was already open, runs that part's samples (a new tab's samples are run by the engine's eager
/// run on `Open`). A collapsed multi-solution day also expands. A solution row sends `PickSolution`,
/// which re-runs the samples with it.
fn activate(app: &mut App) {
    let Some(row) = app.list.current().cloned() else { return };
    let Some(day) = app.list.day_of(&row).cloned() else { return };
    if day.locked {
        return app.notice(format!("{} is still locked", day.puzzle));
    }
    let id = day.puzzle.clone();
    let part = id.part(day.part);
    let was_open = app.tabs.iter().any(|t| t.id == id);
    app.open_puzzle(id.clone());
    // The tab shows the row's part (a solved part later moves it on, see `on_event`).
    if let Some(t) = app.tab_mut()
        && t.part != Some(day.part)
    {
        t.part = Some(day.part);
        t.input = None;
        t.runs_cursor = 0;
        t.sync_shown();
    }
    match &row.key {
        RowKey::Day(_) => {
            if day.expandable() {
                app.list.expanded.insert(id.clone());
            }
            if was_open {
                run_samples(app, None);
            }
        }
        RowKey::Solution(_, sol) => app.send(Command::PickSolution { part, solution: sol.clone() }),
    }
}

fn run_samples(app: &mut App, sample: Option<usize>) {
    let Some(t) = app.tab_mut() else { return app.notice("open a puzzle first (Enter in the list)") };
    let part = t.part_ref();
    t.part = Some(part.part);
    t.input = sample.map(InputKindKey::Sample);
    t.sync_shown();
    app.send(Command::RunSample { part, solution: None, sample });
}

fn scrub_by(t: &mut TabState, d: i64) {
    let Some(r) = t.current_run() else { return };
    if r.frames == 0 {
        return;
    }
    let (first, last) = (r.first_available as i64, r.frames as i64 - 1);
    let cur = t.scrub.map_or(last, |i| i as i64);
    t.scrub = Some((cur + d).clamp(first.min(last), last) as usize);
    t.playing = false;
}

fn tick(app: &mut App, now: Instant) {
    // Spinner while any set's progress is loading.
    let lb_loading = app.lb_set().is_some()
        && app.leaderboards.as_ref().is_some_and(|v| v.status == ProgressStatus::Loading || v.joining);
    if lb_loading || app.tree.sets.iter().any(|s| s.progress == ProgressStatus::Loading) {
        match app.last_spin {
            None => app.last_spin = Some(now),
            Some(l) if now.saturating_duration_since(l) >= SPIN_INTERVAL => {
                app.spin = (app.spin + 1) % SPINNER.len();
                app.last_spin = Some(now);
                app.dirty = true;
            }
            Some(_) => {}
        }
    } else {
        app.last_spin = None;
    }
    let fps = app.fps();
    let Some(t) = app.tabs.get_mut(app.active) else { return };
    // Periodic redraw while a run is in flight (elapsed time).
    if t.any_running() && app.last_live_redraw.is_none_or(|l| now.duration_since(l) >= Duration::from_millis(250)) {
        app.last_live_redraw = Some(now);
        app.dirty = true;
    }
    if !t.playing {
        app.last_step = None;
        return;
    }
    let interval = Duration::from_secs_f64(1.0 / fps as f64);
    let Some(last) = app.last_step else {
        app.last_step = Some(now);
        return;
    };
    let elapsed = now.saturating_duration_since(last);
    if elapsed < interval {
        return;
    }
    let steps = (elapsed.as_secs_f64() / interval.as_secs_f64()).floor() as u32;
    app.last_step = Some(if steps > 4 { now } else { last + interval * steps });
    let Some(r) = t.current_run() else {
        t.playing = false;
        return;
    };
    let (len, running) = (r.frames, r.running);
    if len == 0 {
        return;
    }
    let cur = t.scrub.unwrap_or(0);
    let next = (cur + steps as usize).min(len - 1);
    if next != cur {
        t.scrub = Some(next);
        app.dirty = true;
    }
    if next == len - 1 && !running {
        t.playing = false;
        app.dirty = true;
    }
}

fn scroll(app: &mut App, dx: i32, dy: i32) {
    let Some(t) = app.tab_mut() else { return };
    match t.view {
        View::Description => t.desc_scroll = add_u16(t.desc_scroll, dy),
        View::Log => {
            let max = t.log_max;
            let next = add_u16(t.log_scroll.unwrap_or(max), dy);
            t.log_scroll = if next >= max { None } else { Some(next) };
        }
        View::Output => {
            if let Some(c) = t.focused_ctx() {
                c.scroll = (add_u16(c.scroll.0, dx), add_u16(c.scroll.1, dy));
            }
        }
        View::Runs => update(app, Action::RunsMove(dy)),
    }
}

fn submit(app: &mut App) {
    let Some(t) = app.tab() else { return app.notice("open a puzzle first") };
    let part = t.part_ref();
    let Some(sol) = t.solution_for(part.part) else { return app.notice("no solution for this part") };
    let key = (part.part, RunKey { solution: sol, input: InputKindKey::Real });
    let Some(run) = t.snap.runs.get(&key) else {
        return app.notice(format!("no real answer for part {} yet: press R to run the real input", part.part));
    };
    if run.running {
        return app.notice("the real run is still in progress");
    }
    let Some(answer) = run.outcome.as_ref().and_then(|o| o.answer.clone()).filter(|a| !a.trim().is_empty()) else {
        return app.error("the last real run produced no answer");
    };
    let mut lines =
        vec![format!("Puzzle: {} part {}", part.puzzle, part.part), format!("Answer: {answer}"), String::new()];
    match &run.verdict {
        Some(Verdict::Pass) => lines.push("This answer is already known to be correct.".into()),
        Some(Verdict::Fail { expected }) => lines.push(format!("Differs from the accepted answer {expected}.")),
        Some(Verdict::KnownWrong { reason }) => lines.push(format!("Known wrong: {reason}.")),
        _ => lines.push("Submit this answer?".into()),
    }
    app.modal = Some(Modal::Confirm {
        title: "Submit answer".into(),
        lines,
        on_yes: vec![Effect::Send(Command::Submit { part, answer })],
    });
}

fn pick(app: &mut App) {
    let Some(t) = app.tab() else { return app.notice("open a puzzle first") };
    let part = t.part_ref();
    let current = t.solution_for(part.part);
    let items: Vec<(SolutionId, String)> = list::find_part(&app.tree, &part)
        .map(|p| {
            p.solutions
                .iter()
                .map(|s| {
                    let lang = s.language.as_deref().map(|l| format!(" · {l}")).unwrap_or_default();
                    (s.id.clone(), format!("{}{lang}", s.name))
                })
                .collect()
        })
        .unwrap_or_default();
    match items.len() {
        0 => app.notice(format!("no solution for part {} (press n to scaffold one)", part.part)),
        1 => app.notice(format!("{} is the only solution for part {}", items[0].1, part.part)),
        _ => {
            let cursor = items.iter().position(|(id, _)| Some(id) == current.as_ref()).unwrap_or(0);
            app.modal = Some(Modal::Picker { part, items, cursor });
        }
    }
}

fn new_solution(app: &mut App) {
    if app.templates.is_empty() {
        return app.error("no templates found (templates/<name>/adv.toml.tmpl)");
    }
    let from_list = |app: &App| app.list.current().map(|r| (r.key.puzzle().set, Some(r.key.puzzle().puzzle)));
    let (year, day) = (if app.focus == Focus::Tree { from_list(app) } else { None })
        .or_else(|| app.tab().map(|t| (t.id.set, Some(t.id.puzzle))))
        .or_else(|| from_list(app))
        .or_else(|| app.list.set.map(|s| (s, None)))
        .unwrap_or((0, None));
    let parts: Vec<String> = (1..=app.parts_per_puzzle.max(1)).map(|p| p.to_string()).collect();
    let mut form = ScaffoldForm {
        templates: app.templates.clone(),
        template: app.new_solution.template_index(&app.templates),
        name: String::new(),
        location: app.new_solution.parent.as_ref().map(|p| p.display().to_string()).unwrap_or_default(),
        event: app.event.clone(),
        year: if year == 0 { String::new() } else { year.to_string() },
        day: day.map(|d| d.to_string()).unwrap_or_default(),
        parts: parts.join(","),
        parts_per_puzzle: app.parts_per_puzzle.max(1),
        name_auto: true,
        field: 1,
        error: None,
    };
    form.suggest_name();
    app.modal = Some(Modal::Scaffold(form));
}

fn edit_sample(app: &mut App, add: bool) {
    let Some(t) = app.tab() else { return app.notice("open a puzzle first") };
    let part = t.part_ref();
    let (index, sample) = if add {
        (None, Sample::new("", SampleSource::User).with(part.part, ""))
    } else {
        match t.sample_index(part.part, t.runs_cursor) {
            Some(i) => (Some(i), t.snap.samples.samples[i].clone()),
            None => return app.notice("select a sample to edit (or press a to add one)"),
        }
    };
    let n_parts = t.snap.description.as_ref().map_or(0, |d| d.parts.len()).min(u8::MAX as usize) as u8;
    if let Some(_editor) = &app.editor {
        app.effects.push(Effect::EditExternal { part, index, sample });
    } else {
        app.modal = Some(Modal::Sample(SampleForm::new(part, index, &sample, n_parts.max(app.parts_per_puzzle))));
    }
}

fn mouse(app: &mut App, m: MouseEvent) {
    let h = app.hits.clone();
    match m.kind {
        MouseEventKind::ScrollUp | MouseEventKind::ScrollDown => {
            let d = if m.kind == MouseEventKind::ScrollUp { -3 } else { 3 };
            if let Some(Modal::Years(p)) = &mut app.modal {
                return p.move_by(d as i64);
            }
            if app.modal.is_some() {
                return;
            }
            if hit(h.tree, &m) {
                tree_move(app, d);
            } else if hit(h.pane, &m) {
                update(app, Action::Scroll { dx: 0, dy: d });
            }
        }
        MouseEventKind::Down(MouseButton::Left) => {
            if let Some(Modal::Years(p)) = &mut app.modal {
                // Click a row to select it, click the selected row again to show it.
                if let Some(&(_, i)) = h.year_rows.iter().find(|(r, _)| hit(*r, &m)) {
                    if i == p.cursor {
                        if let Some(set) = p.selected().map(|e| e.set) {
                            app.modal = None;
                            app.set_year(set);
                        }
                    } else {
                        p.cursor = i;
                    }
                }
                return;
            }
            if app.modal.is_some() {
                return;
            }
            if h.year_refresh.is_some_and(|r| hit(r, &m)) {
                return update(app, Action::RefreshYear);
            }
            if h.year_prev.is_some_and(|r| hit(r, &m)) {
                return update(app, Action::YearStep(-1));
            }
            if h.year_next.is_some_and(|r| hit(r, &m)) {
                return update(app, Action::YearStep(1));
            }
            if h.year_label.is_some_and(|r| hit(r, &m)) {
                return update(app, Action::YearPicker);
            }
            if hit(h.tree, &m) {
                app.focus = Focus::Tree;
                let row = app.list.offset + (m.row - h.tree.y) as usize;
                if row < app.list.rows.len() {
                    if row == app.list.cursor {
                        activate(app);
                    } else {
                        app.list.cursor = row;
                    }
                }
                return;
            }
            if !hit(h.pane, &m) {
                return;
            }
            if !app.tabs.is_empty() {
                app.focus = Focus::Pane;
            }
            if let Some((_, i)) = h.tabs.iter().find(|(r, _)| hit(*r, &m)) {
                app.active = *i;
            } else if let Some((_, v)) = h.views.iter().find(|(r, _)| hit(*r, &m)) {
                update(app, Action::SetView(*v));
            } else if h.sel_part.is_some_and(|r| hit(r, &m)) {
                update(app, Action::TogglePart);
            } else if h.sel_solution.is_some_and(|r| hit(r, &m)) {
                update(app, Action::PickSolution);
            } else if let Some((_, input)) = h.sel_inputs.iter().find(|(r, _)| hit(*r, &m)) {
                if let Some(t) = app.tab_mut() {
                    t.input = Some(input.clone());
                    t.sync_shown();
                }
            } else if let Some(r) = h.timeline.filter(|r| hit(*r, &m)) {
                if let Some(t) = app.tab_mut()
                    && let Some(run) = t.current_run()
                    && run.frames > 0
                {
                    let frac = (m.column - r.x) as f64 / r.width.max(1) as f64;
                    let i = (frac * run.frames as f64) as usize;
                    t.scrub = Some(i.clamp(run.first_available, run.frames - 1));
                    t.playing = false;
                }
            } else if let Some((_, i)) = h.runs_rows.iter().find(|(r, _)| hit(*r, &m))
                && let Some(t) = app.tab_mut()
            {
                t.runs_cursor = *i;
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use adv_app::{TreePart, TreePuzzle, TreeSet, TreeSolution};
    use adv_core::run::RunStatus;

    pub(crate) fn sol(name: &str) -> SolutionId {
        SolutionId(format!("solutions/{name}"))
    }

    pub(crate) fn sample_tree() -> TreeModel {
        let puzzle = |day: u32, locked: bool, sols: &[&str]| TreePuzzle {
            id: PuzzleId::aoc(2025, day),
            title: (!locked).then(|| format!("Day {day} title")),
            locked,
            stars: Some(if day == 1 { 1 } else { 0 }),
            downloaded: !locked,
            parts: (1..=2)
                .map(|p| TreePart {
                    part: PuzzleId::aoc(2025, day).part(p),
                    solved: day == 1 && p == 1,
                    solutions: sols
                        .iter()
                        .map(|n| TreeSolution {
                            id: sol(n),
                            name: n.to_string(),
                            language: Some("rust".into()),
                            sample_verdict: Some(Verdict::Pass),
                        })
                        .collect(),
                })
                .collect(),
        };
        TreeModel {
            sets: vec![
                TreeSet {
                    set: 2025,
                    label: "2025".into(),
                    puzzles: vec![
                        puzzle(1, false, &["fast", "slow"]),
                        puzzle(2, false, &["only"]),
                        puzzle(3, true, &[]),
                    ],
                    progress: adv_app::ProgressStatus::Known,
                    fetched_at: None,
                },
                TreeSet {
                    set: 2024,
                    label: "2024".into(),
                    puzzles: vec![puzzle(1, false, &[])],
                    progress: adv_app::ProgressStatus::Known,
                    fetched_at: None,
                },
            ],
        }
    }

    pub(crate) fn app() -> App {
        let mut app = App::new(TuiRegistry::builtin(), 2);
        app.set_tree(sample_tree());
        app
    }

    fn key(c: KeyCode) -> Action {
        Action::Key(KeyEvent::new(c, KeyModifiers::NONE))
    }

    fn sends(app: &mut App) -> Vec<Command> {
        app.take_effects()
            .into_iter()
            .filter_map(|e| match e {
                Effect::Send(c) => Some(c),
                _ => None,
            })
            .collect()
    }

    fn summary(part: u8, sol: SolutionId, input: InputKindKey, frames: usize, running: bool) -> RunSummary {
        RunSummary {
            key: RunKey { solution: sol, input },
            running,
            verdict: (!running).then_some(Verdict::Unknown),
            outcome: (!running).then(|| RunOutcome {
                status: RunStatus::Exited { code: Some(0) },
                answer: Some(format!("ans{part}")),
                duration: Duration::from_millis(5),
            }),
            started_at: Utc::now(),
            frames,
            first_available: 0,
            labels: vec![],
            log_len: 0,
            build_len: 0,
            stale: false,
        }
    }

    /// An app with day 1 open and a sample run with `frames` frames.
    pub(crate) fn app_with_run(frames: usize, running: bool) -> App {
        let mut app = app();
        app.open_puzzle(PuzzleId::aoc(2025, 1));
        app.take_effects();
        let t = app.tab_mut().unwrap();
        t.snap.loaded = true;
        t.snap.visible_parts = 1;
        t.snap.selected.insert(1, sol("fast"));
        t.snap.samples.samples = vec![Sample::new("1\n2\n", SampleSource::Extracted).with(1, "3")];
        let s = summary(1, sol("fast"), InputKindKey::Sample(0), frames, running);
        t.snap.runs.insert((1, s.key.clone()), s);
        t.sync_shown();
        app
    }

    fn days_of(app: &App) -> Vec<u32> {
        app.list.rows.iter().filter(|r| matches!(r.key, RowKey::Day(_))).map(|r| r.key.puzzle().puzzle).collect()
    }

    #[test]
    fn shows_one_year_and_selects_it() {
        let mut app = app();
        assert_eq!(app.list.set, Some(2025), "the newest year with solutions");
        assert_eq!(days_of(&app), vec![1, 2, 3], "only 2025's days, no set rows");
        assert!(matches!(app.take_effects().as_slice(), [Effect::SelectSet(2025)]));
        // The year of `TuiOptions.open` is the default.
        let mut app = App::new(TuiRegistry::builtin(), 2);
        app.initial_open = Some(PuzzleId::aoc(2024, 1));
        app.set_tree(sample_tree());
        assert_eq!((app.list.set, days_of(&app)), (Some(2024), vec![1]));
    }

    #[test]
    fn year_switching_with_keys_and_picker() {
        let mut app = app();
        app.take_effects();
        update(&mut app, key(KeyCode::Down));
        // `<` goes to the older year and asks for its progress.
        update(&mut app, key(KeyCode::Char('<')));
        assert_eq!((app.list.set, days_of(&app), app.list.cursor), (Some(2024), vec![1], 0));
        assert!(matches!(app.take_effects().as_slice(), [Effect::SelectSet(2024)]));
        update(&mut app, key(KeyCode::Char('<')));
        assert_eq!(app.list.set, Some(2024));
        assert!(app.status.as_ref().unwrap().text.contains("no older year"));
        // The choice survives tree rebuilds (and beats the newest-with-solutions default).
        app.set_tree(sample_tree());
        assert_eq!(app.list.set, Some(2024));
        // `>` goes to the newer year; it works from the pane too.
        app.focus = Focus::Pane;
        update(&mut app, key(KeyCode::Char('>')));
        assert_eq!(app.list.set, Some(2025));
        assert!(app.take_effects().is_empty(), "2025's progress was already requested");
        update(&mut app, key(KeyCode::Char('>')));
        assert!(app.status.as_ref().unwrap().text.contains("no newer year"));
        // `y`: the picker lists the years (newest first) with stars and days with solutions.
        update(&mut app, key(KeyCode::Char('y')));
        let Some(Modal::Years(p)) = &app.modal else { panic!("year picker expected") };
        assert_eq!(p.cursor, 0);
        assert_eq!(
            p.items.iter().map(|e| (e.set, e.stars, e.with_solutions)).collect::<Vec<_>>(),
            vec![(2025, Some(1), 2), (2024, Some(1), 0)]
        );
        update(&mut app, key(KeyCode::Down));
        update(&mut app, key(KeyCode::Enter));
        assert!(app.modal.is_none());
        assert_eq!(app.list.set, Some(2024));
        // Esc cancels.
        update(&mut app, key(KeyCode::Char('y')));
        update(&mut app, key(KeyCode::Up));
        update(&mut app, key(KeyCode::Esc));
        assert_eq!((app.modal.is_none(), app.list.set), (true, Some(2024)));
    }

    /// A tree of `n` sets labelled by year, newest first (2026, 2025, ...), with one day each.
    pub(crate) fn many_sets(n: u32) -> TreeModel {
        let mut tree = sample_tree();
        let template = tree.sets[1].clone();
        tree.sets = (0..n)
            .map(|i| {
                let set = 2026 - i;
                let mut s = template.clone();
                s.set = set;
                s.label = set.to_string();
                for p in &mut s.puzzles {
                    p.id = PuzzleId::aoc(set, p.id.puzzle);
                }
                s
            })
            .collect();
        tree
    }

    fn picker(app: &App) -> &YearPicker {
        match &app.modal {
            Some(Modal::Years(p)) => p,
            _ => panic!("year picker expected"),
        }
    }

    #[test]
    fn refresh_key_sends_refresh_set_for_the_shown_year() {
        let mut app = app();
        app.take_effects();
        update(&mut app, key(KeyCode::Char('u')));
        assert!(matches!(sends(&mut app).as_slice(), [Command::RefreshSet(2025)]));
        assert!(app.status.as_ref().unwrap().text.contains("refreshing 2025"));
        // F5 too, and from the pane; it follows the shown year.
        update(&mut app, key(KeyCode::Char('<')));
        app.take_effects();
        app.focus = Focus::Pane;
        update(&mut app, key(KeyCode::F(5)));
        assert!(matches!(sends(&mut app).as_slice(), [Command::RefreshSet(2024)]));
        // Not while that set is already loading.
        app.tree.sets[1].progress = ProgressStatus::Loading;
        update(&mut app, key(KeyCode::Char('u')));
        assert!(sends(&mut app).is_empty());
        assert!(app.status.as_ref().unwrap().text.contains("already"));
        // Clicking the ⟳ in the title.
        app.tree.sets[1].progress = ProgressStatus::Known;
        app.hits.year_refresh = Some(Rect { x: 14, y: 0, width: 1, height: 1 });
        update(
            &mut app,
            Action::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: 14,
                row: 0,
                modifiers: KeyModifiers::NONE,
            }),
        );
        assert!(matches!(sends(&mut app).as_slice(), [Command::RefreshSet(2024)]));
    }

    #[test]
    fn spinner_advances_on_tick_only_while_loading() {
        let mut app = app();
        let t0 = Instant::now();
        update(&mut app, Action::Tick(t0));
        update(&mut app, Action::Tick(t0 + SPIN_INTERVAL * 2));
        assert_eq!(app.spin, 0, "nothing is loading");
        app.tree.sets[0].progress = ProgressStatus::Loading;
        update(&mut app, Action::Tick(t0));
        app.dirty = false;
        update(&mut app, Action::Tick(t0 + SPIN_INTERVAL / 2));
        assert_eq!((app.spin, app.dirty), (0, false));
        update(&mut app, Action::Tick(t0 + SPIN_INTERVAL));
        assert_eq!((app.spin, app.dirty, app.spinner()), (1, true, SPINNER[1]));
        update(&mut app, Action::Tick(t0 + SPIN_INTERVAL * 2));
        assert_eq!(app.spin, 2);
    }

    #[test]
    fn year_picker_scrolls_pages_and_filters() {
        let mut app = App::new(TuiRegistry::builtin(), 2);
        app.set_tree(many_sets(300));
        app.set_year(2026);
        update(&mut app, key(KeyCode::Char('y')));
        assert_eq!((picker(&app).items.len(), picker(&app).cursor), (300, 0));
        // Global keys are filter text or moves inside the picker.
        update(&mut app, key(KeyCode::Char('<')));
        assert_eq!(picker(&app).cursor, 1, "< moves to the older set");
        update(&mut app, key(KeyCode::Char('>')));
        assert_eq!(picker(&app).cursor, 0);
        if let Some(Modal::Years(p)) = &mut app.modal {
            p.page = 8;
        }
        update(&mut app, key(KeyCode::PageDown));
        assert_eq!(picker(&app).cursor, 8);
        update(&mut app, key(KeyCode::End));
        assert_eq!(picker(&app).cursor, 299);
        update(&mut app, key(KeyCode::PageUp));
        assert_eq!(picker(&app).cursor, 291);
        update(&mut app, key(KeyCode::Home));
        assert_eq!(picker(&app).cursor, 0);
        // Type to filter: "19" keeps labels containing it; `y`/`q` are filter text too.
        update(&mut app, key(KeyCode::Char('1')));
        update(&mut app, key(KeyCode::Char('9')));
        let vis: Vec<String> = picker(&app).visible().iter().map(|&i| picker(&app).items[i].label.clone()).collect();
        assert!(!vis.is_empty() && vis.len() < 300 && vis.iter().all(|l| l.contains("19")), "{vis:?}");
        assert_eq!(picker(&app).selected().unwrap().label, "2019");
        update(&mut app, key(KeyCode::Char('9')));
        assert_eq!(picker(&app).selected().unwrap().label, "1999", "199 → 1999 first (newest)");
        update(&mut app, key(KeyCode::Char('q')));
        assert!(app.modal.is_some() && !app.quit && picker(&app).visible().is_empty());
        update(&mut app, key(KeyCode::Enter));
        assert!(app.modal.is_some(), "Enter with no match stays");
        update(&mut app, key(KeyCode::Backspace));
        update(&mut app, key(KeyCode::Down));
        assert_eq!(picker(&app).selected().unwrap().label, "1998");
        // Esc clears the filter first (the cursor stays on the set), then closes.
        update(&mut app, key(KeyCode::Esc));
        assert_eq!((picker(&app).filter.as_str(), picker(&app).selected().unwrap().set), ("", 1998));
        update(&mut app, key(KeyCode::Enter));
        assert_eq!((app.modal.is_none(), app.list.set), (true, Some(1998)));
        update(&mut app, key(KeyCode::Char('y')));
        update(&mut app, key(KeyCode::Esc));
        assert!(app.modal.is_none());
    }

    #[test]
    fn year_picker_mouse_wheel_and_click() {
        let mut app = App::new(TuiRegistry::builtin(), 2);
        app.set_tree(many_sets(50));
        app.set_year(2026);
        update(&mut app, Action::YearPicker);
        let wheel = |kind| Action::Mouse(MouseEvent { kind, column: 0, row: 0, modifiers: KeyModifiers::NONE });
        update(&mut app, wheel(MouseEventKind::ScrollDown));
        update(&mut app, wheel(MouseEventKind::ScrollDown));
        assert_eq!(picker(&app).cursor, 6);
        update(&mut app, wheel(MouseEventKind::ScrollUp));
        assert_eq!(picker(&app).cursor, 3);
        // Click a row: select; click it again: show that year.
        app.hits.year_rows = vec![(Rect { x: 5, y: 5, width: 20, height: 1 }, 4)];
        let click = Action::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: 6,
            row: 5,
            modifiers: KeyModifiers::NONE,
        });
        update(&mut app, click.clone());
        assert_eq!(picker(&app).cursor, 4);
        update(&mut app, click);
        assert_eq!((app.modal.is_none(), app.list.set), (true, Some(2022)));
    }

    #[test]
    fn year_picker_follows_tree_changes() {
        let mut app = app();
        update(&mut app, Action::YearPicker);
        update(&mut app, key(KeyCode::Down));
        let mut tree = sample_tree();
        tree.sets[1].progress = ProgressStatus::Loading;
        app.set_tree(tree);
        let p = picker(&app);
        assert_eq!((p.selected().unwrap().set, &p.items[1].progress), (2024, &ProgressStatus::Loading));
    }

    #[test]
    fn row_part_follows_progress_and_the_tab() {
        let mut app = app();
        // Day 1: part 1 solved → the row shows part 2; day 2 (nothing solved) shows part 1.
        assert_eq!(app.list.days[0].part, 2);
        assert_eq!(app.list.days[1].part, 1);
        let mut tree = sample_tree();
        tree.sets[0].puzzles[0].parts[0].solved = false;
        app.set_tree(tree);
        assert_eq!(app.list.days[0].part, 1, "unsolved part 1 is shown until it is solved");
        app.set_tree(sample_tree());
        // Enter opens day 1 at the row's part.
        update(&mut app, key(KeyCode::Enter));
        assert!(matches!(sends(&mut app).as_slice(), [Command::Open(p)] if p.puzzle == 1));
        assert_eq!(app.tab().unwrap().current_part(), 2);
        // `t` in the tab goes back to part 1: the row follows.
        app.tab_mut().unwrap().snap.visible_parts = 2;
        app.focus = Focus::Pane;
        update(&mut app, key(KeyCode::Char('t')));
        assert_eq!(app.tab().unwrap().current_part(), 1);
        assert_eq!(app.list.days[0].part, 1);
        // Enter on the row (already open) runs the samples of the row's part.
        update(&mut app, key(KeyCode::Esc));
        update(&mut app, key(KeyCode::Enter));
        assert!(
            matches!(sends(&mut app).as_slice(), [Command::RunSample { part, solution: None, sample: None }] if part.part == 1)
        );
        // Solving part 1 moves the tab, and so the row, to part 2.
        update(
            &mut app,
            Action::Core(Event::Submitted {
                part: PuzzleId::aoc(2025, 1).part(1),
                answer: "1".into(),
                outcome: SubmitOutcome::Correct,
            }),
        );
        assert_eq!(app.tab().unwrap().current_part(), 2);
        assert_eq!(app.list.days[0].part, 2);
    }

    #[test]
    fn single_solution_days_never_expand() {
        let mut app = app();
        app.take_effects();
        update(&mut app, key(KeyCode::Down)); // day 2: one solution
        assert_eq!(app.list.days[1].single().map(|s| s.name.as_str()), Some("only"));
        update(&mut app, key(KeyCode::Right));
        assert_eq!(app.list.rows.len(), 3, "no solution rows");
        update(&mut app, key(KeyCode::Enter));
        assert_eq!(app.list.rows.len(), 3, "Enter opens without expanding");
        assert!(matches!(sends(&mut app).as_slice(), [Command::Open(p)] if p.puzzle == 2));
        // Locked day: a notice, no command.
        update(&mut app, key(KeyCode::Down));
        update(&mut app, key(KeyCode::Enter));
        assert!(sends(&mut app).is_empty());
        assert!(app.status.as_ref().unwrap().text.contains("locked"));
    }

    #[test]
    fn multi_solution_days_expand_and_pick() {
        let mut app = app();
        app.take_effects();
        // Day 1, part 2: fast and slow.
        assert!(app.list.days[0].expandable());
        update(&mut app, key(KeyCode::Right));
        let keys: Vec<RowKey> = app.list.rows.iter().map(|r| r.key.clone()).collect();
        let d1 = PuzzleId::aoc(2025, 1);
        assert_eq!(
            keys[..3],
            [
                RowKey::Day(d1.clone()),
                RowKey::Solution(d1.clone(), sol("fast")),
                RowKey::Solution(d1.clone(), sol("slow"))
            ]
        );
        assert_eq!(app.list.rows.len(), 5);
        // → again moves into the solutions; Enter picks one (opening the day first).
        update(&mut app, key(KeyCode::Right));
        update(&mut app, key(KeyCode::Down));
        assert_eq!(app.list.current().unwrap().key, RowKey::Solution(d1.clone(), sol("slow")));
        update(&mut app, key(KeyCode::Enter));
        let cmds = sends(&mut app);
        assert!(
            matches!(cmds.as_slice(), [Command::Open(_), Command::PickSolution { part, solution }] if part.part == 2 && *solution == sol("slow")),
            "{cmds:?}"
        );
        assert_eq!(app.tab().unwrap().current_part(), 2);
        // Open now: Enter on a solution only picks it (PickSolution re-runs).
        update(&mut app, key(KeyCode::Up));
        update(&mut app, key(KeyCode::Enter));
        assert!(
            matches!(sends(&mut app).as_slice(), [Command::PickSolution { solution, .. }] if *solution == sol("fast"))
        );
        // ← goes to the day, ← again collapses.
        update(&mut app, key(KeyCode::Left));
        assert_eq!(app.list.current().unwrap().key, RowKey::Day(d1.clone()));
        update(&mut app, key(KeyCode::Left));
        assert_eq!(app.list.rows.len(), 3);
        // Enter on a collapsed multi-solution day expands it too (and runs, as it is open).
        update(&mut app, key(KeyCode::Enter));
        assert_eq!(app.list.rows.len(), 5);
        assert!(matches!(sends(&mut app).as_slice(), [Command::RunSample { .. }]));
        // Switching the tab to part 1 (also two solutions) keeps the day expanded.
        app.tab_mut().unwrap().snap.visible_parts = 2;
        update(&mut app, Action::TogglePart);
        assert_eq!((app.list.days[0].part, app.list.rows.len()), (1, 5));
    }

    #[test]
    fn mouse_on_year_arrows_and_rows() {
        let mut app = app();
        app.hits.year_prev = Some(Rect { x: 1, y: 0, width: 2, height: 1 });
        app.hits.year_next = Some(Rect { x: 8, y: 0, width: 3, height: 1 });
        app.hits.year_label = Some(Rect { x: 4, y: 0, width: 4, height: 1 });
        app.hits.tree = Rect { x: 1, y: 1, width: 30, height: 10 };
        let click = |x, y| {
            Action::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: x,
                row: y,
                modifiers: KeyModifiers::NONE,
            })
        };
        update(&mut app, click(2, 0));
        assert_eq!(app.list.set, Some(2024));
        update(&mut app, click(9, 0));
        assert_eq!(app.list.set, Some(2025));
        update(&mut app, click(5, 0));
        assert!(matches!(app.modal, Some(Modal::Years { .. })));
        app.modal = None;
        app.take_effects();
        // Click a row selects it, clicking it again opens it.
        update(&mut app, click(5, 2));
        assert_eq!(app.list.cursor, 1);
        update(&mut app, click(5, 2));
        assert!(matches!(sends(&mut app).as_slice(), [Command::Open(p)] if p.puzzle == 2));
    }

    #[test]
    fn tabs_views_and_reconcile() {
        let mut app = app();
        app.open_puzzle(PuzzleId::aoc(2025, 1));
        app.open_puzzle(PuzzleId::aoc(2025, 2));
        assert_eq!(app.active, 1);
        // Engine has only processed the first Open: the second stays as pending.
        app.set_tab_ids(vec![PuzzleId::aoc(2025, 1)]);
        assert_eq!(app.tabs.len(), 2);
        assert_eq!(app.tab().unwrap().id.puzzle, 2);
        let ctrl = |c| Action::Key(KeyEvent::new(c, KeyModifiers::CONTROL));
        update(&mut app, ctrl(KeyCode::Right));
        assert_eq!(app.active, 0);
        update(&mut app, ctrl(KeyCode::Left));
        assert_eq!(app.active, 1);
        // Tab from the tree focuses the pane, then cycles views; digits pick one.
        assert_eq!(app.focus, Focus::Tree);
        update(&mut app, key(KeyCode::Tab));
        assert_eq!((app.focus, app.tab().unwrap().view), (Focus::Pane, View::Output));
        update(&mut app, key(KeyCode::Tab));
        assert_eq!(app.tab().unwrap().view, View::Log);
        update(&mut app, key(KeyCode::Char('1')));
        assert_eq!(app.tab().unwrap().view, View::Description);
        update(&mut app, key(KeyCode::Esc));
        assert_eq!(app.focus, Focus::Tree);
        // Close: the engine still lists it for a moment; it must not come back.
        app.take_effects();
        update(&mut app, key(KeyCode::Char('w')));
        assert!(matches!(sends(&mut app).as_slice(), [Command::Close(p)] if p.puzzle == 2));
        app.set_tab_ids(vec![PuzzleId::aoc(2025, 1), PuzzleId::aoc(2025, 2)]);
        assert_eq!(app.tabs.len(), 1);
        app.set_tab_ids(vec![PuzzleId::aoc(2025, 1)]);
        assert!(app.pending_close.is_empty());
    }

    #[test]
    fn scrub_follow_and_play() {
        let mut app = app_with_run(10, true);
        app.focus = Focus::Pane;
        assert!(app.tab().unwrap().following());
        assert_eq!(app.tab().unwrap().timeline_pos(), (10, 9));
        update(&mut app, key(KeyCode::Left));
        assert_eq!(app.tab().unwrap().scrub, Some(8));
        // New frames arrive: the scrubbed position stays put.
        app.tab_mut().unwrap().snap.runs.values_mut().next().unwrap().frames = 20;
        assert_eq!(app.tab().unwrap().timeline_pos(), (20, 8));
        update(&mut app, key(KeyCode::Home));
        assert_eq!(app.tab().unwrap().scrub, Some(0));
        update(&mut app, key(KeyCode::Char(']')));
        assert_eq!(app.tab().unwrap().scrub, Some(1));
        update(&mut app, key(KeyCode::End));
        assert!(app.tab().unwrap().following());
        assert_eq!(app.tab().unwrap().timeline_pos(), (20, 19));
        // Play from the end restarts at the first frame, at 10 fps.
        update(&mut app, key(KeyCode::Char(' ')));
        assert!(app.tab().unwrap().playing);
        assert_eq!(app.tab().unwrap().scrub, Some(0));
        let t0 = Instant::now();
        update(&mut app, Action::Tick(t0));
        update(&mut app, Action::Tick(t0 + Duration::from_millis(50)));
        assert_eq!(app.tab().unwrap().scrub, Some(0));
        update(&mut app, Action::Tick(t0 + Duration::from_millis(100)));
        assert_eq!(app.tab().unwrap().scrub, Some(1));
        update(&mut app, Action::Tick(t0 + Duration::from_millis(300)));
        assert_eq!(app.tab().unwrap().scrub, Some(3));
        // Finished run: playback stops on the last frame.
        let r = app.tab_mut().unwrap().snap.runs.values_mut().next().unwrap();
        r.running = false;
        update(&mut app, Action::Tick(t0 + Duration::from_secs(60)));
        assert_eq!(app.tab().unwrap().scrub, Some(19));
        assert!(!app.tab().unwrap().playing);
        // Speed.
        update(&mut app, key(KeyCode::Char('+')));
        assert_eq!(app.fps(), 20);
        // A restarted run resets the scrubber to following.
        let t = app.tab_mut().unwrap();
        t.snap.runs.values_mut().next().unwrap().started_at = Utc::now() + chrono::Duration::seconds(5);
        t.sync_shown();
        assert!(t.following());
    }

    #[test]
    fn real_run_selection_and_submit_confirm() {
        let mut app = app_with_run(0, false);
        update(&mut app, key(KeyCode::Char('S')));
        assert!(app.modal.is_none());
        assert!(app.status.as_ref().unwrap().text.contains("press R"));
        update(&mut app, key(KeyCode::Char('R')));
        assert!(matches!(sends(&mut app).as_slice(), [Command::RunReal { part, solution: None }] if part.part == 1));
        let mut real = summary(1, sol("fast"), InputKindKey::Real, 0, false);
        real.started_at = Utc::now() + chrono::Duration::seconds(1);
        let t = app.tab_mut().unwrap();
        t.input = None;
        t.snap.runs.insert((1, real.key.clone()), real);
        assert_eq!(t.current_key().unwrap().1.input, InputKindKey::Real, "the newest run (real) is shown");
        // Cancel.
        update(&mut app, key(KeyCode::Char('S')));
        let Some(Modal::Confirm { lines, .. }) = &app.modal else { panic!("confirm expected") };
        assert!(lines.iter().any(|l| l.contains("ans1")), "{lines:?}");
        update(&mut app, key(KeyCode::Char('n')));
        assert!(app.modal.is_none());
        assert!(sends(&mut app).is_empty());
        // Accept.
        update(&mut app, key(KeyCode::Char('S')));
        update(&mut app, key(KeyCode::Char('q'))); // modal swallows global keys: cancels, doesn't quit
        assert!(!app.quit && app.modal.is_none());
        update(&mut app, key(KeyCode::Char('S')));
        update(&mut app, key(KeyCode::Enter));
        let cmds = sends(&mut app);
        assert!(
            matches!(cmds.as_slice(), [Command::Submit { part, answer }] if part.part == 1 && answer == "ans1"),
            "{cmds:?}"
        );
    }

    #[test]
    fn picker_modal_sends_pick() {
        let mut app = app_with_run(0, false);
        update(&mut app, key(KeyCode::Char('p')));
        let Some(Modal::Picker { items, cursor, .. }) = &app.modal else { panic!() };
        assert_eq!((items.len(), *cursor), (2, 0));
        update(&mut app, key(KeyCode::Down));
        update(&mut app, key(KeyCode::Enter));
        assert!(
            matches!(sends(&mut app).as_slice(), [Command::PickSolution { solution, .. }] if *solution == sol("slow"))
        );
    }

    #[test]
    fn scaffold_modal_defaults_from_selection() {
        let mut app = app();
        app.templates = vec!["python".into(), "rust".into()];
        update(&mut app, Action::TreeMove(1)); // day 2
        update(&mut app, key(KeyCode::Char('n')));
        let Some(Modal::Scaffold(f)) = &app.modal else { panic!() };
        assert_eq!((f.year.as_str(), f.day.as_str(), f.parts.as_str()), ("2025", "2", "1,2"));
        assert_eq!(f.name, "2025-day02");
        for c in "mine".chars() {
            update(&mut app, key(KeyCode::Char(c)));
        }
        update(&mut app, key(KeyCode::BackTab)); // template field
        update(&mut app, key(KeyCode::Right));
        update(&mut app, key(KeyCode::Enter));
        let cmds = sends(&mut app);
        let [Command::Scaffold(req)] = cmds.as_slice() else { panic!("{cmds:?}") };
        assert_eq!((req.template.as_str(), req.name.as_str(), req.day), ("rust", "mine", 2));
    }

    #[test]
    fn auth_required_opens_login_and_sends_token() {
        let mut app = app();
        update(&mut app, Action::Help);
        update(&mut app, Action::Core(Event::AuthRequired));
        assert!(matches!(app.modal, Some(Modal::Help)), "deferred while another modal is open");
        update(&mut app, key(KeyCode::Esc));
        assert!(matches!(app.modal, Some(Modal::Login { .. })));
        for c in "abc".chars() {
            update(&mut app, key(KeyCode::Char(c)));
        }
        update(&mut app, key(KeyCode::Enter));
        assert!(matches!(sends(&mut app).as_slice(), [Command::Login { token }] if token == "abc"));
        assert!(app.modal.is_none());
    }

    #[test]
    fn sample_editing_in_app_and_external() {
        let mut app = app_with_run(0, false);
        app.focus = Focus::Pane;
        update(&mut app, key(KeyCode::Char('4')));
        update(&mut app, key(KeyCode::Char('e')));
        let Some(Modal::Sample(f)) = &app.modal else { panic!() };
        assert_eq!(f.input.text(), "1\n2\n");
        assert_eq!(f.parts.len(), 2, "at least two parts");
        assert_eq!((f.parts[0].on, f.parts[0].answer.as_str(), f.parts[1].on), (true, "3", false));
        update(&mut app, key(KeyCode::Char('9')));
        // Tab: part 1's checkbox, its answer.
        update(&mut app, key(KeyCode::Tab));
        update(&mut app, key(KeyCode::Tab));
        update(&mut app, key(KeyCode::Backspace));
        update(&mut app, key(KeyCode::Char('4')));
        // Part 2's checkbox: Space checks it; then its answer.
        update(&mut app, key(KeyCode::Tab));
        update(&mut app, key(KeyCode::Char(' ')));
        update(&mut app, key(KeyCode::Tab));
        update(&mut app, key(KeyCode::Char('8')));
        update(&mut app, key(KeyCode::Enter));
        let cmds = sends(&mut app);
        let [Command::SetSample { index: Some(0), sample, .. }] = cmds.as_slice() else { panic!("{cmds:?}") };
        assert_eq!(
            (sample.input.as_str(), sample.expected_for(1), sample.expected_for(2)),
            ("1\n29\n", Some("4"), Some("8"))
        );
        // External editor: a new sample starts with the current part.
        app.editor = Some("vi".into());
        update(&mut app, key(KeyCode::Char('a')));
        let effects = app.take_effects();
        let [Effect::EditExternal { index: None, sample, .. }] = effects.as_slice() else { panic!("{effects:?}") };
        assert!(sample.applies(1) && !sample.applies(2));
        // A fetched sample is removed at once (a reset brings it back).
        update(&mut app, key(KeyCode::Char('x')));
        assert!(app.modal.is_none());
        assert!(matches!(sends(&mut app).as_slice(), [Command::RemoveSample { index: 0, .. }]));
        // One you added asks first.
        app.tab_mut().unwrap().snap.samples.samples[0].source = SampleSource::User;
        update(&mut app, key(KeyCode::Delete));
        assert!(matches!(app.modal, Some(Modal::Confirm { .. })));
        update(&mut app, key(KeyCode::Char('y')));
        assert!(matches!(sends(&mut app).as_slice(), [Command::RemoveSample { index: 0, .. }]));
        // X resets to the fetched samples after a confirm.
        update(&mut app, key(KeyCode::Char('X')));
        assert!(matches!(app.modal, Some(Modal::Confirm { .. })));
        update(&mut app, key(KeyCode::Char('y')));
        assert!(matches!(sends(&mut app).as_slice(), [Command::ResetSamples(_)]));
        // The real row runs the real input.
        update(&mut app, key(KeyCode::Down));
        update(&mut app, key(KeyCode::Enter));
        assert!(matches!(sends(&mut app).as_slice(), [Command::RunReal { .. }]));
    }

    #[test]
    fn compact_toggle_and_scroll_targets() {
        let mut app = app_with_run(3, false);
        app.focus = Focus::Pane;
        app.tab_mut().unwrap().view_ids = vec!["a".into(), "b".into()];
        update(&mut app, key(KeyCode::Char('c')));
        assert_eq!(app.tab().unwrap().compact, Some(true));
        update(&mut app, key(KeyCode::Char('c')));
        assert_eq!(app.tab().unwrap().compact, Some(false));
        update(&mut app, key(KeyCode::PageDown));
        assert_eq!(app.tab().unwrap().ctxs["a"].scroll, (0, PAGE as u16));
        update(&mut app, key(KeyCode::Char('v')));
        update(&mut app, key(KeyCode::Down));
        assert_eq!(app.tab().unwrap().ctxs["b"].scroll, (0, 1));
        // Log follow: scrolling up stops following, scrolling back to the bottom resumes.
        update(&mut app, key(KeyCode::Char('3')));
        app.tab_mut().unwrap().log_max = 50;
        update(&mut app, key(KeyCode::Up));
        assert_eq!(app.tab().unwrap().log_scroll, Some(49));
        update(&mut app, key(KeyCode::PageDown));
        assert_eq!(app.tab().unwrap().log_scroll, None);
    }

    #[test]
    fn quit_and_help() {
        let mut app = app();
        update(&mut app, key(KeyCode::Char('?')));
        assert!(matches!(app.modal, Some(Modal::Help)));
        update(&mut app, key(KeyCode::Char('?')));
        assert!(app.modal.is_none());
        update(&mut app, key(KeyCode::Char('q')));
        assert!(app.quit);
    }
}
