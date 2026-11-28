//! Integration tests against the real filesystem. Timeouts are generous (Windows).

use adv_core::manifest::{Command, Manifest, WatchSpec};
use adv_core::{Registry, SolutionId, SolutionRef};
use adv_watch::{WatchConfig, WatchEvent, Watcher};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};

const WAIT: Duration = Duration::from_secs(5);
const SETTLE: Duration = Duration::from_millis(400);

fn manifest(exclude: &[&str]) -> Manifest {
    Manifest {
        name: "x".into(),
        language: None,
        description: None,
        build: None,
        run: Command { command: vec!["true".into()], env: BTreeMap::new(), timeout_secs: None, lock: None },
        watch: WatchSpec { include: vec![], exclude: exclude.iter().map(|s| s.to_string()).collect() },
        solves: vec![],
    }
}

/// `<tmp>/solutions/<name>/{adv.toml,main.py}` for each name; returns (tmp, root, registry).
fn fixture(names: &[&str]) -> (tempfile::TempDir, PathBuf, Registry) {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("solutions");
    let mut reg = Registry::default();
    for name in names {
        let dir = root.join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("adv.toml"), "name = \"x\"\n").unwrap();
        fs::write(dir.join("main.py"), "print(1)\n").unwrap();
        let id = SolutionId(format!("solutions/{name}"));
        reg.solutions.insert(id.clone(), SolutionRef { id, dir, manifest: Arc::new(manifest(&["*.out"])) });
    }
    (tmp, root, reg)
}

fn start(roots: Vec<PathBuf>, reg: Registry) -> (Watcher, UnboundedReceiver<WatchEvent>) {
    let (tx, rx) = unbounded_channel();
    let w = Watcher::start(WatchConfig { roots, debounce: Duration::from_millis(100) }, reg, tx).unwrap();
    (w, rx)
}

fn id(s: &str) -> SolutionId {
    SolutionId(format!("solutions/{s}"))
}

/// Receive until `pred` matches or `WAIT` elapses. Returns everything received.
async fn wait_for(
    rx: &mut UnboundedReceiver<WatchEvent>,
    pred: impl Fn(&WatchEvent) -> bool,
) -> (bool, Vec<WatchEvent>) {
    let deadline = Instant::now() + WAIT;
    let mut seen = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match tokio::time::timeout(left, rx.recv()).await {
            Ok(Some(ev)) => {
                let hit = pred(&ev);
                seen.push(ev);
                if hit {
                    return (true, seen);
                }
            }
            _ => return (false, seen),
        }
    }
}

/// Drain whatever arrives within `d`.
async fn drain(rx: &mut UnboundedReceiver<WatchEvent>, d: Duration) -> Vec<WatchEvent> {
    let deadline = Instant::now() + d;
    let mut seen = Vec::new();
    while let Ok(Some(ev)) = tokio::time::timeout(deadline.saturating_duration_since(Instant::now()), rx.recv()).await {
        seen.push(ev);
    }
    seen
}

fn changed(ev: &WatchEvent, want: &SolutionId) -> bool {
    matches!(ev, WatchEvent::SolutionsChanged(ids) if ids.contains(want))
}

