//! Runner integration tests: spawn the real `fake_solution` helper binary
//! (`tests/bin/fake_solution.rs`) as a child process.

use adv_core::manifest::{Manifest, path_to_slash};
use adv_core::run::{RunEvent, RunInput, RunLimits, RunOutcome, RunRequest, RunStatus, Runner};
use adv_core::{PuzzleId, SolutionId, SolutionRef};
use adv_protocol::{InputKind, Line, Message};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

const FAKE: &str = env!("CARGO_BIN_EXE_fake_solution");

/// TOML literal-string array of the fake binary plus `args`.
fn cmd(args: &[&str]) -> String {
    let mut parts = vec![format!("'{FAKE}'")];
    parts.extend(args.iter().map(|a| format!("'{a}'")));
    format!("[{}]", parts.join(", "))
}

struct Fixture {
    _tmp: tempfile::TempDir,
    root: PathBuf,
    dir: PathBuf,
}

fn fixture() -> Fixture {
    let tmp = tempfile::tempdir().unwrap();
    let root = std::path::absolute(tmp.path()).unwrap();
    let dir = root.join("solutions").join("fake");
    std::fs::create_dir_all(&dir).unwrap();
    Fixture { _tmp: tmp, root, dir }
}

fn solution(fx: &Fixture, run_args: &[&str]) -> SolutionRef {
    let text = format!(
        "name = \"fake\"\n[run]\ncommand = {}\nenv = {{ FAKE_VAR = \"${{ADV_ROOT}}/x\" }}\n[[solves]]\nyear = 2025\nday = 3\n",
        cmd(run_args)
    );
    let manifest = Manifest::parse(&text, "fake/adv.toml").unwrap();
    SolutionRef { id: SolutionId("solutions/fake".into()), dir: fx.dir.clone(), manifest: Arc::new(manifest) }
}

fn request(sol: SolutionRef, input: &str) -> RunRequest {
    RunRequest {
        solution: sol,
        part: PuzzleId::aoc(2025, 3).part(2),
        input: RunInput { kind: InputKind::Sample, sample_index: Some(0), text: input.into() },
        verbosity: 2,
        skip_build: false,
        timeout: Some(Duration::from_secs(60)),
    }
}

fn texts(events: &[RunEvent]) -> Vec<String> {
    events
        .iter()
        .filter_map(|e| match e {
            RunEvent::Line(Line::Text(t)) => Some(t.clone()),
            _ => None,
        })
        .collect()
}

fn assert_finished_last(events: &[RunEvent], outcome: &RunOutcome) {
    assert_eq!(events.last(), Some(&RunEvent::Finished(outcome.clone())));
    assert_eq!(events.iter().filter(|e| matches!(e, RunEvent::Finished(_))).count(), 1);
    assert_eq!(events.first(), Some(&RunEvent::Started));
}

#[tokio::test]
async fn answer_message_resolves() {
    let fx = fixture();
    let runner = Runner::new(fx.root.clone());
    let (events, outcome) = runner.run_to_end(request(solution(&fx, &["answer", "42"]), "in")).await;
    assert_finished_last(&events, &outcome);
    assert_eq!(outcome.status, RunStatus::Exited { code: Some(0) });
    assert!(outcome.status.success());
    // The explicit answer message wins over the trailing plain line.
    assert_eq!(outcome.answer.as_deref(), Some("42"));
    assert_eq!(events[1], RunEvent::Spawned);
    assert!(events.iter().any(|e| matches!(e, RunEvent::Line(Line::Message(Message::Hello { .. })))));
    assert!(
        events.iter().any(|e| matches!(e, RunEvent::Line(Line::Message(Message::Log { msg, .. })) if msg == "working"))
    );
    assert_eq!(texts(&events), vec!["trailing text"]);
    assert!(!events.iter().any(|e| matches!(e, RunEvent::BuildFinished { .. })));
}

