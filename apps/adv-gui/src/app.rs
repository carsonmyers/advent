//! [`AdvApp`]: the eframe application. Owns the [`AppCore`] (once a project is found), the dock,
//! per-tab state, dialogs and toasts.
//!
//! Per frame ([`AdvApp::show`]): drain core events → top bar → list panel → sync the dock with
//! `open_sessions()` → dock area (tabs) → dialogs → toasts → apply the collected [`Action`]s.

use crate::config_window::{ConfigWindow, add_solution_dir};
use crate::leaderboard_window::LeaderboardWindow;
use crate::list::{ListCtx, list_ui, list_view, neighbours, year_entries, year_picker_ui};
use crate::logic::{self, Tone};
use crate::modals::{DialogResult, EmptyFolderChoice, EmptyFolderDialog, LoginDialog, ScaffoldDialog, SubmitDialog};
use crate::tab::{TabCtx, TabState, tab_title, tab_ui};
use crate::toasts::Toasts;
use crate::{Action, tone_color};
use adv_app::{AppCore, Command, Event, TreeModel, days};
use adv_core::config::{ConfigLevel, ProjectKind};
use adv_core::{Project, PuzzleId, SolutionId};
use adv_viz_egui::EguiRegistry;
use egui::{RichText, Ui};
use egui_dock::tab_viewer::OnCloseResponse;
use egui_dock::{DockArea, DockState, TabViewer};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::time::Instant;

/// Builds the engine for a project (the binary uses `AppCore::start` with a repaint waker;
/// tests inject fake services).
pub type CoreStarter = Box<dyn FnMut(Project) -> anyhow::Result<AppCore>>;

/// What the top bar shows about credentials.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum AuthStatus {
    #[default]
    Unknown,
    /// A token is stored (where it came from), not yet validated.
    TokenFound(String),
    LoggedIn(Option<String>),
    /// The provider said not logged in / expired.
    Required,
}

impl AuthStatus {
    fn text(&self) -> String {
        match self {
            AuthStatus::Unknown => "auth: unknown".into(),
            AuthStatus::TokenFound(src) => format!("token: {src}"),
            AuthStatus::LoggedIn(Some(u)) => format!("logged in as {u}"),
            AuthStatus::LoggedIn(None) => "logged in".into(),
            AuthStatus::Required => "not logged in".into(),
        }
    }
}

/// Settings persisted through eframe storage.
pub const THEME_KEY: &str = "adv.theme";
/// The year shown in the left list (a set number, e.g. `2024`).
pub const YEAR_KEY: &str = "adv.year";

pub struct AdvApp {
    screen: Screen,
    starter: CoreStarter,
    toasts: Toasts,
    dark: bool,
    theme_dirty: bool,
    /// The persisted year, used to pick the year when a workspace starts.
    preferred_year: Option<u32>,
    /// The configuration window opened from the setup screen (the workspace has its own).
    setup_config: Option<ConfigWindow>,
}

enum Screen {
    /// No engine yet: the per-user configuration has no solution directory (or could not be
    /// loaded, then `project` is `None`). `dir` is the folder typed into the setup form.
    Setup {
        project: Option<Box<Project>>,
        dir: String,
        error: Option<String>,
    },
    Ready(Box<Workspace>),
}

/// Add the typed folder (created if missing) to the per-user configuration and save it. With no
/// loaded configuration (it failed to load), only retry loading it.
fn setup_project(project: Option<Box<Project>>, dir: &str) -> Result<Project, String> {
    let mut project = match project {
        Some(p) => *p,
        None => return Project::user().map_err(|e| e.to_string()),
    };
    let dir = adv_core::config::expand_home(dir.trim());
    if dir.as_os_str().is_empty() || !dir.is_absolute() {
        return Err("enter an absolute folder path".into());
    }
    add_solution_dir(&mut project, &dir, ConfigLevel::User)?;
    Ok(project)
}

