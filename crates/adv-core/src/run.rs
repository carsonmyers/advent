//! Running solutions. **Types contract; `Runner` implementation WP 1a.**
//!
//! Lifecycle of one run: `Started` → (optional) `BuildOutput`* → `BuildFinished` → `Spawned` →
//! (`Line` | `Stderr`)* → `Finished`. A failed build ends with `Finished { status: BuildFailed }`.
//! Cancelling (or dropping the [`RunHandle`]) kills the whole process tree and ends with
//! `Finished { status: Cancelled }`.

use crate::ids::PartRef;
use crate::manifest::{ExpandVars, expand, path_to_slash};
use crate::registry::SolutionRef;
use adv_protocol::{Format, InputKind, Invocation, Line, OutputCollector, parse_line};
use process_wrap::tokio::{ChildWrapper, CommandWrap, KillOnDrop};
use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::{ExitStatus, Stdio};
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;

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
    BuildFinished {
        ok: bool,
        duration: Duration,
    },
    Spawned,
    /// A parsed stdout line (message, plain text, or invalid).
    Line(Line),
    Stderr(String),
    /// Output limits were hit; further lines are dropped (process keeps running until exit/kill).
    Truncated {
        reason: String,
    },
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
    ///
    /// Details:
    /// - `command[0]` is resolved through `PATH` (the manifest env's `PATH` if it sets one),
    ///   honouring `PATHEXT` on Windows so `.cmd`/`.bat` shims such as `npx` work. A
    ///   `command[0]` containing a path separator is relative to the solution dir.
    /// - Command arguments and env values are `${...}`-expanded ([`crate::manifest::expand`]).
    ///   `ADV_ROOT` and `ADV_SOLUTION_DIR` are also exported to the build and run env.
    /// - The build gets stdin = null; its stdout and stderr lines become `BuildOutput`.
    /// - When the solution's main process exits, any descendants still running are killed and
    ///   remaining output is drained (bounded by a short grace period).
    /// - Once [`RunLimits`] are hit, one `Truncated` is emitted and further `Line`/`Stderr`
    ///   events are dropped, but stdout is still parsed so the answer still resolves. Lines
    ///   longer than `max_line_bytes` are never buffered in full.
    ///
    /// Must be called within a tokio runtime (it uses `tokio::spawn`).
    pub fn start(&self, req: RunRequest) -> RunHandle {
        let (tx, rx) = mpsc::unbounded_channel();
        let (cancel_tx, cancel_rx) = oneshot::channel();
        let runner = self.clone();
        tokio::spawn(async move {
            let mut cancel = Cancel { rx: Some(cancel_rx) };
            let outcome = runner.execute(&req, &tx, &mut cancel).await;
            let _ = tx.send(RunEvent::Finished(outcome));
        });
        RunHandle { events: rx, cancel: Some(cancel_tx) }
    }

    /// Convenience: run to completion, collecting all events. **WP 1a.**
    pub async fn run_to_end(&self, req: RunRequest) -> (Vec<RunEvent>, RunOutcome) {
        let mut handle = self.start(req);
        let mut events = Vec::new();
        while let Some(ev) = handle.events.recv().await {
            let done = matches!(ev, RunEvent::Finished(_));
            events.push(ev);
            if done {
                break;
            }
        }
        let outcome = match events.last() {
            Some(RunEvent::Finished(o)) => o.clone(),
            _ => RunOutcome {
                status: RunStatus::SpawnFailed("run task ended unexpectedly".into()),
                answer: None,
                duration: Duration::ZERO,
            },
        };
        (events, outcome)
    }

    async fn execute(&self, req: &RunRequest, tx: &Tx, cancel: &mut Cancel) -> RunOutcome {
        let _ = tx.send(RunEvent::Started);
        let sol = &req.solution;
        let vars = ExpandVars { root: &self.project_root, solution_dir: &sol.dir };
        let base_env = vec![
            ("ADV_ROOT".to_string(), path_to_slash(&self.project_root)),
            ("ADV_SOLUTION_DIR".to_string(), path_to_slash(&sol.dir)),
        ];
        let outcome = |status| RunOutcome { status, answer: None, duration: Duration::ZERO };

        if let Some(build) = sol.manifest.build.as_ref().filter(|_| !req.skip_build) {
            let _lock = match self.step_lock(build.lock.as_deref(), "build", tx, cancel).await {
                Ok(l) => l,
                Err(LockCancelled) => return outcome(RunStatus::Cancelled),
            };
            let started = Instant::now();
            let mut env = base_env.clone();
            env.extend(build.env.iter().map(|(k, v)| (k.clone(), expand(v, &vars))));
            let argv: Vec<String> = build.command.iter().map(|a| expand(a, &vars)).collect();
            let deadline = build.timeout_secs.map(|s| started + Duration::from_secs(s));
            let result = self.run_build(&argv, &sol.dir, &env, deadline, tx, cancel).await;
            let ok = matches!(result, Step::Done(Ok(st)) if st.success());
            match &result {
                Step::Done(Ok(st)) if !st.success() => {
                    let _ = tx.send(RunEvent::BuildOutput(format!("build failed: {st}")));
                }
                Step::Done(Err(e)) => {
                    let _ = tx.send(RunEvent::BuildOutput(format!("build failed: {e}")));
                }
                Step::TimedOut => {
                    let secs = build.timeout_secs.unwrap_or_default();
                    let _ = tx.send(RunEvent::BuildOutput(format!("build timed out after {secs}s")));
                }
                _ => {}
            }
            let _ = tx.send(RunEvent::BuildFinished { ok, duration: started.elapsed() });
            match result {
                Step::Cancelled => return outcome(RunStatus::Cancelled),
                _ if !ok => return outcome(RunStatus::BuildFailed),
                _ => {}
            }
        }

        let mut inv =
            Invocation::new(req.part.puzzle.event.as_str(), req.part.puzzle.set, req.part.puzzle.puzzle, req.part.part);
        inv.verbosity = req.verbosity;
        inv.format = Format::Ndjson;
        inv.input = req.input.kind;
        let run = &sol.manifest.run;
        let mut argv: Vec<String> = run.command.iter().map(|a| expand(a, &vars)).collect();
        argv.extend(inv.to_args());
        let mut env = inv.to_env();
        env.extend(base_env);
        env.extend(run.env.iter().map(|(k, v)| (k.clone(), expand(v, &vars))));

        let _lock = match self.step_lock(run.lock.as_deref(), "run", tx, cancel).await {
            Ok(l) => l,
            Err(LockCancelled) => return outcome(RunStatus::Cancelled),
        };
        let mut child = match spawn_tree(&argv, &sol.dir, &env, true) {
            Ok(c) => c,
            Err(e) => return outcome(RunStatus::SpawnFailed(format!("{}: {e}", argv[0]))),
        };
        let started = Instant::now();
        let _ = tx.send(RunEvent::Spawned);
        if let Some(mut stdin) = child.stdin().take() {
            let text = req.input.text.clone();
            tokio::spawn(async move {
                // A solution may exit without reading its input; broken pipes are fine.
                let _ = stdin.write_all(text.as_bytes()).await;
                let _ = stdin.shutdown().await;
            });
        }
        let mut lines = pump_output(&mut child, self.limits.max_line_bytes);
        let timeout = req.timeout.or(run.timeout_secs.map(Duration::from_secs));
        let deadline = timeout.map(|t| started + t);

        let mut collector = OutputCollector::new();
        let mut gate = Gate { kept: 0, truncated: false, limits: &self.limits };
        let (step, duration) = supervise(&mut child, &mut lines, deadline, cancel, tx, started, |chunk| match chunk {
            Chunk::Line(Stream::Out, text) => {
                let line = parse_line(&text);
                collector.observe(&line);
                if gate.admit(tx) {
                    let _ = tx.send(RunEvent::Line(line));
                }
            }
            Chunk::Line(Stream::Err, text) => {
                if gate.admit(tx) {
                    let _ = tx.send(RunEvent::Stderr(text));
                }
            }
            Chunk::Overlong(stream) => {
                let name = if stream == Stream::Out { "stdout" } else { "stderr" };
                gate.truncate(tx, format!("a line on {name} exceeded {} bytes", gate.limits.max_line_bytes));
            }
        })
        .await;
        let status = match step {
            Step::Done(Ok(st)) => RunStatus::Exited { code: st.code() },
            Step::Done(Err(e)) => RunStatus::SpawnFailed(format!("waiting for {}: {e}", argv[0])),
            Step::TimedOut => RunStatus::TimedOut,
            Step::Cancelled => RunStatus::Cancelled,
        };
        RunOutcome { status, answer: collector.answer().map(str::to_string), duration }
    }

    /// Take the step's named lock (`[build] lock` / `[run] lock`), waiting while another process
    /// or run holds it. Released when the returned file is dropped. A lock file that can't be
    /// opened (read-only checkout, ...) is reported and the step runs unlocked.
    async fn step_lock(
        &self,
        name: Option<&str>,
        step: &str,
        tx: &Tx,
        cancel: &mut Cancel,
    ) -> Result<Option<std::fs::File>, LockCancelled> {
        let Some(name) = name else { return Ok(None) };
        let path = self.project_root.join(".adv").join("locks").join(format!("{name}.lock"));
        let open = || -> std::io::Result<std::fs::File> {
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&path)
        };
        let file = match open() {
            Ok(f) => f,
            Err(e) => {
                let _ = tx.send(RunEvent::BuildOutput(format!("not locking {step} ({}: {e})", path.display())));
                return Ok(None);
            }
        };
        let mut announced = false;
        loop {
            match file.try_lock() {
                Ok(()) => return Ok(Some(file)),
                Err(std::fs::TryLockError::WouldBlock) => {
                    if !announced {
                        announced = true;
                        let _ = tx.send(RunEvent::BuildOutput(format!(
                            "waiting for the `{name}` lock (another {step} is running)"
                        )));
                    }
                }
                Err(std::fs::TryLockError::Error(e)) => {
                    let _ = tx.send(RunEvent::BuildOutput(format!("not locking {step} ({}: {e})", path.display())));
                    return Ok(None);
                }
            }
            tokio::select! {
                _ = cancel.wait(tx) => return Err(LockCancelled),
                _ = tokio::time::sleep(LOCK_POLL) => {}
            }
        }
    }

    async fn run_build(
        &self,
        argv: &[String],
        dir: &Path,
        env: &[(String, String)],
        deadline: Option<Instant>,
        tx: &Tx,
        cancel: &mut Cancel,
    ) -> Step {
        let mut child = match spawn_tree(argv, dir, env, false) {
            Ok(c) => c,
            Err(e) => {
                return Step::Done(Err(std::io::Error::new(e.kind(), format!("{}: {e}", argv[0]))));
            }
        };
        let mut lines = pump_output(&mut child, self.limits.max_line_bytes);
        let mut kept = 0usize;
        let max = self.limits.max_lines;
        let (step, _) = supervise(&mut child, &mut lines, deadline, cancel, tx, Instant::now(), |chunk| {
            if let Chunk::Line(_, text) = chunk
                && kept < max
            {
                kept += 1;
                let _ = tx.send(RunEvent::BuildOutput(text));
            }
        })
        .await;
        step
    }
}

