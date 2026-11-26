//! Running solutions. **Types contract; `Runner` implementation WP 1a.**
//!
//! Lifecycle of one run: `Started` → (optional) `BuildOutput`* → `BuildFinished` → `Spawned` →
//! (`Line` | `Stderr`)* → `Finished`. A failed build ends with `Finished { status: BuildFailed }`.
//! Cancelling (or dropping the [`RunHandle`]) kills the whole process tree and ends with
//! `Finished { status: Cancelled }`.

use crate::ids::PartRef;
use crate::registry::SolutionRef;
use adv_protocol::{InputKind, Line};
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct RunRequest {
    pub solution: SolutionRef,
    pub part: PartRef,
    pub input: RunInput,
    pub verbosity: u8,
    /// Skip the build step (e.g. a re-run without source changes).
    pub skip_build: bool,
    /// Overrides the manifest's run timeout.
    pub timeout: Option<Duration>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunInput {
    pub kind: InputKind,
    /// Index of the sample when `kind == Sample` (for display/verdicts).
    pub sample_index: Option<usize>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum RunEvent {
    Started,
    BuildOutput(String),
    BuildFinished { ok: bool, duration: Duration },
    Spawned,
    /// A parsed stdout line (message, plain text, or invalid).
    Line(Line),
    Stderr(String),
    /// Output limits were hit; further lines are dropped (process keeps running until exit/kill).
    Truncated { reason: String },
    Finished(RunOutcome),
}

#[derive(Debug, Clone, PartialEq)]
pub struct RunOutcome {
    pub status: RunStatus,
    /// Resolved per `adv_protocol::OutputCollector` rules.
    pub answer: Option<String>,
    /// Wall time of the solution process (excludes build).
    pub duration: Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunStatus {
    Exited { code: Option<i32> },
    BuildFailed,
    TimedOut,
    Cancelled,
    SpawnFailed(String),
}

impl RunStatus {
    pub fn success(&self) -> bool {
        matches!(self, RunStatus::Exited { code: Some(0) })
    }
}

/// Limits protecting the companion from runaway output.
#[derive(Debug, Clone)]
pub struct RunLimits {
    /// Max stdout lines kept per run. Default 2_000_000.
    pub max_lines: usize,
    /// Max bytes of a single line. Default 8 MiB.
    pub max_line_bytes: usize,
}

impl Default for RunLimits {
    fn default() -> Self {
        Self { max_lines: 2_000_000, max_line_bytes: 8 * 1024 * 1024 }
    }
}

/// Spawns solutions. Cheap to clone.
#[derive(Debug, Clone)]
pub struct Runner {
    pub project_root: PathBuf,
    pub limits: RunLimits,
}

/// Handle to an in-flight run.
pub struct RunHandle {
    pub events: tokio::sync::mpsc::UnboundedReceiver<RunEvent>,
    pub(crate) cancel: Option<tokio::sync::oneshot::Sender<()>>,
}

impl RunHandle {
    /// Request cancellation (kills the process tree). Idempotent.
    pub fn cancel(&mut self) {
        if let Some(tx) = self.cancel.take() {
            let _ = tx.send(());
        }
    }
}

impl Runner {
    pub fn new(project_root: PathBuf) -> Self {
        Self { project_root, limits: RunLimits::default() }
    }

    /// Start a run on the current tokio runtime. Build step (if any and not skipped) runs first
    /// with the manifest's build env; then the run command is spawned with
    /// `Invocation::to_args()` appended, `Invocation::to_env()` + manifest env set, cwd = solution
    /// dir, input written to stdin then closed, format = ndjson. Uses a process group / job object
    /// so cancellation kills children too. **WP 1a.**
    pub fn start(&self, req: RunRequest) -> RunHandle {
        let _ = req;
        todo!("WP 1a: Runner::start")
    }

    /// Convenience: run to completion, collecting all events. **WP 1a.**
    pub async fn run_to_end(&self, req: RunRequest) -> (Vec<RunEvent>, RunOutcome) {
        let _ = req;
        todo!("WP 1a: Runner::run_to_end")
    }
}