/// The folder the setup form suggests: `~/advent`.
fn suggested_solution_dir() -> String {
    adv_core::config::expand_home("~/advent").display().to_string()
}

struct Workspace {
    core: AppCore,
    registry: EguiRegistry,
    dock: DockState<PuzzleId>,
    tabs: HashMap<PuzzleId, TabState>,
    /// Tabs closed in the dock whose `Close` the engine has not applied yet.
    closing: HashSet<PuzzleId>,
    focus: Option<PuzzleId>,
    tree: TreeModel,
    /// The year the list shows ([`days::default_set`] until the user picks one).
    year: Option<u32>,
    /// The year the user chose (or the persisted one); kept even if the tree lacks it for now.
    preferred_year: Option<u32>,
    /// The year `select_set` was last called for.
    year_requested: Option<u32>,
    auth: AuthStatus,
    submit: Option<SubmitDialog>,
    scaffold: Option<ScaffoldDialog>,
    login: Option<LoginDialog>,
    config: Option<ConfigWindow>,
    empty_folder: Option<EmptyFolderDialog>,
    leaderboards: Option<LeaderboardWindow>,
}

/// Renderer registry: builtin + custom (`asm`, …) kinds.
pub fn egui_registry() -> EguiRegistry {
    let mut r = EguiRegistry::builtin();
    adv_viz_custom::register_egui(&mut r);
    r
}

/// View-kind registry for timelines: builtin + custom kinds.
pub fn kind_registry() -> adv_viz::KindRegistry {
    let mut k = adv_viz::KindRegistry::builtin();
    adv_viz_custom::register_kinds(&mut k);
    k
}

impl Workspace {
    fn new(core: AppCore, preferred_year: Option<u32>) -> Self {
        let tree = core.tree();
        let year = days::default_set(&tree, preferred_year, None);
        let mut dock = DockState::new(Vec::new());
        let mut tabs = HashMap::new();
        for id in core.open_sessions() {
            dock.push_to_first_leaf(id.clone());
            tabs.insert(id.clone(), TabState::new(id));
        }
        Self {
            core,
            registry: egui_registry(),
            dock,
            tabs,
            closing: HashSet::new(),
            focus: None,
            tree,
            year,
            preferred_year,
            year_requested: None,
            auth: AuthStatus::Unknown,
            submit: None,
            scaffold: None,
            login: None,
            config: None,
            empty_folder: None,
            leaderboards: None,
        }
    }

    /// Act on the empty-folder dialog's choice.
    fn empty_folder_choice(&mut self, choice: EmptyFolderChoice, toasts: &mut Toasts) {
        let Some(dialog) = &self.empty_folder else { return };
        let dir = dialog.dir.clone();
        let now = Instant::now();
        match choice {
            EmptyFolderChoice::Open => return,
            EmptyFolderChoice::Cancel => {}
            EmptyFolderChoice::AddAsDirectory(level) => {
                let mut project = self.core.project();
                match add_solution_dir(&mut project, &dir, level) {
                    Ok(m) => {
                        toasts.push(m, Tone::Good, now);
                        self.core.send(Command::ReloadConfig);
                        if let Some(w) = &mut self.config {
                            w.refresh();
                        }
                    }
                    Err(e) => toasts.push(e, Tone::Bad, now),
                }
            }
            EmptyFolderChoice::NewSolution => {
                let year = self.year.unwrap_or_else(|| chrono::Datelike::year(&chrono::Utc::now()) as u32);
                let id =
                    self.dock.find_active_focused().map(|(_, t)| t.clone()).unwrap_or_else(|| PuzzleId::aoc(year, 1));
                let mut defaults = self.core.new_solution_defaults();
                defaults.parent = Some(dir.clone());
                let mut d =
                    ScaffoldDialog::new(self.core.templates(), &id, None, self.core.parts_per_puzzle(), &defaults);
                // An empty folder becomes the solution itself; otherwise the solution goes inside.
                let empty = std::fs::read_dir(&dir).map(|mut r| r.next().is_none()).unwrap_or(false);
                if empty && let (Some(parent), Some(name)) = (dir.parent(), dir.file_name()) {
                    d.location = parent.display().to_string();
                    d.folder = name.to_string_lossy().into_owned();
                    d.folder_edited = true;
                }
                self.scaffold = Some(d);
            }
        }
        self.empty_folder = None;
    }