type Tx = mpsc::UnboundedSender<RunEvent>;

/// The run was cancelled while waiting for a step lock.
struct LockCancelled;

/// How often a contended step lock is retried.
const LOCK_POLL: Duration = Duration::from_millis(100);

/// After the main process exits (or is killed), how long to keep draining output from pipes
/// that something else may still hold open.
const DRAIN_GRACE: Duration = Duration::from_secs(2);
/// How long to wait for a killed process tree to be reaped.
const KILL_WAIT: Duration = Duration::from_secs(5);

/// Cancellation: an explicit `cancel()`, a dropped [`RunHandle`] (sender dropped), or a dropped
/// event receiver.
struct Cancel {
    rx: Option<oneshot::Receiver<()>>,
}

impl Cancel {
    async fn wait(&mut self, tx: &Tx) {
        if let Some(rx) = self.rx.as_mut() {
            tokio::select! {
                _ = rx => {}
                _ = tx.closed() => {}
            }
            self.rx = None;
        }
    }
}

/// Output-limit bookkeeping for a run.
struct Gate<'a> {
    kept: usize,
    truncated: bool,
    limits: &'a RunLimits,
}

impl Gate<'_> {
    /// Count one line; false once limits were hit.
    fn admit(&mut self, tx: &Tx) -> bool {
        if self.truncated {
            return false;
        }
        if self.kept >= self.limits.max_lines {
            self.truncate(tx, format!("more than {} lines of output", self.limits.max_lines));
            return false;
        }
        self.kept += 1;
        true
    }

    fn truncate(&mut self, tx: &Tx, reason: String) {
        if !self.truncated {
            self.truncated = true;
            let _ = tx.send(RunEvent::Truncated { reason });
        }
    }
}