#[tokio::test]
async fn stdin_is_delivered_and_plain_answer_used() {
    let fx = fixture();
    let runner = Runner::new(fx.root.clone());
    let input = "1\n2\r\n3\n".repeat(20_000); // larger than a pipe buffer
    let (events, outcome) = runner.run_to_end(request(solution(&fx, &["sum"]), &input)).await;
    assert_finished_last(&events, &outcome);
    assert_eq!(outcome.answer.as_deref(), Some("120000"));
    assert!(events.contains(&RunEvent::Stderr("summing".into())));
    assert_eq!(texts(&events), vec!["debug", "120000"]);
}

#[tokio::test]
async fn args_env_and_cwd_are_delivered() {
    let fx = fixture();
    let runner = Runner::new(fx.root.clone());
    let (events, outcome) = runner.run_to_end(request(solution(&fx, &["args", "${ADV_SOLUTION_DIR}"]), "")).await;
    assert_eq!(outcome.status, RunStatus::Exited { code: Some(0) });
    let lines = texts(&events);
    let args: Vec<&str> = lines.iter().filter_map(|l| l.strip_prefix("arg:")).collect();
    let sol_dir = path_to_slash(&fx.dir);
    assert_eq!(
        args,
        vec![
            sol_dir.as_str(),
            "--event",
            "aoc",
            "--year",
            "2025",
            "--day",
            "3",
            "--part",
            "2",
            "--verbosity",
            "2",
            "--format",
            "ndjson",
            "--input",
            "sample"
        ]
    );
    let env: Vec<&str> = lines.iter().filter_map(|l| l.strip_prefix("env:")).collect();
    let root = path_to_slash(&fx.root);
    for want in [
        "ADV_EVENT=aoc".to_string(),
        "ADV_YEAR=2025".into(),
        "ADV_DAY=3".into(),
        "ADV_PART=2".into(),
        "ADV_VERBOSITY=2".into(),
        "ADV_FORMAT=ndjson".into(),
        "ADV_INPUT=sample".into(),
        format!("ADV_ROOT={root}"),
        format!("ADV_SOLUTION_DIR={sol_dir}"),
        format!("FAKE_VAR={root}/x"),
    ] {
        assert!(env.contains(&want.as_str()), "missing {want} in {env:?}");
    }
    let cwd = lines.iter().find_map(|l| l.strip_prefix("cwd:")).unwrap();
    assert!(same_dir(Path::new(cwd), &fx.dir), "{cwd} vs {}", fx.dir.display());
    assert!(events.contains(&RunEvent::Stderr("to stderr".into())));
}

fn same_dir(a: &Path, b: &Path) -> bool {
    std::fs::canonicalize(a).unwrap() == std::fs::canonicalize(b).unwrap()
}

#[tokio::test]
async fn build_output_streams_then_runs() {
    let fx = fixture();
    let runner = Runner::new(fx.root.clone());
    let build = format!("[build]\ncommand = {}\n", cmd(&["build-ok"]));
    let sol = solution_with_build(&fx, &build, &["answer", "7"]);
    let (events, outcome) = runner.run_to_end(request(sol, "")).await;
    assert_finished_last(&events, &outcome);
    assert_eq!(outcome.answer.as_deref(), Some("7"));
    let pos = |pred: &dyn Fn(&RunEvent) -> bool| events.iter().position(pred).unwrap();
    let compiled = pos(&|e| *e == RunEvent::BuildOutput("compiling".into()));
    let warned = pos(&|e| *e == RunEvent::BuildOutput("warning: fake".into()));
    let finished = pos(&|e| matches!(e, RunEvent::BuildFinished { ok: true, .. }));
    let spawned = pos(&|e| *e == RunEvent::Spawned);
    assert!(compiled < finished && warned < finished && finished < spawned);
}