    fn refresh_tree(&mut self) {
        self.tree = self.core.tree();
        self.fix_year();
    }

    /// Keep `year` valid for the current tree, preferring the user's choice.
    fn fix_year(&mut self) {
        self.year = days::default_set(&self.tree, self.preferred_year.or(self.year), None);
    }

    /// Show `year` (user choice or restored setting).
    fn set_year(&mut self, year: u32) {
        self.preferred_year = Some(year);
        self.fix_year();
    }

    fn handle_events(&mut self, toasts: &mut Toasts) {
        let now = Instant::now();
        let mut tree_changed = false;
        for ev in self.core.drain_events() {
            match ev {
                Event::TreeChanged => tree_changed = true,
                Event::AuthRequired => {
                    self.auth = AuthStatus::Required;
                    if self.login.is_none() {
                        self.login = Some(LoginDialog::new(LOGIN_SERVICE));
                    }
                    toasts.push("Not logged in: log in to fetch descriptions, inputs and submit.", Tone::Warn, now);
                }
                Event::LoggedIn { user } => {
                    toasts.push(
                        match &user {
                            Some(u) => format!("Logged in as {u}"),
                            None => "Logged in".into(),
                        },
                        Tone::Good,
                        now,
                    );
                    self.auth = AuthStatus::LoggedIn(user);
                    self.login = None;
                }
                Event::Notice(m) => toasts.push(m, Tone::Neutral, now),
                Event::Error(m) => {
                    if let Some(l) = &mut self.login
                        && l.pending
                    {
                        l.pending = false;
                        l.error = Some(m.clone());
                    }
                    toasts.push(m, Tone::Bad, now);
                }
                Event::Submitted { part, answer, outcome } => {
                    let (text, tone) = logic::submit_outcome_text(part.part, &answer, &outcome);
                    toasts.push(text, tone, now);
                }
                Event::Scaffolded { dir } => toasts.push(format!("Created {}", dir.display()), Tone::Good, now),
                Event::NoSolutionsFound(dir) => {
                    self.empty_folder = Some(EmptyFolderDialog::new(dir, &self.core.project()));
                }
                // The leaderboards window reads `core.leaderboards` every frame it is open.
                Event::SessionChanged(_) | Event::Run { .. } | Event::LeaderboardsChanged => {}
            }
        }
        if tree_changed {
            self.refresh_tree();
        }
    }

    fn sync_dock(&mut self) {
        let open = self.core.open_sessions();
        self.closing.retain(|id| open.contains(id));
        let wanted: Vec<PuzzleId> = open.iter().filter(|id| !self.closing.contains(id)).cloned().collect();
        let in_dock: Vec<PuzzleId> = self.dock.iter_all_tabs().map(|(_, t)| t.clone()).collect();
        let (add, remove) = logic::sync_tabs(&in_dock, &wanted);
        if !remove.is_empty() {
            self.dock.retain_tabs(|t| !remove.contains(t));
            for id in &remove {
                self.tabs.remove(id);
            }
        }
        for id in add {
            self.tabs.entry(id.clone()).or_insert_with(|| TabState::new(id.clone()));
            self.dock.push_to_first_leaf(id);
        }
        if let Some(id) = self.focus.clone()
            && let Some(path) = self.dock.find_tab(&id)
        {
            let _ = self.dock.set_active_tab(path);
            self.dock.set_focused_node_and_surface(path.node_path());
            self.focus = None;
        }
    }

