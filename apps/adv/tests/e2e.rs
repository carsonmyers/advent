//! End-to-end tests: run the real `adv` binary against temporary projects.
//!
//! No network: every run sets `ADV_OFFLINE=1` (the CLI never sends a token, so the provider
//! fails with `NotAuthenticated` before any request) and the project's `aoc.base_url` points at
//! a closed local port as a second safety net. Expected answers come from user sample overrides
//! in `.adv/puzzles/aoc/<y>/<dd>/samples.toml`; real inputs are pre-seeded in the cache.
//!
//! Solutions used:
//! - `adv-e2e-echo` (a `[[bin]]` of this crate, `tests/bin/echo.rs`): zero-SDK, always available.
//! - `examples/go-demo` (Go SDK): skipped when `go` is not on PATH.
//! - `examples/plain-demo` (plain Python): skipped when `python` is not on PATH.

use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

const ADV: &str = env!("CARGO_BIN_EXE_adv");
const ECHO: &str = env!("CARGO_BIN_EXE_adv-e2e-echo");

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap()
}

fn adv(dir: &Path, args: &[&str]) -> Output {
    adv_in(dir, dir, args)
}

/// Run in `dir` with the user and system levels under `home`.
fn adv_in(dir: &Path, home: &Path, args: &[&str]) -> Output {
    Command::new(ADV)
        .args(args)
        .current_dir(dir)
        .env("ADV_OFFLINE", "1")
        .env("NO_COLOR", "1")
        // Never read or write the real per-user or system configuration.
        .env("ADV_CONFIG_DIR", home.join("user-config"))
        .env("ADV_DATA_DIR", home.join("user-data"))
        .env("ADV_SYSTEM_CONFIG_DIR", home.join("system-config"))
        .env_remove("VISUAL")
        .env_remove("EDITOR")
        .env("ADV_AOC_SESSION_FILE", dir.join("no-such-token-file"))
        .env_remove("ADV_AOC_SESSION")
        .env_remove("RUST_LOG")
        .stdin(Stdio::null())
        .output()
        .expect("run adv")
}

fn text(o: &Output) -> (String, String) {
    (String::from_utf8_lossy(&o.stdout).into_owned(), String::from_utf8_lossy(&o.stderr).into_owned())
}

#[track_caller]
fn assert_code(o: &Output, code: i32) {
    let (out, err) = text(o);
    assert_eq!(o.status.code(), Some(code), "stdout:\n{out}\nstderr:\n{err}");
}

/// Forward slashes, so the path can sit in a TOML literal string on any OS.
fn slash(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

/// `adv init` in a fresh temp dir, then an offline-safe config.
fn project(solution_roots: &[String]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let o = adv(dir.path(), &["init"]);
    assert_code(&o, 0);
    let roots: Vec<String> = solution_roots.iter().map(|r| format!("'{r}'")).collect();
    std::fs::write(
        dir.path().join(".adv/config.toml"),
        format!(
            "solution_roots = [{}]\n\n[aoc]\nbase_url = \"http://127.0.0.1:9\"\nthrottle_secs = 0.0\n",
            roots.join(", ")
        ),
    )
    .unwrap();
    dir
}

fn add_echo(root: &Path, name: &str) {
    let dir = root.join("solutions").join(name);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("adv.toml"),
        format!(
            "name = \"{name}\"\nlanguage = \"rust\"\n[run]\ncommand = ['{}']\n[[solves]]\nyear = 2015\nday = 1\nparts = [1, 2]\n",
            slash(Path::new(ECHO))
        ),
    )
    .unwrap();
}

fn write_samples(root: &Path, toml: &str) {
    let dir = root.join(".adv/puzzles/aoc/2015/01");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("samples.toml"), toml).unwrap();
}

const SAMPLES: &str = r#"
[[sample]]
input = "1 2 3\n"
expected = { "1" = "6" }
source = "user"

[[sample]]
input = "10\n-4\n"
expected = { "1" = "6" }
source = "user"

[[sample]]
input = "a\nb\n\nc\n"
expected = { "2" = "3" }
source = "user"
"#;