#[tokio::test]
async fn build_failure_stops_the_run() {
    let fx = fixture();
    let runner = Runner::new(fx.root.clone());
    let build = format!("[build]\ncommand = {}\n", cmd(&["exit", "3"]));
    let sol = solution_with_build(&fx, &build, &["answer", "7"]);
    let (events, outcome) = runner.run_to_end(request(sol.clone(), "")).await;
    assert_finished_last(&events, &outcome);
    assert_eq!(outcome.status, RunStatus::BuildFailed);
    assert_eq!(outcome.answer, None);
    assert!(events.contains(&RunEvent::BuildOutput("partial".into())));
    assert!(events.iter().any(|e| matches!(e, RunEvent::BuildFinished { ok: false, .. })));
    assert!(!events.contains(&RunEvent::Spawned));

    // skip_build bypasses the broken build.
    let mut req = request(sol, "");
    req.skip_build = true;
    let (events, outcome) = runner.run_to_end(req).await;
    assert_eq!(outcome.answer.as_deref(), Some("7"));
    assert!(!events.iter().any(|e| matches!(e, RunEvent::BuildFinished { .. })));

    // A build command that cannot be started is a build failure too.
    let sol = solution_with_build(&fx, "[build]\ncommand = ['definitely-not-a-program-xyz']\n", &["answer", "7"]);
    let (_, outcome) = runner.run_to_end(request(sol, "")).await;
    assert_eq!(outcome.status, RunStatus::BuildFailed);
}

#[tokio::test]
async fn build_lock_waits_for_the_holder() {
    let fx = fixture();
    let runner = Runner::new(fx.root.clone());
    let build = format!("[build]\ncommand = {}\nlock = \"shared\"\n", cmd(&["build-ok"]));
    let sol = solution_with_build(&fx, &build, &["answer", "7"]);
    // Another process (here: this test) holds the lock.
    let lock_dir = fx.root.join(".adv").join("locks");
    std::fs::create_dir_all(&lock_dir).unwrap();
    let held = std::fs::File::create(lock_dir.join("shared.lock")).unwrap();
    held.lock().unwrap();

    let mut handle = runner.start(request(sol.clone(), ""));
    let waiting = RunEvent::BuildOutput("waiting for the `shared` lock (another build is running)".into());
    loop {
        let ev = tokio::time::timeout(Duration::from_secs(30), handle.events.recv()).await.unwrap().unwrap();
        assert!(!matches!(ev, RunEvent::BuildFinished { .. } | RunEvent::Finished(_)), "ran past the lock: {ev:?}");
        if ev == waiting {
            break;
        }
    }
    // Still blocked a moment later; then released.
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(handle.events.try_recv().is_err());
    held.unlock().unwrap();
    let mut events = vec![];
    while let Some(ev) = handle.events.recv().await {
        events.push(ev);
    }
    assert!(events.iter().any(|e| matches!(e, RunEvent::BuildFinished { ok: true, .. })));
    assert!(matches!(events.last(), Some(RunEvent::Finished(o)) if o.answer.as_deref() == Some("7")));

    // Cancelling while waiting ends the run.
    held.lock().unwrap();
    let mut handle = runner.start(request(sol, ""));
    while let Some(ev) = handle.events.recv().await {
        if ev == waiting {
            break;
        }
    }
    handle.cancel();
    let mut last = None;
    while let Some(ev) = handle.events.recv().await {
        last = Some(ev);
    }
    assert!(matches!(last, Some(RunEvent::Finished(o)) if o.status == RunStatus::Cancelled));
}

fn solution_with_build(fx: &Fixture, build: &str, run_args: &[&str]) -> SolutionRef {
    let text =
        format!("name = \"fake\"\n[run]\ncommand = {}\n[[solves]]\nyear = 2025\nday = 3\n{build}", cmd(run_args));
    let manifest = Manifest::parse(&text, "fake/adv.toml").unwrap();
    SolutionRef { id: SolutionId("solutions/fake".into()), dir: fx.dir.clone(), manifest: Arc::new(manifest) }
}