enum Step {
    Done(std::io::Result<ExitStatus>),
    TimedOut,
    Cancelled,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stream {
    Out,
    Err,
}

enum Chunk {
    Line(Stream, String),
    Overlong(Stream),
}

/// Owns a spawned process tree; dropping it kills the tree (job object / process group), so a
/// run task that is aborted (e.g. runtime shutdown) never leaks processes.
struct Tree(Box<dyn ChildWrapper>);

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = self.0.start_kill();
    }
}

impl std::ops::Deref for Tree {
    type Target = Box<dyn ChildWrapper>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for Tree {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

/// Spawn `argv` in its own job object (Windows) / process group (Unix).
fn spawn_tree(argv: &[String], cwd: &Path, env: &[(String, String)], stdin: bool) -> std::io::Result<Tree> {
    let lookup = |name: &str| -> Option<OsString> {
        env.iter()
            .rev()
            .find(|(k, _)| if cfg!(windows) { k.eq_ignore_ascii_case(name) } else { k == name })
            .map(|(_, v)| OsString::from(v))
            .or_else(|| std::env::var_os(name))
    };
    let program = resolve_program(&argv[0], cwd, lookup("PATH").as_deref(), lookup("PATHEXT").as_deref())
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "program not found (searched PATH)"))?;
    let mut cmd = tokio::process::Command::new(&program);
    cmd.args(&argv[1..])
        .current_dir(cwd)
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(if stdin { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut wrap = CommandWrap::from(cmd);
    #[cfg(windows)]
    {
        // CREATE_NO_WINDOW: a hidden console, so GUI front ends don't flash windows and the
        // child can't scribble on the TUI's console.
        wrap.wrap(process_wrap::tokio::CreationFlags(0x0800_0000));
        wrap.wrap(process_wrap::tokio::JobObject);
    }
    #[cfg(unix)]
    {
        wrap.wrap(process_wrap::tokio::ProcessGroup::leader());
    }
    wrap.wrap(KillOnDrop);
    wrap.spawn().map(Tree)
}

/// Resolve a program name the way a shell would.
///
/// - A name containing a path separator (or absolute) is taken relative to `cwd`.
/// - Otherwise each directory of `path` is searched.
/// - On Windows, a candidate is tried as-is only if its extension is listed in `pathext`
///   (default `.COM;.EXE;.BAT;.CMD`), then with each `pathext` extension appended — so `npx`
///   finds `npx.cmd` rather than the extensionless shell script next to it. On Unix the file
///   must be executable.
pub fn resolve_program(name: &str, cwd: &Path, path: Option<&OsStr>, pathext: Option<&OsStr>) -> Option<PathBuf> {
    let has_sep = name.contains('/') || (cfg!(windows) && name.contains('\\'));
    let exts: Vec<String> = if cfg!(windows) {
        pathext
            .map(|p| p.to_string_lossy().into_owned())
            .filter(|p| !p.trim().is_empty())
            .unwrap_or_else(|| ".COM;.EXE;.BAT;.CMD".into())
            .split(';')
            .map(|e| e.trim().to_ascii_lowercase())
            .filter(|e| e.starts_with('.'))
            .collect()
    } else {
        Vec::new()
    };
    let try_base = |base: PathBuf| -> Option<PathBuf> {
        if cfg!(windows) {
            let ext_ok = base
                .extension()
                .map(|e| format!(".{}", e.to_string_lossy().to_ascii_lowercase()))
                .is_some_and(|e| exts.contains(&e));
            if ext_ok && base.is_file() {
                return Some(base);
            }
            exts.iter().map(|e| PathBuf::from(format!("{}{e}", base.display()))).find(|c| c.is_file())
        } else {
            is_executable(&base).then_some(base)
        }
    };
    let p = Path::new(name);
    if has_sep || p.is_absolute() {
        return try_base(if p.is_absolute() { p.to_path_buf() } else { cwd.join(p) });
    }
    std::env::split_paths(path?).filter(|d| !d.as_os_str().is_empty()).find_map(|d| try_base(d.join(name)))
}

#[cfg(unix)]
fn is_executable(p: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(p).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn is_executable(p: &Path) -> bool {
    p.is_file()
}

/// Start reader tasks for stdout and stderr, merged into one bounded channel.
fn pump_output(child: &mut Tree, max_line: usize) -> mpsc::Receiver<Chunk> {
    let (tx, rx) = mpsc::channel(1024);
    if let Some(out) = child.stdout().take() {
        tokio::spawn(read_lines(out, Stream::Out, max_line, tx.clone()));
    }
    if let Some(err) = child.stderr().take() {
        tokio::spawn(read_lines(err, Stream::Err, max_line, tx));
    }
    rx
}

/// Split a stream into lines (`\n`, trailing `\r` stripped, lossy UTF-8) without ever holding
/// more than `max` bytes of one line.
async fn read_lines<R: AsyncRead + Unpin>(r: R, stream: Stream, max: usize, tx: mpsc::Sender<Chunk>) {
    let mut reader = BufReader::with_capacity(64 * 1024, r);
    let mut buf: Vec<u8> = Vec::new();
    let mut overlong = false;
    let emit = |buf: &mut Vec<u8>, overlong: bool| {
        if overlong {
            Chunk::Overlong(stream)
        } else {
            if buf.last() == Some(&b'\r') {
                buf.pop();
            }
            Chunk::Line(stream, String::from_utf8_lossy(buf).into_owned())
        }
    };
    while let Ok(available) = reader.fill_buf().await {
        if available.is_empty() {
            if !buf.is_empty() || overlong {
                let _ = tx.send(emit(&mut buf, overlong)).await;
            }
            break;
        }
        let (take, consumed, newline) = match available.iter().position(|&b| b == b'\n') {
            Some(i) => (&available[..i], i + 1, true),
            None => (available, available.len(), false),
        };
        if !overlong {
            if buf.len() + take.len() > max {
                overlong = true;
                buf = Vec::new();
            } else {
                buf.extend_from_slice(take);
            }
        }
        reader.consume(consumed);
        if newline {
            if tx.send(emit(&mut buf, overlong)).await.is_err() {
                break;
            }
            buf.clear();
            overlong = false;
        }
    }
}

/// Drive a spawned tree to completion: forward output chunks, enforce the deadline and
/// cancellation. Returns how it ended and the wall time from `started` to exit (or kill).
async fn supervise(
    child: &mut Tree,
    lines: &mut mpsc::Receiver<Chunk>,
    deadline: Option<Instant>,
    cancel: &mut Cancel,
    tx: &Tx,
    started: Instant,
    mut on_chunk: impl FnMut(Chunk),
) -> (Step, Duration) {
    let mut streams_open = true;
    let mut exit: Option<(std::io::Result<ExitStatus>, Duration)> = None;
    let mut drain_until: Option<Instant> = None;
    let ended = loop {
        if !streams_open && let Some((status, at)) = exit.take() {
            return (Step::Done(status), at);
        }
        let timeout = async {
            match deadline {
                Some(d) => tokio::time::sleep_until(d).await,
                None => std::future::pending().await,
            }
        };
        let drain = async {
            match drain_until {
                Some(d) => tokio::time::sleep_until(d).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            _ = cancel.wait(tx) => break Step::Cancelled,
            _ = timeout => break Step::TimedOut,
            chunk = lines.recv(), if streams_open => match chunk {
                Some(c) => on_chunk(c),
                None => streams_open = false,
            },
            // Wait for the main process only; its leftover descendants are killed below.
            status = child.inner_mut().wait(), if exit.is_none() => {
                exit = Some((status, started.elapsed()));
                let _ = child.start_kill();
                drain_until = Some(Instant::now() + DRAIN_GRACE);
            }
            _ = drain, if streams_open => streams_open = false,
        }
    };
    let at = exit.as_ref().map(|(_, at)| *at).unwrap_or_else(|| started.elapsed());
    let _ = child.start_kill();
    let _ = tokio::time::timeout(KILL_WAIT, child.wait()).await;
    // Forward what the tree wrote before dying (pipes close once every holder is gone).
    let until = Instant::now() + DRAIN_GRACE;
    while streams_open {
        match tokio::time::timeout_at(until, lines.recv()).await {
            Ok(Some(c)) => on_chunk(c),
            _ => streams_open = false,
        }
    }
    (ended, at)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_through_path() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        std::fs::create_dir(&bin).unwrap();
        let path = std::env::join_paths([tmp.path().join("nope"), bin.clone()]).unwrap();
        #[cfg(windows)]
        {
            // An extensionless script next to the .cmd shim (as npm installs them) is skipped.
            std::fs::write(bin.join("tool"), "#!/bin/sh").unwrap();
            std::fs::write(bin.join("tool.cmd"), "@echo off").unwrap();
            std::fs::write(bin.join("other.EXE"), "").unwrap();
            let r = resolve_program("tool", tmp.path(), Some(&path), Some(OsStr::new(".EXE;.CMD"))).unwrap();
            assert_eq!(r, bin.join("tool.cmd"));
            let r = resolve_program("other", tmp.path(), Some(&path), None).unwrap();
            assert!(r.to_string_lossy().to_lowercase().ends_with("other.exe"));
            assert_eq!(resolve_program("tool.cmd", tmp.path(), Some(&path), None).unwrap(), bin.join("tool.cmd"));
            assert_eq!(resolve_program(r"bin\tool", tmp.path(), None, None).unwrap(), tmp.path().join(r"bin\tool.cmd"));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::write(bin.join("tool"), "#!/bin/sh\n").unwrap();
            std::fs::write(bin.join("noexec"), "").unwrap();
            std::fs::set_permissions(bin.join("tool"), std::fs::Permissions::from_mode(0o755)).unwrap();
            assert_eq!(resolve_program("tool", tmp.path(), Some(&path), None).unwrap(), bin.join("tool"));
            assert_eq!(resolve_program("noexec", tmp.path(), Some(&path), None), None);
            assert_eq!(resolve_program("bin/tool", tmp.path(), None, None).unwrap(), tmp.path().join("bin/tool"));
        }
        assert_eq!(resolve_program("missing-xyz", tmp.path(), Some(&path), None), None);
        assert_eq!(resolve_program("missing-xyz", tmp.path(), None, None), None);
    }

    #[tokio::test]
    async fn splits_lines_with_limits() {
        let data: &[u8] = b"one\r\ntwo\n\nxxxxxxxxxxxxxxxxxxxx\nthree\nlast-no-newline";
        let (tx, mut rx) = mpsc::channel(16);
        read_lines(data, Stream::Out, 16, tx).await;
        let mut got = Vec::new();
        while let Some(c) = rx.recv().await {
            got.push(match c {
                Chunk::Line(_, s) => s,
                Chunk::Overlong(_) => "<overlong>".into(),
            });
        }
        assert_eq!(got, vec!["one", "two", "", "<overlong>", "three", "last-no-newline"]);
    }
}