    fn ui(&mut self, ui: &mut Ui, toasts: &mut Toasts, dark: &mut bool, theme_dirty: &mut bool) {
        self.handle_events(toasts);
        let mut actions: Vec<Action> = Vec::new();

        // ------------------------------------------------------------ top bar
        egui::Panel::top("adv-top").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new("adv").strong());
                ui.weak(self.core.provider_labels().event);
                ui.separator();
                if ui.button("⟳ Refresh").on_hover_text("rediscover solutions and refresh progress").clicked() {
                    actions.push(Action::Send(Command::Refresh));
                }
                let open = ui.button("📂 Open folder…").on_hover_text(
                    "add the solution in a folder, or every solution below it; it is remembered wherever it lives",
                );
                if open.clicked()
                    && let Some(dir) = rfd::FileDialog::new().set_title("Open solutions").pick_folder()
                {
                    actions.push(Action::Send(Command::AddSolutions(dir)));
                }
                if ui
                    .button("⚙ Config")
                    .on_hover_text("configuration files, solution directories and the values in effect")
                    .clicked()
                {
                    actions.push(Action::OpenConfig);
                }
                if ui
                    .button("🏆 Leaderboards")
                    .on_hover_text("your position on your private leaderboards, for the year the list shows")
                    .clicked()
                {
                    actions.push(Action::OpenLeaderboards);
                }
                ui.separator();
                let color = match self.auth {
                    AuthStatus::Required => tone_color(ui, Tone::Warn),
                    AuthStatus::LoggedIn(_) => tone_color(ui, Tone::Good),
                    _ => ui.visuals().weak_text_color(),
                };
                ui.label(RichText::new(self.auth.text()).color(color));
                if ui.button("Login…").clicked() {
                    actions.push(Action::Login);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if *dark { "☀ Light" } else { "🌙 Dark" };
                    if ui.button(label).on_hover_text("toggle the theme").clicked() {
                        *dark = !*dark;
                        *theme_dirty = true;
                    }
                });
            });
        });

        // ------------------------------------------------------------ list
        if let Some(year) = self.year
            && self.year_requested != Some(year)
        {
            self.year_requested = Some(year);
            self.core.select_set(year);
        }
        let active = self.dock.find_active_focused().map(|(_, t)| t.clone());
        let mut selected: BTreeMap<PuzzleId, BTreeMap<u8, SolutionId>> = BTreeMap::new();
        for id in self.tabs.keys() {
            if let Some(m) = self.core.with_session(id, |s| s.selected.clone()) {
                selected.insert(id.clone(), m);
            }
        }
        let rows = match self.year {
            Some(year) => list_view(&self.tree, year, self.core.provider_labels().puzzle, |id| {
                self.tabs.get(id).and_then(TabState::list_part)
            }),
            None => Vec::new(),
        };
        egui::Panel::left("adv-tree").resizable(true).default_size(340.0).min_size(200.0).show(ui, |ui| {
            actions.extend(year_picker_ui(ui, &year_entries(&self.tree, chrono::Utc::now()), self.year));
            ui.separator();
            egui::ScrollArea::vertical().id_salt("adv-tree-scroll").auto_shrink([false, false]).show(ui, |ui| {
                let cx = ListCtx { selected: &selected, active: active.as_ref() };
                actions.extend(list_ui(ui, &rows, &cx));
            });
        });

        // ------------------------------------------------------------ dock
        self.sync_dock();
        egui::CentralPanel::default().show(ui, |ui| {
            if self.dock.iter_all_tabs().next().is_none() {
                ui.vertical_centered(|ui| {
                    ui.add_space(40.0);
                    ui.heading("No puzzle open");
                    ui.label("Click a day in the list to open it. Right-click for “New solution…”.");
                });
                return;
            }
            let mut viewer = Viewer {
                tabs: &mut self.tabs,
                closing: &mut self.closing,
                cx: TabCtx { core: &self.core, registry: &self.registry, tree: &self.tree, actions: &mut actions },
            };
            DockArea::new(&mut self.dock)
                .id(egui::Id::unique("adv-dock"))
                .style(egui_dock::Style::from_egui(ui.style().as_ref()))
                .show_add_buttons(false)
                .show_close_buttons(true)
                .show_leaf_close_all_buttons(false)
                .show_inside(ui, &mut viewer);
        });

        // ------------------------------------------------------------ dialogs
        let ctx = ui.ctx().clone();
        if let Some(d) = &self.submit {
            match d.ui(&ctx) {
                DialogResult::Open => {}
                DialogResult::Cancel => self.submit = None,
                DialogResult::Send(c) => {
                    actions.push(Action::Send(c));
                    self.submit = None;
                }
            }
        }
        if let Some(d) = &mut self.scaffold {
            match d.ui(&ctx) {
                DialogResult::Open => {}
                DialogResult::Cancel => self.scaffold = None,
                DialogResult::Send(c) => {
                    actions.push(Action::Send(c));
                    self.scaffold = None;
                }
            }
        }
        if let Some(d) = &mut self.login {
            match d.ui(&ctx) {
                DialogResult::Open => {}
                DialogResult::Cancel => self.login = None,
                DialogResult::Send(c) => {
                    d.pending = true;
                    d.error = None;
                    actions.push(Action::Send(c));
                }
            }
        }
        if let Some(d) = &mut self.empty_folder {
            let choice = d.ui(&ctx);
            self.empty_folder_choice(choice, toasts);
        }
        if let Some(w) = &mut self.config {
            let out = w.ui(&ctx);
            if out.reload {
                actions.push(Action::Send(Command::ReloadConfig));
            }
            for dir in out.forget {
                w.forgotten(&dir);
                actions.push(Action::Send(Command::ForgetSolution(dir)));
            }
            if out.closed {
                self.config = None;
            }
        }
        if let Some(w) = &mut self.leaderboards
            && let Some(year) = self.year
        {
            if let Some(c) = w.request(year) {
                actions.push(Action::Send(c));
            }
            let view = self.core.leaderboards(year);
            let years = neighbours(&year_entries(&self.tree, chrono::Utc::now()), year);
            let core = &self.core;
            let out = w.ui(&ctx, &view, years, |id| core.leaderboard_url(year, id));
            actions.extend(out.actions);
            if out.closed {
                self.leaderboards = None;
            }
        }

        self.apply(actions);
    }

    fn apply(&mut self, actions: Vec<Action>) {
        for a in actions {
            match a {
                Action::Send(c) => {
                    if let Command::Open(id) = &c {
                        self.closing.remove(id);
                    }
                    self.core.send(c);
                }
                Action::Focus(id) => self.focus = Some(id),
                Action::SelectSet(set) => {
                    self.set_year(set);
                    if let Some(year) = self.year
                        && self.year_requested != Some(year)
                    {
                        self.year_requested = Some(year);
                        self.core.select_set(year);
                    }
                }
                Action::Scaffold { id, part } => {
                    let defaults = self.core.new_solution_defaults();
                    let templates = self.core.templates();
                    let ppp = self.core.parts_per_puzzle();
                    self.scaffold = Some(ScaffoldDialog::new(templates, &id, part, ppp, &defaults));
                }
                Action::Submit(d) => self.submit = Some(d),
                Action::OpenConfig => {
                    if self.config.is_none() {
                        self.config = Some(ConfigWindow::new(self.core.project(), true));
                    }
                }
                Action::Login => {
                    if self.login.is_none() {
                        self.login = Some(LoginDialog::new(LOGIN_SERVICE));
                    }
                }
                Action::OpenLeaderboards => {
                    self.leaderboards.get_or_insert_with(LeaderboardWindow::new);
                }
            }
        }
    }
}