#[tokio::test]
async fn nonzero_exit_and_spawn_failure() {
    let fx = fixture();
    let runner = Runner::new(fx.root.clone());
    let (events, outcome) = runner.run_to_end(request(solution(&fx, &["exit", "7"]), "")).await;
    assert_finished_last(&events, &outcome);
    assert_eq!(outcome.status, RunStatus::Exited { code: Some(7) });
    assert!(!outcome.status.success());
    assert_eq!(outcome.answer.as_deref(), Some("partial"));

    let text = "name = \"x\"\n[run]\ncommand = [\"definitely-not-a-program-xyz\"]\n[[solves]]\nyear = 2025\nday = 3\n";
    let sol = SolutionRef {
        id: SolutionId("x".into()),
        dir: fx.dir.clone(),
        manifest: Arc::new(Manifest::parse(text, "x").unwrap()),
    };
    let (events, outcome) = runner.run_to_end(request(sol, "")).await;
    assert_finished_last(&events, &outcome);
    assert!(matches!(outcome.status, RunStatus::SpawnFailed(ref m) if m.contains("definitely-not-a-program-xyz")));
    assert!(!events.contains(&RunEvent::Spawned));
}

#[tokio::test]
async fn timeout_kills() {
    let fx = fixture();
    let runner = Runner::new(fx.root.clone());
    let mut req = request(solution(&fx, &["sleep"]), "");
    req.timeout = Some(Duration::from_millis(300));
    let t = std::time::Instant::now();
    let (events, outcome) = runner.run_to_end(req).await;
    assert_finished_last(&events, &outcome);
    assert_eq!(outcome.status, RunStatus::TimedOut);
    assert!(t.elapsed() < Duration::from_secs(10), "{:?}", t.elapsed());
    assert!(outcome.duration >= Duration::from_millis(250));

    // The manifest's run timeout applies when the request has none.
    let text = format!(
        "name = \"fake\"\n[run]\ncommand = {}\ntimeout_secs = 1\n[[solves]]\nyear = 2025\nday = 3\n",
        cmd(&["sleep"])
    );
    let sol = SolutionRef {
        id: SolutionId("solutions/fake".into()),
        dir: fx.dir.clone(),
        manifest: Arc::new(Manifest::parse(&text, "x").unwrap()),
    };
    let mut req = request(sol, "");
    req.timeout = None;
    let (_, outcome) = runner.run_to_end(req).await;
    assert_eq!(outcome.status, RunStatus::TimedOut);
}

/// Read the heartbeat counter, waiting for the file to appear.
async fn heartbeat(path: &Path) -> Option<u64> {
    std::fs::read_to_string(path).ok().and_then(|s| s.trim().parse().ok())
}