async fn expect_solution(rx: &mut UnboundedReceiver<WatchEvent>, want: &SolutionId, what: &str) {
    let (ok, seen) = wait_for(rx, |e| changed(e, want)).await;
    assert!(ok, "{what}: no SolutionsChanged({want}); saw {seen:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn source_file_lifecycle() {
    let (_tmp, root, reg) = fixture(&["a"]);
    let dir = root.join("a");
    let (_w, mut rx) = start(vec![root.clone()], reg);
    tokio::time::sleep(SETTLE).await;
    let a = id("a");

    fs::write(dir.join("main.py"), "print(2)\n").unwrap();
    expect_solution(&mut rx, &a, "modify").await;

    fs::write(dir.join("util.py"), "x = 1\n").unwrap();
    expect_solution(&mut rx, &a, "create").await;

    fs::rename(dir.join("util.py"), dir.join("helpers.py")).unwrap();
    expect_solution(&mut rx, &a, "rename").await;

    fs::remove_file(dir.join("helpers.py")).unwrap();
    expect_solution(&mut rx, &a, "delete").await;

    // Editor-style save: write a temp file, then rename it over the original.
    fs::write(dir.join("main.py.tmp"), "print(3)\n").unwrap();
    fs::rename(dir.join("main.py.tmp"), dir.join("main.py")).unwrap();
    expect_solution(&mut rx, &a, "atomic save").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn ignored_paths_produce_nothing() {
    let (_tmp, root, reg) = fixture(&["a"]);
    let dir = root.join("a");
    fs::write(dir.join(".gitignore"), "*.log\n").unwrap();
    let (_w, mut rx) = start(vec![root.clone()], reg);
    tokio::time::sleep(SETTLE).await;

    fs::create_dir_all(dir.join("target").join("debug")).unwrap();
    fs::write(dir.join("target").join("debug").join("bin"), "x").unwrap();
    fs::write(dir.join("run.log"), "x").unwrap();
    fs::write(dir.join("result.out"), "x").unwrap(); // watch.exclude
    fs::write(root.join("stray.txt"), "x").unwrap(); // not owned by any solution
    let seen = drain(&mut rx, Duration::from_millis(1500)).await;
    assert!(!seen.iter().any(|e| matches!(e, WatchEvent::SolutionsChanged(_))), "unexpected events: {seen:?}");

    // A real change still gets through.
    fs::write(dir.join("main.py"), "print(9)\n").unwrap();
    expect_solution(&mut rx, &id("a"), "after ignored").await;
}

fn no_solution_events(seen: &[WatchEvent]) -> bool {
    !seen.iter().any(|e| matches!(e, WatchEvent::SolutionsChanged(_)))
}

#[tokio::test(flavor = "multi_thread")]
async fn identical_rewrite_is_ignored() {
    let (_tmp, root, reg) = fixture(&["a"]);
    let dir = root.join("a");
    let (_w, mut rx) = start(vec![root.clone()], reg);
    tokio::time::sleep(SETTLE).await;
    let a = id("a");

    // Same bytes as the fixture wrote (an editor saving an unmodified buffer on focus loss).
    fs::write(dir.join("main.py"), "print(1)\n").unwrap();
    fs::write(dir.join("main.py"), "print(1)\n").unwrap();
    // Same bytes via temp + rename over the original (atomic save).
    fs::write(dir.join("main.py.tmp"), "print(1)\n").unwrap();
    fs::rename(dir.join("main.py.tmp"), dir.join("main.py")).unwrap();
    // An identical manifest rewrite is not a manifest change either.
    fs::write(dir.join("adv.toml"), "name = \"x\"\n").unwrap();
    let seen = drain(&mut rx, Duration::from_millis(1500)).await;
    assert!(no_solution_events(&seen), "identical rewrite produced events: {seen:?}");
    assert!(!seen.contains(&WatchEvent::ManifestsChanged), "identical adv.toml rewrite: {seen:?}");

    // A real content change still fires.
    fs::write(dir.join("main.py"), "print(2)\n").unwrap();
    expect_solution(&mut rx, &a, "content change").await;
    // ...and writing the new content again does not.
    drain(&mut rx, SETTLE).await;
    fs::write(dir.join("main.py"), "print(2)\n").unwrap();
    let seen = drain(&mut rx, Duration::from_millis(1500)).await;
    assert!(no_solution_events(&seen), "second identical rewrite produced events: {seen:?}");

    // A new file is reported even though nothing about it was cached.
    fs::write(dir.join("new.py"), "x = 1\n").unwrap();
    expect_solution(&mut rx, &a, "new file").await;
    // Deleted and recreated with the same bytes: both steps count.
    drain(&mut rx, SETTLE).await;
    fs::remove_file(dir.join("new.py")).unwrap();
    expect_solution(&mut rx, &a, "delete").await;
    drain(&mut rx, SETTLE).await;
    fs::write(dir.join("new.py"), "x = 1\n").unwrap();
    expect_solution(&mut rx, &a, "recreate").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn metadata_only_change_is_ignored() {
    let (_tmp, root, reg) = fixture(&["a"]);
    let file = root.join("a").join("main.py");
    let (_w, mut rx) = start(vec![root.clone()], reg);
    tokio::time::sleep(SETTLE).await;

    let f = fs::OpenOptions::new().write(true).open(&file).unwrap();
    f.set_modified(std::time::SystemTime::now() + Duration::from_secs(60)).unwrap();
    drop(f);
    let mut perms = fs::metadata(&file).unwrap().permissions();
    perms.set_readonly(true);
    fs::set_permissions(&file, perms.clone()).unwrap();
    #[allow(clippy::permissions_set_readonly_false)]
    perms.set_readonly(false);
    fs::set_permissions(&file, perms).unwrap();
    let seen = drain(&mut rx, Duration::from_millis(1500)).await;
    assert!(no_solution_events(&seen), "metadata change produced events: {seen:?}");

    fs::write(&file, "print(5)\n").unwrap();
    expect_solution(&mut rx, &id("a"), "after metadata").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn set_registry_seeds_cache() {
    let (_tmp, root, reg) = fixture(&["a"]);
    let (w, mut rx) = start(vec![root.clone()], Registry::default());
    tokio::time::sleep(SETTLE).await;
    w.set_registry(reg);
    fs::write(root.join("a").join("main.py"), "print(1)\n").unwrap();
    let seen = drain(&mut rx, Duration::from_millis(1500)).await;
    assert!(no_solution_events(&seen), "identical rewrite after set_registry: {seen:?}");
    fs::write(root.join("a").join("main.py"), "print(7)\n").unwrap();
    expect_solution(&mut rx, &id("a"), "real change after set_registry").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn new_manifest_in_new_dir() {
    let (_tmp, root, reg) = fixture(&["a"]);
    let (_w, mut rx) = start(vec![root.clone()], reg);
    tokio::time::sleep(SETTLE).await;

    let nd = root.join("b");
    fs::create_dir_all(&nd).unwrap();
    fs::write(nd.join("adv.toml"), "name = \"b\"\n").unwrap();
    let (ok, seen) = wait_for(&mut rx, |e| *e == WatchEvent::ManifestsChanged).await;
    assert!(ok, "no ManifestsChanged; saw {seen:?}");

    // Editing an existing manifest is a manifest change too.
    drain(&mut rx, SETTLE).await;
    fs::write(root.join("a").join("adv.toml"), "name = \"y\"\n").unwrap();
    let (ok, seen) = wait_for(&mut rx, |e| *e == WatchEvent::ManifestsChanged).await;
    assert!(ok, "no ManifestsChanged on edit; saw {seen:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn batch_is_sorted_and_unique() {
    let (_tmp, root, reg) = fixture(&["b", "a"]);
    let (tx, mut rx) = unbounded_channel();
    // Long debounce so both writes land in one window.
    let _w = Watcher::start(WatchConfig { roots: vec![root.clone()], debounce: Duration::from_millis(600) }, reg, tx)
        .unwrap();
    tokio::time::sleep(SETTLE).await;
    fs::write(root.join("b").join("main.py"), "1").unwrap();
    fs::write(root.join("a").join("main.py"), "1").unwrap();
    fs::write(root.join("a").join("other.py"), "1").unwrap();

    let mut union = BTreeSet::new();
    let deadline = Instant::now() + WAIT;
    while union.len() < 2 && Instant::now() < deadline {
        let (_, seen) = wait_for(&mut rx, |e| matches!(e, WatchEvent::SolutionsChanged(_))).await;
        for e in seen {
            if let WatchEvent::SolutionsChanged(ids) = e {
                let mut sorted = ids.clone();
                sorted.sort();
                sorted.dedup();
                assert_eq!(ids, sorted, "ids must be sorted and unique");
                union.extend(ids);
            }
        }
    }
    assert_eq!(union, BTreeSet::from([id("a"), id("b")]));
}

#[tokio::test(flavor = "multi_thread")]
async fn set_registry_takes_effect() {
    let (_tmp, root, reg) = fixture(&["a"]);
    let (w, mut rx) = start(vec![root.clone()], Registry::default());
    tokio::time::sleep(SETTLE).await;

    fs::write(root.join("a").join("main.py"), "1").unwrap();
    let seen = drain(&mut rx, Duration::from_millis(1000)).await;
    assert!(!seen.iter().any(|e| matches!(e, WatchEvent::SolutionsChanged(_))), "{seen:?}");

    w.set_registry(reg);
    fs::write(root.join("a").join("main.py"), "2").unwrap();
    expect_solution(&mut rx, &id("a"), "after set_registry").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn missing_root_is_picked_up_when_created() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("later").join("solutions");
    let (_w, mut rx) = start(vec![root.clone()], Registry::default());
    tokio::time::sleep(SETTLE).await;

    fs::create_dir_all(root.join("a")).unwrap();
    fs::write(root.join("a").join("adv.toml"), "name = \"a\"\n").unwrap();
    let (ok, seen) = wait_for(&mut rx, |e| *e == WatchEvent::ManifestsChanged).await;
    assert!(ok, "no ManifestsChanged for a root created later; saw {seen:?}");

    // Once active, the root is watched recursively.
    let dir = canonical(&root.join("a"));
    let mut reg = Registry::default();
    let sid = id("a");
    reg.solutions
        .insert(sid.clone(), SolutionRef { id: sid.clone(), dir: dir.clone(), manifest: Arc::new(manifest(&[])) });
    _w.set_registry(reg);
    drain(&mut rx, SETTLE).await;
    fs::write(dir.join("main.py"), "1").unwrap();
    expect_solution(&mut rx, &sid, "inside late root").await;
}

#[tokio::test(flavor = "multi_thread")]
async fn drop_stops_watching() {
    let (_tmp, root, reg) = fixture(&["a"]);
    let (w, mut rx) = start(vec![root.clone()], reg);
    tokio::time::sleep(SETTLE).await;
    drop(w);
    fs::write(root.join("a").join("main.py"), "1").unwrap();
    // The sender lives inside the watcher: after drop the channel closes with nothing sent.
    let r = tokio::time::timeout(WAIT, rx.recv()).await;
    assert!(matches!(r, Ok(None)), "expected closed channel, got {r:?}");
}

#[test]
fn start_with_no_runtime_and_no_roots() {
    let (tx, _rx) = unbounded_channel();
    let w = Watcher::start(WatchConfig::default(), Registry::default(), tx).unwrap();
    drop(w);
}

fn canonical(p: &Path) -> PathBuf {
    let c = fs::canonicalize(p).unwrap();
    let s = c.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if cfg!(windows) => PathBuf::from(rest),
        _ => c,
    }
}