/// Login service id (the engine uses `provider.event()`; every shipped provider is AoC).
const LOGIN_SERVICE: &str = adv_core::EventId::AOC;

struct Viewer<'a, 'b> {
    tabs: &'a mut HashMap<PuzzleId, TabState>,
    closing: &'a mut HashSet<PuzzleId>,
    cx: TabCtx<'b>,
}

impl TabViewer for Viewer<'_, '_> {
    type Tab = PuzzleId;

    fn id(&mut self, tab: &mut PuzzleId) -> egui::Id {
        egui::Id::unique(("adv-tab", &*tab))
    }

    fn title(&mut self, tab: &mut PuzzleId) -> egui::WidgetText {
        tab_title(self.cx.tree, tab).into()
    }

    fn ui(&mut self, ui: &mut Ui, tab: &mut PuzzleId) {
        let state = self.tabs.entry(tab.clone()).or_insert_with(|| TabState::new(tab.clone()));
        tab_ui(ui, state, &mut self.cx);
    }

    fn on_close(&mut self, tab: &mut PuzzleId) -> OnCloseResponse {
        self.cx.actions.push(Action::Send(Command::Close(tab.clone())));
        self.closing.insert(tab.clone());
        self.tabs.remove(tab);
        OnCloseResponse::Close
    }