async fn wait_for_heartbeat(path: &Path) {
    for _ in 0..500 {
        if heartbeat(path).await.is_some() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("grandchild never started");
}

/// The heartbeat file stops changing once the grandchild is dead.
async fn assert_heartbeat_stopped(path: &Path) {
    // Allow a moment for the kill to land, then require stability.
    let mut last = heartbeat(path).await;
    for _ in 0..50 {
        tokio::time::sleep(Duration::from_millis(200)).await;
        let now = heartbeat(path).await;
        if now == last {
            tokio::time::sleep(Duration::from_millis(300)).await;
            assert_eq!(heartbeat(path).await, now, "grandchild still running");
            return;
        }
        last = now;
    }
    panic!("grandchild still running");
}

#[tokio::test(flavor = "multi_thread")]
async fn cancel_kills_the_process_tree() {
    let fx = fixture();
    let beat = fx.root.join("beat.txt");
    let runner = Runner::new(fx.root.clone());
    let mut handle = runner.start(request(solution(&fx, &["tree", &path_to_slash(&beat)]), ""));
    // Wait until the child reports its grandchild.
    loop {
        match tokio::time::timeout(Duration::from_secs(30), handle.events.recv()).await.unwrap() {
            Some(RunEvent::Line(Line::Text(t))) if t.starts_with("spawned") => break,
            Some(RunEvent::Finished(o)) => panic!("finished early: {o:?}"),
            Some(_) => {}
            None => panic!("channel closed"),
        }
    }
    wait_for_heartbeat(&beat).await;
    handle.cancel();
    handle.cancel(); // idempotent
    let outcome = loop {
        match tokio::time::timeout(Duration::from_secs(30), handle.events.recv()).await.unwrap() {
            Some(RunEvent::Finished(o)) => break o,
            Some(_) => {}
            None => panic!("no Finished event"),
        }
    };
    assert_eq!(outcome.status, RunStatus::Cancelled);
    assert!(handle.events.recv().await.is_none(), "Finished must be the last event");
    assert_heartbeat_stopped(&beat).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn dropping_the_handle_kills_the_process_tree() {
    let fx = fixture();
    let beat = fx.root.join("beat.txt");
    let runner = Runner::new(fx.root.clone());
    let handle = runner.start(request(solution(&fx, &["tree", &path_to_slash(&beat)]), ""));
    wait_for_heartbeat(&beat).await;
    drop(handle);
    assert_heartbeat_stopped(&beat).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn leftover_descendants_are_killed_when_the_main_process_exits() {
    let fx = fixture();
    let beat = fx.root.join("beat.txt");
    let runner = Runner::new(fx.root.clone());
    let t = std::time::Instant::now();
    let (events, outcome) = runner.run_to_end(request(solution(&fx, &["orphan", &path_to_slash(&beat)]), "")).await;
    assert_finished_last(&events, &outcome);
    assert_eq!(outcome.status, RunStatus::Exited { code: Some(0) });
    assert!(outcome.answer.as_deref().is_some_and(|a| a.starts_with("spawned")));
    assert!(t.elapsed() < Duration::from_secs(20), "{:?}", t.elapsed());
    assert_heartbeat_stopped(&beat).await;
}

#[tokio::test]
async fn output_limits_truncate_once() {
    let fx = fixture();
    let mut runner = Runner::new(fx.root.clone());
    runner.limits = RunLimits { max_lines: 10, max_line_bytes: 1000 };
    let (events, outcome) = runner.run_to_end(request(solution(&fx, &["flood", "100"]), "")).await;
    assert_finished_last(&events, &outcome);
    assert_eq!(events.iter().filter(|e| matches!(e, RunEvent::Truncated { .. })).count(), 1);
    assert_eq!(events.iter().filter(|e| matches!(e, RunEvent::Line(_))).count(), 10);
    // The answer still resolves from output past the cap.
    assert_eq!(outcome.answer.as_deref(), Some("done"));

    let (events, outcome) = runner.run_to_end(request(solution(&fx, &["longline", "5000"]), "")).await;
    assert_finished_last(&events, &outcome);
    let reasons: Vec<&str> = events
        .iter()
        .filter_map(|e| match e {
            RunEvent::Truncated { reason } => Some(reason.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(reasons.len(), 1);
    assert!(reasons[0].contains("1000 bytes"), "{reasons:?}");
    assert_eq!(outcome.answer.as_deref(), Some("after"));
    assert!(texts(&events).is_empty());
}

#[tokio::test]
async fn resolves_shims_through_manifest_path() {
    let fx = fixture();
    let shims = fx.root.join("shims");
    std::fs::create_dir_all(&shims).unwrap();
    #[cfg(windows)]
    {
        std::fs::write(shims.join("fakeshim.cmd"), format!("@echo off\r\n\"{FAKE}\" %*\r\n")).unwrap();
        // An extensionless sibling, as npm installs next to its .cmd shims.
        std::fs::write(shims.join("fakeshim"), "#!/bin/sh\nexit 1\n").unwrap();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let p = shims.join("fakeshim");
        std::fs::write(&p, format!("#!/bin/sh\nexec '{FAKE}' \"$@\"\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let sep = if cfg!(windows) { ";" } else { ":" };
    let text = format!(
        "name = \"shim\"\n[run]\ncommand = [\"fakeshim\", \"answer\", \"99\"]\nenv = {{ PATH = '{}{sep}${{ENV:PATH}}' }}\n[[solves]]\nyear = 2025\nday = 3\n",
        shims.display()
    );
    let sol = SolutionRef {
        id: SolutionId("shim".into()),
        dir: fx.dir.clone(),
        manifest: Arc::new(Manifest::parse(&text, "shim").unwrap()),
    };
    let runner = Runner::new(fx.root.clone());
    let (events, outcome) = runner.run_to_end(request(sol, "")).await;
    assert_eq!(outcome.status, RunStatus::Exited { code: Some(0) }, "{events:?}");
    assert_eq!(outcome.answer.as_deref(), Some("99"));
}
