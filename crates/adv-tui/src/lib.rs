//! # adv-tui
//!
//! The terminal UI, started by running `adv` with no verb. **Contract (wave 0); WP 3a.**
//!
//! Layout: the puzzle list (one year, one row per day) on the left; tabs of open puzzles on the
//! right, each with Description / Output (scene + timeline bar) / Log / Runs sub-views.
//! Keys: Enter open/run samples · R run real · S submit (confirm modal) · ←/→ scrub ·
//! space play/pause · n new solution · f fetch · Tab focus pane / next view · q quit
//! (`?` in the app lists them all; see `GUIDE.md`).
//!
//! Structure: [`App`] is the whole UI state, [`update`] the pure state machine
//! (`Action` → state + queued [`Effect`]s), [`draw`] renders an `App` (plus scenes and logs
//! borrowed through [`CoreView`]) into a ratatui `Frame`. [`run`] is the terminal event loop.

use adv_app::{AppCore, AppOptions, Command};
use adv_core::{Project, PuzzleId};
use crossterm::event::{self, DisableMouseCapture, EnableMouseCapture};
use crossterm::execute;
use crossterm::terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use std::io::Stdout;
use std::time::{Duration, Instant};

pub mod app;
pub mod doc;
pub mod editor;
pub mod list;
pub mod modal;
pub mod ui;

pub use app::{Action, App, Effect, Focus, TabState, View, action_for_key, update};
pub use ui::{CoreView, draw};

#[derive(Debug, Clone, Default)]
pub struct TuiOptions {
    /// Puzzle to open on start (from `adv -y 2025 -d 3`).
    pub open: Option<PuzzleId>,
}

/// Input poll timeout (≈ 30 fps).
const POLL: Duration = Duration::from_millis(33);

/// Run the TUI until the user quits. Restores the terminal on exit and on panic. **WP 3a.**
pub fn run(project: Project, options: TuiOptions) -> anyhow::Result<()> {
    let mut kinds = adv_viz::KindRegistry::builtin();
    adv_viz_custom::register_kinds(&mut kinds);
    let core = AppCore::start(project, AppOptions { kinds: Some(kinds), waker: None, offline: false })?;
    run_with_core(&core, options)
}

/// Build the [`App`] for an engine (TUI registry with custom renderers, labels, editor, the
/// `open` puzzle) and do a first [`App::sync`]. Shared by [`run`] and tests.
pub fn new_app(core: &AppCore, options: &TuiOptions) -> App {
    let mut tui = adv_viz_tui::TuiRegistry::builtin();
    adv_viz_custom::register_tui(&mut tui);
    let mut app = App::new(tui, core.parts_per_puzzle());
    app.event_label = core.provider_labels().event.to_string();
    if let Some(id) = &options.open {
        app.event = id.event.to_string();
    }
    app.editor = editor::editor_from_env();
    app.initial_open = options.open.clone();
    app.sync(core);
    if let Some(id) = options.open.clone() {
        app.open_puzzle(id);
        app.focus = Focus::Pane;
    }
    app
}

/// Execute queued effects against the engine (everything but external edits, which need the
/// terminal; those are returned).
pub fn apply_effects(app: &mut App, core: &AppCore) -> Vec<Effect> {
    let mut deferred = Vec::new();
    for e in app.take_effects() {
        match e {
            Effect::Send(cmd) => core.send(cmd),
            Effect::SelectSet(s) => core.select_set(s),
            e @ Effect::EditExternal { .. } => deferred.push(e),
        }
    }
    deferred
}