    fn scroll_bars(&self, _tab: &PuzzleId) -> [bool; 2] {
        [false, false]
    }
}

impl AdvApp {
    /// Open the project for `cwd` ([`Project::locate`]: a local `.adv/` project at or above it,
    /// else the per-user one) and start the engine with `starter`. A per-user configuration
    /// without solution directories shows the setup screen instead.
    pub fn new(cwd: PathBuf, starter: CoreStarter) -> Self {
        Self::with_located(Project::locate(&cwd), starter)
    }

    /// [`new`](Self::new) with the project already looked up (tests use a temporary per-user one).
    pub fn with_located(found: Result<Project, adv_core::config::ProjectError>, starter: CoreStarter) -> Self {
        let mut app = Self {
            screen: Screen::Setup { project: None, dir: suggested_solution_dir(), error: None },
            starter,
            toasts: Toasts::default(),
            dark: true,
            theme_dirty: true,
            preferred_year: None,
            setup_config: None,
        };
        match found {
            Ok(p) if p.solution_roots().is_empty() && !matches!(p.kind, ProjectKind::Local) => {
                app.screen = Screen::Setup { project: Some(Box::new(p)), dir: suggested_solution_dir(), error: None };
            }
            Ok(p) => app.start(p),
            Err(e) => {
                app.screen = Screen::Setup { project: None, dir: suggested_solution_dir(), error: Some(e.to_string()) }
            }
        }
        app
    }

    /// Start the engine for `project`; on failure stay on (or go to) the setup screen.
    fn start(&mut self, project: Project) {
        let keep = project.clone();
        match (self.starter)(project) {
            Ok(core) => self.screen = Screen::Ready(Box::new(Workspace::new(core, self.preferred_year))),
            Err(e) => {
                let dir = match &self.screen {
                    Screen::Setup { dir, .. } => dir.clone(),
                    Screen::Ready(_) => suggested_solution_dir(),
                };
                self.screen = Screen::Setup {
                    project: Some(Box::new(keep)),
                    dir,
                    error: Some(format!("could not start: {e:#}")),
                };
            }
        }
    }

    /// Wrap an already started engine (tests).
    pub fn with_core(core: AppCore) -> Self {
        Self {
            screen: Screen::Ready(Box::new(Workspace::new(core, None))),
            starter: Box::new(|_| anyhow::bail!("already started")),
            toasts: Toasts::default(),
            dark: true,
            theme_dirty: true,
            preferred_year: None,
            setup_config: None,
        }
    }

