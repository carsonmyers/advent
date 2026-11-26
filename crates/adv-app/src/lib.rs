//! # adv-app
//!
//! Shared engine behind the interactive front ends (TUI in `adv-tui`, GUI in `adv-gui`).
//! Owns a tokio runtime on a background thread and wires together discovery ([`adv_core::Registry`]),
//! the watcher, the runner, the provider and persistent state. Front ends send [`Command`]s and,
//! each tick/frame, call [`AppCore::drain_events`] and read the [`TreeModel`] / sessions.
//!
//! Behavior rules:
//! * Opening a puzzle fetches its description (if unlocked and authenticated) and runs the
//!   **samples** of the highest available part eagerly.
//! * When the watcher reports a change to a solution, every open session using it re-runs its
//!   samples (cancelling in-flight runs of that session). Real input is **never** run implicitly.
//! * `Submit` is only sent by front ends after explicit user confirmation.
//!
//! **Contract (wave 0); implementation WP 2b.**

use adv_core::provider::{PuzzleDescription, SubmitOutcome};
use adv_core::run::{RunEvent, RunOutcome};
use adv_core::samples::{Sample, SampleSet};
use adv_core::scaffold::ScaffoldRequest;
use adv_core::shape::InputShape;
use adv_core::verdict::Verdict;
use adv_core::{PartRef, Project, PuzzleId, SolutionId};
use adv_protocol::InputKind;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub enum Command {
    /// Re-run discovery and refresh progress.
    Refresh,
    Open(PuzzleId),
    Close(PuzzleId),
    /// Run samples for a part (all samples if `sample` is `None`). `solution = None` → the
    /// session's selected solution for that part.
    RunSample { part: PartRef, solution: Option<SolutionId>, sample: Option<usize> },
    /// Run the real input (fetching it if needed).
    RunReal { part: PartRef, solution: Option<SolutionId> },
    Cancel { part: PartRef },
    /// Explicitly confirmed by the user.
    Submit { part: PartRef, answer: String },
    /// Force re-fetch of description (if allowed) and input.
    Fetch(PuzzleId),
    PickSolution { part: PartRef, solution: SolutionId },
    /// Replace/add (`index = None`) a user sample for a part; persisted to the overrides file.
    SetSample { part: PartRef, index: Option<usize>, sample: Sample },
    RemoveSample { part: PartRef, index: usize },
    Scaffold(ScaffoldRequest),
    /// Validate + save a session token typed into the UI.
    Login { token: String },
}

#[derive(Debug, Clone)]
pub enum Event {
    TreeChanged,
    SessionChanged(PuzzleId),
    /// Fine-grained run progress (for live redraws); state is already applied to the session.
    Run { part: PartRef, key: RunKey, event: RunEvent },
    Submitted { part: PartRef, answer: String, outcome: SubmitOutcome },
    Scaffolded { dir: PathBuf },
    AuthRequired,
    LoggedIn { user: Option<String> },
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
}

#[derive(Debug, Clone)]
pub struct TreePuzzle {
    pub id: PuzzleId,
    pub title: Option<String>,
    pub locked: bool,
    pub stars: u8,
    pub parts: Vec<TreePart>,
}

#[derive(Debug, Clone)]
pub struct TreePart {
    pub part: PartRef,
    pub solved: bool,
    pub solutions: Vec<TreeSolution>,
}

#[derive(Debug, Clone)]
pub struct TreeSolution {
    pub id: SolutionId,
    pub name: String,
    pub language: Option<String>,
    /// Verdict of the latest sample run, if any.
    pub sample_verdict: Option<Verdict>,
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

pub struct AppCore {
    _private: (),
}

impl AppCore {
    /// Start the engine for a project. **WP 2b.**
    pub fn start(project: Project, options: AppOptions) -> anyhow::Result<Self> {
        let _ = (project, options);
        todo!("WP 2b: AppCore::start")
    }
    /// Non-blocking. **WP 2b.**
    pub fn send(&self, cmd: Command) {
        let _ = cmd;
        todo!("WP 2b: AppCore::send")
    }
    /// All events since the last call. **WP 2b.**
    pub fn drain_events(&self) -> Vec<Event> {
        todo!("WP 2b: AppCore::drain_events")
    }
    /// Current tree (cheap clone). **WP 2b.**
    pub fn tree(&self) -> TreeModel {
        todo!("WP 2b: AppCore::tree")
    }
    /// Open sessions, in tab order. **WP 2b.**
    pub fn open_sessions(&self) -> Vec<PuzzleId> {
        todo!("WP 2b: AppCore::open_sessions")
    }
    /// Read a session under its lock. **WP 2b.**
    pub fn with_session<R>(&self, id: &PuzzleId, f: impl FnOnce(&PuzzleSession) -> R) -> Option<R> {
        let _ = (id, f);
        todo!("WP 2b: AppCore::with_session")
    }
    pub fn project(&self) -> &Project {
        todo!("WP 2b: AppCore::project")
    }
    /// View-kind registry used for timelines (builtin + custom kinds). **WP 2b.**
    pub fn kinds(&self) -> &adv_viz::KindRegistry {
        todo!("WP 2b: AppCore::kinds")
    }
}