fn has(cmd: &str) -> bool {
    Command::new(cmd).arg("--version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
        || Command::new(cmd)
            .arg("version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
}

#[test]
fn init_then_list() {
    let dir = tempfile::tempdir().unwrap();
    let o = adv(dir.path(), &["init"]);
    assert_code(&o, 0);
    assert!(dir.path().join(".adv/config.toml").is_file());
    assert!(dir.path().join(".adv/.gitignore").is_file());
    assert!(dir.path().join("solutions").is_dir());
    assert!(text(&o).0.contains("Next steps"));
    // Idempotent.
    assert_code(&adv(dir.path(), &["init"]), 0);

    let o = adv(dir.path(), &["list"]);
    assert_code(&o, 0);
    assert!(text(&o).0.contains("No solutions found."));

    add_echo(dir.path(), "echo");
    std::fs::create_dir_all(dir.path().join("solutions/broken")).unwrap();
    std::fs::write(dir.path().join("solutions/broken/adv.toml"), "not toml [").unwrap();
    let o = adv(dir.path(), &["list"]);
    assert_code(&o, 0);
    let (out, _) = text(&o);
    assert!(out.contains("2015\n  day 01\n    part 1    echo (rust)\n    part 2    echo (rust)"), "{out}");
    assert!(out.contains("1 problem(s):") && out.contains("broken"), "{out}");
}

#[test]
fn per_user_config_outside_a_project() {
    let dir = tempfile::tempdir().unwrap();
    // No `.adv/` here: the per-user configuration applies, with no solution directories yet.
    let o = adv(dir.path(), &["list"]);
    assert_code(&o, 0);
    assert!(text(&o).0.contains("adv config add-dir"), "{}", text(&o).0);

    let sols = dir.path().join("solutions");
    let o = adv(dir.path(), &["config", "add-dir", "solutions"]);
    assert_code(&o, 0);
    assert!(sols.is_dir());
    let cfg = std::fs::read_to_string(dir.path().join("user-config/config.toml")).unwrap();
    assert!(cfg.contains(&slash(&sols)), "{cfg}");
    assert!(!dir.path().join(".adv").exists(), "no local project created");
    assert_code(&adv(dir.path(), &["config", "add-dir", "solutions"]), 0);

    // Solutions are found there, and `adv config` lists the directory.
    add_echo(dir.path(), "echo");
    let o = adv(dir.path(), &["list"]);
    assert_code(&o, 0);
    assert!(text(&o).0.contains("echo"), "{}", text(&o).0);
    let o = adv(dir.path(), &["config"]);
    assert_code(&o, 0);
    assert!(text(&o).0.contains("solutions") && text(&o).0.contains("per-user"), "{}", text(&o).0);

    assert_code(&adv(dir.path(), &["config", "remove-dir", "solutions"]), 0);
    assert_code(&adv(dir.path(), &["config", "remove-dir", "solutions"]), 1);
}

#[test]
fn config_levels_merge_and_edit() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    // System, then user: the more specific level wins, per key.
    assert_code(&adv(d, &["config", "set", "aoc.throttle_secs", "5", "--system"]), 0);
    assert_code(&adv(d, &["config", "set", "templates_dir", "sys-tpl", "--system"]), 0);
    let o = adv(d, &["config", "set", "aoc.throttle_secs", "4", "--user"]);
    assert_code(&o, 0);
    assert!(text(&o).0.contains("aoc.throttle_secs = 4.0 [user]"), "{}", text(&o).0);
    let o = adv(d, &["config", "get", "aoc.throttle_secs", "--show-origin"]);
    assert_code(&o, 0);
    assert_eq!(text(&o).0.trim(), "user\t4.0");
    assert_eq!(text(&adv(d, &["config", "get", "aoc.throttle_secs", "--system"])).0.trim(), "5.0");
    assert_eq!(text(&adv(d, &["config", "get", "templates_dir", "--show-origin"])).0.trim(), "system\tsys-tpl");
    assert_code(&adv(d, &["config", "get", "aoc.base_url", "--user"]), 1);
    // Bad keys and values are refused.
    assert_code(&adv(d, &["config", "set", "nope", "1"]), 1);
    assert_code(&adv(d, &["config", "set", "sample_verbosity", "999"]), 1);
    // Puzzle flags are not config options.
    assert_code(&adv(d, &["config", "-y", "2025"]), 2);

    // Inside a local project the local level joins in; `init` only writes solution_roots, so the
    // user and system values keep applying.
    let proj = d.join("proj");
    std::fs::create_dir_all(&proj).unwrap();
    let a = |args: &[&str]| adv_in(&proj, d, args);
    assert_code(&a(&["init"]), 0);
    let o = a(&["config"]);
    assert_code(&o, 0);
    let out = text(&o).0;
    for want in ["local ", "user ", "system ", "aoc.throttle_secs  4.0  [user]", "templates_dir", "[system]"] {
        assert!(out.contains(want), "missing {want:?} in:\n{out}");
    }
    assert!(out.contains("solution_roots") && out.contains("[\"solutions\"]  [local]"), "{out}");
    assert_code(&a(&["config", "set", "aoc.throttle_secs", "1"]), 0);
    assert_eq!(text(&a(&["config", "get", "aoc.throttle_secs", "--show-origin"])).0.trim(), "local\t1.0");
    let o = a(&["config", "unset", "aoc.throttle_secs"]);
    assert_code(&o, 0);
    assert!(text(&o).0.contains("now 4.0 [user]"), "{}", text(&o).0);
    // A user-level edit made inside the project warns that the local list wins here.
    let o = a(&["config", "add-dir", "elsewhere", "--user"]);
    assert_code(&o, 0);
    assert!(text(&o).0.contains("the local level also sets solution_roots"), "{}", text(&o).0);
    assert!(text(&a(&["config"])).0.contains("overridden:"));
    // Stale keys are reported and can be removed.
    let cfg = proj.join(".adv/config.toml");
    let before = std::fs::read_to_string(&cfg).unwrap();
    std::fs::write(&cfg, format!("{before}\nscaffold_pattern = \"x\"\n")).unwrap();
    assert!(text(&a(&["config"])).0.contains("unknown key `scaffold_pattern`"));
    assert_code(&a(&["config", "unset", "scaffold_pattern", "--local"]), 0);
    assert!(!std::fs::read_to_string(&cfg).unwrap().contains("scaffold_pattern"));
    assert!(std::fs::read_to_string(&cfg).unwrap().contains("# adv configuration: local level"), "comments kept");

    // remove-dir also forgets a remembered solution (it is listed under "remembered").
    let far = d.join("far");
    std::fs::create_dir_all(&far).unwrap();
    std::fs::write(
        far.join("adv.toml"),
        format!("name = 'far'\n[run]\ncommand = ['{}']\n[[solves]]\nyear = 2015\nday = 4\n", slash(Path::new(ECHO))),
    )
    .unwrap();
    assert_code(&a(&["add", &slash(&far)]), 0);
    assert!(text(&a(&["config"])).0.contains("remembered"));
    let o = a(&["config", "remove-dir", &slash(&far)]);
    assert_code(&o, 0);
    assert!(text(&o).0.contains("forgot remembered solution"), "{}", text(&o).0);
    assert!(!text(&a(&["list"])).0.contains("far"));
    // A configured directory that no longer exists can be removed.
    assert_code(&a(&["config", "add-dir", "gone"]), 0);
    std::fs::remove_dir(proj.join("gone")).unwrap();
    assert_code(&a(&["config", "remove-dir", "gone"]), 0);
    assert_code(&a(&["config", "remove-dir", "gone"]), 1);

    // Paths and file creation.
    let o = a(&["config", "path", "--system"]);
    assert_eq!(text(&o).0.trim(), d.join("system-config").join("config.toml").display().to_string());
    assert_code(&adv(d, &["config", "path", "--local"]), 1);
}

#[test]
fn solution_show_and_edit() {
    let dir = tempfile::tempdir().unwrap();
    let d = dir.path();
    assert_code(&adv(d, &["init"]), 0);
    add_echo(d, "echo");
    let sol = d.join("solutions/echo");
    let manifest = sol.join("adv.toml");
    let before = std::fs::read_to_string(&manifest).unwrap();
    std::fs::write(&manifest, format!("# keep this comment\n{before}")).unwrap();

    let o = adv(&sol, &["solution"]);
    assert_code(&o, 0);
    let out = text(&o).0;
    assert!(out.contains("name        echo") && out.contains("aoc 2015 day 1 part 1,2"), "{out}");
    assert!(out.contains("under the solution directory"), "{out}");

    assert_code(&adv(d, &["solution", "--dir", "solutions/echo", "set", "description", "my echo"]), 0);
    assert_code(&adv(d, &["solution", "set", "run.env.X", "1", "-C", "solutions/echo"]), 0);
    assert_eq!(text(&adv(&sol, &["solution", "get", "description"])).0.trim(), "my echo");
    assert_code(&adv(&sol, &["solution", "solves", "add", "-y", "2015", "-d", "2", "-p", "1"]), 0);
    let text_now = std::fs::read_to_string(&manifest).unwrap();
    assert!(text_now.starts_with("# keep this comment\n"), "{text_now}");
    assert!(text_now.contains("X = \"1\"") && text_now.contains("day = 2"), "{text_now}");
    let o = adv(d, &["list"]);
    assert!(text(&o).0.contains("day 02"), "{}", text(&o).0);
    // Invalid edits are refused and leave the file alone.
    assert_code(&adv(&sol, &["solution", "set", "run.command", "cargo run"]), 1);
    assert_code(&adv(&sol, &["solution", "unset", "name"]), 1);
    assert_code(&adv(&sol, &["solution", "set", "nope", "x"]), 1);
    assert_eq!(std::fs::read_to_string(&manifest).unwrap(), text_now);
    assert_code(&adv(&sol, &["solution", "solves", "remove", "-y", "2015", "-d", "2"]), 0);
    // Not a solution.
    assert_code(&adv(d, &["solution", "--dir", "nowhere"]), 1);
}

#[test]
fn new_goes_to_name_in_location_and_add_remembers() {
    let dir = tempfile::tempdir().unwrap();
    assert_code(&adv(dir.path(), &["init"]), 0);
    let tpl = dir.path().join("templates/echo");
    std::fs::create_dir_all(&tpl).unwrap();
    std::fs::write(
        tpl.join("adv.toml.tmpl"),
        format!(
            "name = \"{{{{name}}}}\"\n[run]\ncommand = ['{}']\n[[solves]]\nyear = {{{{year}}}}\nday = {{{{day}}}}\nparts = {{{{parts}}}}\n",
            slash(Path::new(ECHO))
        ),
    )
    .unwrap();

    // Default location (the first solution root), default name from the puzzle.
    let o = adv(dir.path(), &["new", "echo", "-y", "2015", "-d", "1"]);
    assert_code(&o, 0);
    assert!(dir.path().join("solutions/2015-day01/adv.toml").is_file(), "{}", text(&o).0);

    // Elsewhere: remembered, so it is listed although it is outside every solution root, and the
    // next `adv new` defaults to that location (and template).
    let away = dir.path().join("away");
    let o = adv(dir.path(), &["new", "--name", "far", "--location", "away", "-y", "2015", "-d", "2"]);
    assert_code(&o, 0);
    assert!(away.join("far/adv.toml").is_file());
    let o = adv(dir.path(), &["new", "--name", "next", "-y", "2015", "-d", "3"]);
    assert_code(&o, 0);
    assert!(away.join("next/adv.toml").is_file(), "{}", text(&o).0);
    let out = text(&adv(dir.path(), &["list"])).0;
    assert!(out.contains("far") && out.contains("next") && out.contains("2015-day01"), "{out}");

    // `adv add` of a folder with one solution, and of an empty one.
    let other = dir.path().join("other/one");
    std::fs::create_dir_all(&other).unwrap();
    std::fs::write(
        other.join("adv.toml"),
        format!("name = 'one'\n[run]\ncommand = ['{}']\n[[solves]]\nyear = 2015\nday = 4\n", slash(Path::new(ECHO))),
    )
    .unwrap();
    assert_code(&adv(dir.path(), &["add", "other"]), 0);
    assert!(text(&adv(dir.path(), &["list"])).0.contains("one"));
    std::fs::create_dir_all(dir.path().join("empty")).unwrap();
    assert_code(&adv(dir.path(), &["add", "empty"]), 1);
}

#[test]
fn check_echo_pass_fail_and_state() {
    let p = project(&["solutions".into()]);
    add_echo(p.path(), "echo");
    write_samples(p.path(), SAMPLES);

    let o = adv(p.path(), &["check", "-y", "2015", "-d", "1", "-p", "1"]);
    assert_code(&o, 0);
    let (out, err) = text(&o);
    assert_eq!(out.matches("PASS  6").count(), 2, "{out}");
    assert!(out.contains("all 2 sample(s) passed"), "{out}");
    // Offline: the description can't be loaded, user samples are used, with a hint.
    assert!(err.contains("using your own samples only"), "{err}");
    // Cursor and last solution were saved.
    let state = std::fs::read_to_string(p.path().join(".adv/state.toml")).unwrap();
    assert!(state.contains("solutions/echo") && state.contains("[cursor]"), "{state}");

    // Part 2 (the cursor's day/year are reused).
    let o = adv(p.path(), &["check", "-p", "2"]);
    assert_code(&o, 0);
    assert!(text(&o).0.contains("PASS  3"));

    // A wrong expectation fails with a non-zero exit code.
    write_samples(p.path(), &SAMPLES.replacen("expected = { \"1\" = \"6\" }", "expected = { \"1\" = \"7\" }", 1));
    let o = adv(p.path(), &["check", "-y", "2015", "-d", "1", "-p", "1"]);
    assert_code(&o, 1);
    let (out, _) = text(&o);
    assert!(out.contains("FAIL  got 6, expected 7"), "{out}");
    assert!(out.contains("1 of 2 sample(s) failed"), "{out}");
}

#[test]
fn check_vv_streams_logs_and_renders_scene() {
    let p = project(&["solutions".into()]);
    add_echo(p.path(), "echo");
    write_samples(p.path(), SAMPLES);
    let o = adv(p.path(), &["check", "-y", "2015", "-d", "1", "-p", "1", "-vv"]);
    assert_code(&o, 0);
    let (out, _) = text(&o);
    assert!(out.contains("[info] echo got 1 line(s)"), "{out}");
    assert!(out.contains("│ plain text line"), "{out}");
    assert!(out.contains("┌ Echo (grid)") && out.contains("│ 1 2 3"), "{out}");
    assert!(!out.contains('\u{1b}'), "NO_COLOR output must be plain");
}

#[test]
fn check_without_samples_explains() {
    let p = project(&["solutions".into()]);
    add_echo(p.path(), "echo");
    let o = adv(p.path(), &["check", "-y", "2015", "-d", "1"]);
    assert_code(&o, 2);
    let (out, _) = text(&o);
    assert!(
        out.contains("No samples for 2015 day 1 part 1") && out.contains("samples.toml") && out.contains("[[sample]]")
    );
}

#[test]
fn several_solutions_need_a_name_without_a_terminal() {
    let p = project(&["solutions".into()]);
    add_echo(p.path(), "one");
    add_echo(p.path(), "two");
    write_samples(p.path(), SAMPLES);
    let o = adv(p.path(), &["check", "-y", "2015", "-d", "1", "-p", "1"]);
    assert_code(&o, 1);
    assert!(text(&o).1.contains("-s NAME"));
    let o = adv(p.path(), &["check", "-y", "2015", "-d", "1", "-p", "1", "-s", "two"]);
    assert_code(&o, 0);
}

#[test]
fn no_solution_suggests_new() {
    let p = project(&["solutions".into()]);
    let o = adv(p.path(), &["check", "-y", "2015", "-d", "4"]);
    assert_code(&o, 1);
    assert!(text(&o).0.contains("adv new -y 2015 -d 4"));
}

#[test]
fn solve_from_cached_input_and_submit_guards() {
    let p = project(&["solutions".into()]);
    add_echo(p.path(), "echo");
    // Offline and nothing cached: a clear error.
    let o = adv(p.path(), &["solve", "-y", "2015", "-d", "1", "-p", "1"]);
    assert_code(&o, 1);
    assert!(text(&o).1.contains("could not get the input"), "{}", text(&o).1);

    let cache = p.path().join(".adv/cache/aoc/2015/01");
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(cache.join("input.txt"), "100 200\n3\n").unwrap();
    let o = adv(p.path(), &["solve", "-y", "2015", "-d", "1", "-p", "1"]);
    assert_code(&o, 0);
    let (out, _) = text(&o);
    assert!(out.contains("answer: 303"), "{out}");
    assert!(out.contains("Not submitting"), "{out}");
    let last = std::fs::read_to_string(p.path().join(".adv/cli-last.toml")).unwrap();
    assert!(last.contains("303"));

    // `submit` without an answer uses the last one; still needs confirmation.
    let o = adv(p.path(), &["submit"]);
    assert_code(&o, 0);
    let (out, _) = text(&o);
    assert!(out.contains("Using the last real-run answer 303") && out.contains("Not submitting"), "{out}");

    // Known-wrong answers are never submitted, even with --yes / --submit.
    std::fs::write(
        p.path().join(".adv/state.toml"),
        "[[submissions.\"aoc/2015/01#1\"]]\nanswer = \"303\"\nat = \"2025-12-01T05:00:00Z\"\nresult = \"too_high\"\n",
    )
    .unwrap();
    let o = adv(p.path(), &["submit", "--yes", "-y", "2015", "-d", "1", "-p", "1"]);
    assert_code(&o, 1);
    assert!(text(&o).0.contains("not submitting 303"), "{}", text(&o).0);
    let o = adv(p.path(), &["solve", "--submit", "-y", "2015", "-d", "1", "-p", "1"]);
    assert_code(&o, 1);
    assert!(text(&o).0.contains("not submitting 303"));
    // Below the bound: still known wrong (too high means the answer is lower than 303).
    let o = adv(p.path(), &["submit", "400", "--yes", "-y", "2015", "-d", "1", "-p", "1"]);
    assert_code(&o, 1);
    assert!(text(&o).0.contains("too high"));
}

#[test]
fn provider_verbs_fall_back_offline() {
    let p = project(&["solutions".into()]);
    write_samples(p.path(), SAMPLES);
    let o = adv(p.path(), &["progress", "-y", "2015"]);
    assert_code(&o, 0);
    let (out, err) = text(&o);
    assert!(out.contains("0/50 stars") && err.contains("could not load progress"), "{out}{err}");

    let o = adv(p.path(), &["progress", "-y", "2025"]);
    assert_code(&o, 0);
    assert!(text(&o).0.contains("0/24 stars"));

    let o = adv(p.path(), &["challenge", "-y", "2015", "-d", "1"]);
    assert_code(&o, 1);
    assert!(text(&o).1.contains("could not load 2015 day 1"));

    let o = adv(p.path(), &["challenge", "--sample", "-y", "2015", "-d", "1"]);
    assert_code(&o, 0);
    let (out, _) = text(&o);
    assert!(out.contains("Part 1 · sample 1 (user)  expected: 6\n  │ 1 2 3"), "{out}");

    let o = adv(p.path(), &["fetch", "-y", "2015", "-d", "1"]);
    assert_code(&o, 1);
}

#[test]
fn new_scaffolds_from_a_template() {
    let p = project(&["solutions".into()]);
    let o = adv(p.path(), &["new", "-y", "2015", "-d", "2"]);
    assert_code(&o, 1);
    assert!(text(&o).1.contains("no templates found"));

    let t = p.path().join("templates/plain");
    std::fs::create_dir_all(&t).unwrap();
    std::fs::write(
        t.join("adv.toml.tmpl"),
        "name = \"{{name}}\"\n[run]\ncommand = [\"python\", \"main.py\"]\n[[solves]]\nyear = {{year}}\nday = {{day}}\nparts = {{parts}}\n",
    )
    .unwrap();
    std::fs::write(t.join("main.py.tmpl"), "# hint: {{parse_hint}}\n").unwrap();
    let cache = p.path().join(".adv/cache/aoc/2015/02");
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(cache.join("input.txt"), "1 2\n3 4\n").unwrap();
    let o = adv(p.path(), &["new", "plain", "--name", "first", "-y", "2015", "-d", "2"]);
    assert_code(&o, 0);
    let dir = p.path().join("solutions/first");
    assert!(dir.join("adv.toml").is_file(), "{}", text(&o).0);
    assert_eq!(std::fs::read_to_string(dir.join("main.py")).unwrap(), "# hint: int_rows\n");
    let o = adv(p.path(), &["list"]);
    assert!(text(&o).0.contains("first"));
}

#[test]
fn auth_status_without_token() {
    let dir = tempfile::tempdir().unwrap();
    let o = Command::new(ADV)
        .args(["auth", "status"])
        .current_dir(dir.path())
        .env("NO_COLOR", "1")
        .env_remove("ADV_AOC_SESSION")
        .env("ADV_AOC_SESSION_FILE", dir.path().join("none"))
        .stdin(Stdio::null())
        .output()
        .unwrap();
    // Either "Not logged in" or (if the developer has a keyring entry) a source line; never a crash.
    assert!(o.status.success(), "{}", text(&o).1);
}

#[test]
fn check_go_demo() {
    if !has("go") {
        eprintln!("skipping: go not on PATH");
        return;
    }
    let demo = repo_root().join("examples/go-demo");
    let p = project(&[slash(&demo)]);
    write_samples(
        p.path(),
        "[[part1]]\ninput = \"12 3\\n45 6\\n\"\nexpected = \"66\"\nsource = \"user\"\n\n[[part2]]\ninput = \"12 3\\n45 6\\n\"\nexpected = \"57\"\nsource = \"user\"\n",
    );
    let o = adv(p.path(), &["check", "-y", "2015", "-d", "1", "-p", "1", "-vv"]);
    assert_code(&o, 0);
    let (out, _) = text(&o);
    assert!(out.contains("PASS  66"), "{out}");
    assert!(out.contains("(grid)") && out.contains("values: total = 66"), "{out}");
    let o = adv(p.path(), &["check", "-p", "2"]);
    assert_code(&o, 0);
    assert!(text(&o).0.contains("PASS  57"));
}

#[test]
fn check_rust_demo() {
    if !has("cargo") {
        eprintln!("skipping: cargo not on PATH");
        return;
    }
    let demo = repo_root().join("examples/rust-demo");
    let p = project(&[slash(&demo)]);
    write_samples(
        p.path(),
        "[[part1]]\ninput = \"1 2 -3 4 5\\n\"\nexpected = \"9\"\nsource = \"user\"\n\n[[part2]]\ninput = \"1 2 -3 4 5\\n\"\nexpected = \"2\"\nsource = \"user\"\n",
    );
    let o = adv(p.path(), &["check", "-y", "2015", "-d", "1", "-p", "1"]);
    assert_code(&o, 0);
    assert!(text(&o).0.contains("PASS  9"), "{}", text(&o).0);
    let o = adv(p.path(), &["check", "-p", "2", "-vv"]);
    assert_code(&o, 0);
    let (out, _) = text(&o);
    assert!(out.contains("PASS  2") && out.contains("(grid)"), "{out}");
}

#[test]
fn check_ts_demo() {
    if !has("node") {
        eprintln!("skipping: node not on PATH");
        return;
    }
    let demo = repo_root().join("examples/ts-demo");
    let p = project(&[slash(&demo)]);
    write_samples(
        p.path(),
        "[[part1]]\ninput = \"12 3\\n45 6\\n\"\nexpected = \"66\"\nsource = \"user\"\n\n[[part2]]\ninput = \"12 3\\n45 6\\n\"\nexpected = \"57\"\nsource = \"user\"\n",
    );
    let o = adv(p.path(), &["check", "-y", "2015", "-d", "1", "-p", "1", "-vv"]);
    assert_code(&o, 0);
    let (out, _) = text(&o);
    assert!(out.contains("PASS  66") && out.contains("(grid)"), "{out}");
    let o = adv(p.path(), &["check", "-p", "2"]);
    assert_code(&o, 0);
    assert!(text(&o).0.contains("PASS  57"));
}

#[test]
fn check_py_sdk_demo() {
    if !has("python") {
        eprintln!("skipping: python not on PATH");
        return;
    }
    let demo = repo_root().join("examples/py-demo");
    let p = project(&[slash(&demo)]);
    write_samples(
        p.path(),
        "[[part1]]\ninput = \"12 3\\n45 6\\n\"\nexpected = \"66\"\nsource = \"user\"\n\n[[part2]]\ninput = \"12 3\\n45 6\\n\"\nexpected = \"57\"\nsource = \"user\"\n",
    );
    let o = adv(p.path(), &["check", "-y", "2015", "-d", "1", "-p", "1", "-vv"]);
    assert_code(&o, 0);
    let (out, _) = text(&o);
    assert!(out.contains("PASS  66") && out.contains("(grid)"), "{out}");
    let o = adv(p.path(), &["check", "-p", "2"]);
    assert_code(&o, 0);
    assert!(text(&o).0.contains("PASS  57"));
}

#[test]
fn check_plain_python_demo() {
    if !has("python") {
        eprintln!("skipping: python not on PATH");
        return;
    }
    let demo = repo_root().join("examples/plain-demo");
    let p = project(&[slash(&demo)]);
    write_samples(p.path(), SAMPLES);
    let o = adv(p.path(), &["check", "-y", "2015", "-d", "1", "-p", "1"]);
    assert_code(&o, 0);
    assert_eq!(text(&o).0.matches("PASS  6").count(), 2);
    let o = adv(p.path(), &["check", "-p", "2"]);
    assert_code(&o, 0);
    assert!(text(&o).0.contains("PASS  3"));
}