    /// Restore the persisted settings (theme, year) from eframe storage.
    pub fn load_settings(&mut self, storage: &dyn eframe::Storage) {
        if let Some(theme) = storage.get_string(THEME_KEY) {
            self.set_dark(theme != "light");
        }
        if let Some(year) = storage.get_string(YEAR_KEY).and_then(|y| y.trim().parse().ok()) {
            self.set_year(year);
        }
    }

    /// Write the persisted settings (theme, year) to eframe storage.
    pub fn save_settings(&self, storage: &mut dyn eframe::Storage) {
        storage.set_string(THEME_KEY, if self.dark { "dark" } else { "light" }.into());
        if let Some(year) = self.year() {
            storage.set_string(YEAR_KEY, year.to_string());
        }
    }

    /// The year the left list shows (or, before a project is open, the preferred one).
    pub fn year(&self) -> Option<u32> {
        match &self.screen {
            Screen::Ready(w) => w.year,
            Screen::Setup { .. } => self.preferred_year,
        }
    }

    /// Show `year` in the left list (as the year picker does); it is persisted on save.
    pub fn set_year(&mut self, year: u32) {
        self.preferred_year = Some(year);
        if let Screen::Ready(w) = &mut self.screen {
            w.apply(vec![Action::SelectSet(year)]);
        }
    }

    /// The engine, when a project is open.
    pub fn core(&self) -> Option<&AppCore> {
        match &self.screen {
            Screen::Ready(w) => Some(&w.core),
            Screen::Setup { .. } => None,
        }
    }

    pub fn has_project(&self) -> bool {
        matches!(self.screen, Screen::Ready(_))
    }

    pub fn set_auth_status(&mut self, s: AuthStatus) {
        if let Screen::Ready(w) = &mut self.screen {
            w.auth = s;
        }
    }

    pub fn set_dark(&mut self, dark: bool) {
        self.dark = dark;
        self.theme_dirty = true;
    }

    pub fn is_dark(&self) -> bool {
        self.dark
    }

    /// Ask for a tab to come to the front, opening the puzzle if needed.
    pub fn open(&mut self, id: PuzzleId) {
        if let Screen::Ready(w) = &mut self.screen {
            w.apply(vec![Action::Send(Command::Open(id.clone())), Action::Focus(id)]);
        }
    }

    /// Open the submit confirmation for `answer` (as the Submit… button does).
    pub fn request_submit(&mut self, part: adv_core::PartRef, answer: String) {
        if let Screen::Ready(w) = &mut self.screen {
            w.apply(vec![Action::Submit(SubmitDialog { part, answer, title: String::new() })]);
        }
    }

    pub fn submit_dialog_open(&self) -> bool {
        matches!(&self.screen, Screen::Ready(w) if w.submit.is_some())
    }

    pub fn login_dialog_open(&self) -> bool {
        matches!(&self.screen, Screen::Ready(w) if w.login.is_some())
    }

    /// Open the configuration window (as the ⚙ Config button does).
    pub fn open_config(&mut self) {
        match &mut self.screen {
            Screen::Ready(w) => w.apply(vec![Action::OpenConfig]),
            Screen::Setup { project: Some(p), .. } => {
                self.setup_config.get_or_insert_with(|| ConfigWindow::new((**p).clone(), false));
            }
            Screen::Setup { project: None, .. } => {}
        }
    }

    /// Open the private leaderboards window (the 🏆 button).
    pub fn open_leaderboards(&mut self) {
        if let Screen::Ready(w) = &mut self.screen {
            w.apply(vec![Action::OpenLeaderboards]);
        }
    }

    pub fn leaderboards_open(&self) -> bool {
        matches!(&self.screen, Screen::Ready(w) if w.leaderboards.is_some())
    }

    pub fn config_open(&self) -> bool {
        match &self.screen {
            Screen::Ready(w) => w.config.is_some(),
            Screen::Setup { .. } => self.setup_config.is_some(),
        }
    }