/// The event loop on an existing engine.
pub fn run_with_core(core: &AppCore, options: TuiOptions) -> anyhow::Result<()> {
    let mut app = new_app(core, &options);
    let mut term = TermGuard::enter()?;
    loop {
        for e in apply_effects(&mut app, core) {
            if let Effect::EditExternal { part, index, sample } = e {
                edit_external(&mut term, &mut app, core, part, index, sample);
            }
        }
        if app.quit {
            break;
        }
        if app.dirty {
            app.dirty = false;
            term.terminal.draw(|f| draw(f, &mut app, core))?;
        }
        if event::poll(POLL)? {
            // Drain everything that is ready so a burst of keys/wheel events costs one redraw.
            loop {
                match event::read()? {
                    event::Event::Key(k) => update(&mut app, Action::Key(k)),
                    event::Event::Mouse(m) => update(&mut app, Action::Mouse(m)),
                    event::Event::Resize(..) => update(&mut app, Action::Resize),
                    event::Event::Paste(s) => {
                        for c in s.chars().filter(|c| *c != '\r') {
                            let code = if c == '\n' { event::KeyCode::Enter } else { event::KeyCode::Char(c) };
                            update(&mut app, Action::Key(event::KeyEvent::new(code, event::KeyModifiers::NONE)));
                        }
                    }
                    _ => {}
                }
                if app.quit || !event::poll(Duration::ZERO)? {
                    break;
                }
            }
        }
        for ev in core.drain_events() {
            app.on_event(ev);
        }
        app.sync(core);
        update(&mut app, Action::Tick(Instant::now()));
    }
    Ok(())
}

/// Suspend the TUI, edit the sample in `$EDITOR`, resume, send `SetSample`.
fn edit_external(
    term: &mut TermGuard,
    app: &mut App,
    core: &AppCore,
    part: adv_core::PartRef,
    index: Option<usize>,
    sample: adv_core::samples::Sample,
) {
    let Some(editor) = app.editor.clone() else { return };
    let path = std::env::temp_dir().join(format!("adv-sample-{}-{}.txt", std::process::id(), part.part));
    let result = (|| -> anyhow::Result<Option<adv_core::samples::Sample>> {
        std::fs::write(&path, editor::format_sample(&part, &sample))?;
        term.suspend()?;
        let status = editor::spawn_editor(&editor, &path);
        term.resume()?;
        let status = status?;
        if !status.success() {
            anyhow::bail!("{editor} exited with {status}");
        }
        let text = std::fs::read_to_string(&path)?;
        Ok(editor::parse_sample(&text, &sample, part.part))
    })();
    let _ = std::fs::remove_file(&path);
    match result {
        Ok(Some(s)) => {
            core.send(Command::SetSample { puzzle: part.puzzle.clone(), index, sample: s });
            app.notice("sample saved");
        }
        Ok(None) => app.error("the \"---\" separator line is missing; sample not saved"),
        Err(e) => app.error(format!("editor: {e}")),
    }
    let _ = term.terminal.clear();
    app.dirty = true;
}

/// Raw mode + alternate screen + mouse capture, restored on drop and on panic.
struct TermGuard {
    terminal: Terminal<CrosstermBackend<Stdout>>,
}

fn restore_terminal() {
    let _ = disable_raw_mode();
    let _ = execute!(std::io::stdout(), DisableMouseCapture, LeaveAlternateScreen, crossterm::cursor::Show);
}

impl TermGuard {
    fn enter() -> anyhow::Result<Self> {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            restore_terminal();
            prev(info);
        }));
        enable_raw_mode()?;
        let mut out = std::io::stdout();
        if let Err(e) = execute!(out, EnterAlternateScreen, EnableMouseCapture) {
            restore_terminal();
            return Err(e.into());
        }
        let terminal = Terminal::new(CrosstermBackend::new(out))?;
        Ok(Self { terminal })
    }
    fn suspend(&mut self) -> anyhow::Result<()> {
        restore_terminal();
        Ok(())
    }
    fn resume(&mut self) -> anyhow::Result<()> {
        enable_raw_mode()?;
        execute!(std::io::stdout(), EnterAlternateScreen, EnableMouseCapture)?;
        Ok(())
    }
}

impl Drop for TermGuard {
    fn drop(&mut self) {
        restore_terminal();
    }
}