    /// The folder of the open "No solutions in this folder" dialog.
    pub fn empty_folder_dialog(&self) -> Option<PathBuf> {
        match &self.screen {
            Screen::Ready(w) => w.empty_folder.as_ref().map(|d| d.dir.clone()),
            Screen::Setup { .. } => None,
        }
    }

    /// Answer the "No solutions in this folder" dialog (as its buttons do).
    pub fn choose_empty_folder(&mut self, choice: EmptyFolderChoice) {
        if let Screen::Ready(w) = &mut self.screen {
            w.empty_folder_choice(choice, &mut self.toasts);
        }
    }

    pub fn scaffold_dialog(&self) -> Option<&ScaffoldDialog> {
        match &self.screen {
            Screen::Ready(w) => w.scaffold.as_ref(),
            Screen::Setup { .. } => None,
        }
    }

    /// Draw one frame into the root `Ui`. Never blocks.
    pub fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if self.theme_dirty {
            ctx.set_theme(if self.dark { egui::Theme::Dark } else { egui::Theme::Light });
            self.theme_dirty = false;
        }
        let mut start: Option<Project> = None;
        let mut open_config = false;
        match &mut self.screen {
            Screen::Ready(w) => w.ui(ui, &mut self.toasts, &mut self.dark, &mut self.theme_dirty),
            Screen::Setup { project, dir, error } => {
                egui::CentralPanel::default().show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(60.0);
                        ui.heading("Where are your solutions?");
                        ui.add_space(8.0);
                        ui.label(
                            "adv looks for solutions (folders with an adv.toml) in the folders you list.\n\
                             Pick one to start with; new solutions are created there. Add more later\n\
                             in ⚙ Config, with `adv config add-dir <DIR>`, or by editing the config file.",
                        );
                        if let Some(p) = project.as_ref() {
                            ui.add_space(4.0);
                            ui.weak(format!("config: {}", p.config_path().display()));
                            if ui.button("⚙ Configuration…").clicked() {
                                open_config = true;
                            }
                        }
                        ui.add_space(8.0);
                        ui.add(egui::TextEdit::singleline(dir).desired_width(420.0));
                        ui.add_space(4.0);
                        let label = if project.is_some() { "Use this folder" } else { "Retry" };
                        if ui.button(RichText::new(label).strong()).clicked() {
                            match setup_project(project.take(), dir) {
                                Ok(p) => start = Some(p),
                                Err(e) => *error = Some(e),
                            }
                        }
                        if let Some(e) = error {
                            ui.add_space(8.0);
                            ui.colored_label(ui.visuals().error_fg_color, e.as_str());
                        }
                    });
                });
            }
        }
        if open_config {
            self.open_config();
        }
        // The setup screen's configuration window: a solution directory added there starts the
        // workspace.
        if let Some(w) = &mut self.setup_config
            && let Screen::Setup { project, .. } = &mut self.screen
        {
            let out = w.ui(&ctx);
            if out.reload {
                let p = w.project().clone();
                if p.solution_roots().is_empty() {
                    *project = Some(Box::new(p));
                } else {
                    start = Some(p);
                }
            }
            if out.closed || start.is_some() {
                self.setup_config = None;
            }
        }
        if let Some(p) = start {
            self.start(p);
        }
        self.toasts.ui(&ctx);
    }
}

impl eframe::App for AdvApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        self.save_settings(storage);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn setup_adds_and_saves_the_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = tmp.path().join("cfg").join("config.toml");
        let user = || Some(Box::new(Project::user_at(&cfg, &tmp.path().join("data")).unwrap()));
        assert!(setup_project(user(), "relative/dir").unwrap_err().contains("absolute"));
        let dir = tmp.path().join("sols");
        let p = setup_project(user(), &dir.display().to_string()).unwrap();
        assert!(dir.is_dir() && cfg.is_file());
        assert_eq!(p.solution_roots().len(), 1);
        assert_eq!(Project::user_at(&cfg, &tmp.path().join("data")).unwrap().solution_roots(), p.solution_roots());
    }
}
