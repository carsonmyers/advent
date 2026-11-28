//! Per-language metadata (`sdk/<lang>/lang.toml`), the language status listing (`langs`), and the
//! protocol probe harness (`lang-check`, see `sdk/spec/PROBE.md`).

use adv_core::run::{RunEvent, RunInput, RunOutcome, RunRequest, Runner, resolve_program};
use adv_core::scaffold::{self, ScaffoldRequest};
use adv_core::{Manifest, PartRef, Project, PuzzleId, SolutionId, SolutionRef};
use adv_protocol::{InputKind, Line, Message};
use serde::Deserialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// `sdk/<lang>/lang.toml`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LangMeta {
    /// Language id = the `templates/<name>` and `sdk/<name>` directory names.
    pub name: String,
    pub display: String,
    /// Implemented tier: 1 protocol, 2 views, 3 kit.
    pub tier: u8,
    /// The language version the SDK was written and tested against.
    pub language_version: String,
    /// Oldest version known to work.
    #[serde(default)]
    pub min_version: Option<String>,
    /// The mise profile file that provides the toolchain (`mise.<lang>.toml`), if any.
    #[serde(default)]
    pub toolchain: Option<String>,
    /// Programs that must be on PATH to build and run solutions (checked before running).
    #[serde(default)]
    pub requires: Vec<String>,
    /// Third-party dependencies (should be empty; justify each in GUIDE.md).
    #[serde(default)]
    pub dependencies: Vec<String>,
    /// Host language whose SDK this one reuses (e.g. `java` for kotlin).
    #[serde(default)]
    pub host: Option<String>,
    #[serde(default)]
    pub host_version: Option<String>,
    /// `full` (shadows, snapshots at frames) or `lite` (verbosity 2 sends every patch).
    #[serde(default)]
    pub t2: Option<String>,
    /// The template's main file, relative to the solution dir; the probe replaces it.
    pub main: String,
    /// Kit conformance runner (tier 3).
    #[serde(default)]
    pub conformance: Option<Conformance>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Conformance {
    /// Relative to the repo root.
    #[serde(default = "dot")]
    pub cwd: String,
    pub cmd: Vec<String>,
}

fn dot() -> String {
    ".".into()
}

/// Every `sdk/*/lang.toml`, sorted by name.
pub fn discover(root: &Path) -> anyhow::Result<Vec<LangMeta>> {
    let mut out = vec![];
    for entry in std::fs::read_dir(root.join("sdk"))? {
        let path = entry?.path().join("lang.toml");
        if path.is_file() {
            let text = std::fs::read_to_string(&path)?;
            let meta: LangMeta = toml::from_str(&text)
                .map_err(|e| anyhow::anyhow!("{}: {}", path.display(), e.to_string().trim_end()))?;
            out.push(meta);
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// Resolve a program on PATH the way the runner does (PATHEXT on Windows).
pub fn which(name: &str, cwd: &Path) -> Option<PathBuf> {
    let path = std::env::var_os("PATH");
    let pathext = std::env::var_os("PATHEXT");
    resolve_program(name, cwd, path.as_deref(), pathext.as_deref())
}

/// The missing `requires` programs of `meta`.
pub fn missing_tools(meta: &LangMeta, root: &Path) -> Vec<String> {
    meta.requires.iter().filter(|t| which(t, root).is_none()).cloned().collect()
}

pub fn toolchain_hint(meta: &LangMeta) -> String {
    match &meta.toolchain {
        Some(t) => format!(" (toolchain: {t}; try `MISE_ENV={} mise install`)", meta.name),
        None => String::new(),
    }
}

// ------------------------------------------------------------------------------------- langs

/// One entry of the `## Priority` list in `docs/languages/CATALOG.md`.
#[derive(Debug, Clone, PartialEq)]
pub struct PriorityEntry {
    pub id: String,
    pub note: String,
}

/// Parse the `## Priority` section: list items (`1. id ...`, `- id ...`), first word = language
/// id (backticks allowed), the rest is a free-form note. Stops at the next `## ` heading.
pub fn parse_priority(catalog: &str) -> Vec<PriorityEntry> {
    let mut out = vec![];
    let mut inside = false;
    for line in catalog.lines() {
        let t = line.trim();
        if let Some(h) = t.strip_prefix("## ") {
            inside = h.trim().eq_ignore_ascii_case("priority");
            continue;
        }
        if !inside {
            continue;
        }
        let item = if let Some(rest) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")) {
            rest
        } else if let Some(dot) = t.find(". ")
            && t[..dot].chars().all(|c| c.is_ascii_digit())
            && dot > 0
        {
            &t[dot + 2..]
        } else {
            continue;
        };
        let item = item.trim();
        let (id, note) = item.split_once(char::is_whitespace).unwrap_or((item, ""));
        let id = id.trim_end_matches([':', ',', '.']).trim_matches('`').to_ascii_lowercase();
        if id.is_empty() {
            continue;
        }
        let note = note.trim().trim_start_matches(['—', '-', ':']).trim().to_string();
        out.push(PriorityEntry { id, note });
    }
    out
}

/// The language ids that have a row in the `## Catalog` tables (first cell of each table row,
/// minus header and separator rows). Stops at the next `## ` heading after `## Catalog`.
pub fn parse_catalog_ids(catalog: &str) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    let mut inside = false;
    for line in catalog.lines() {
        let t = line.trim();
        if let Some(h) = t.strip_prefix("## ") {
            inside = h.trim().eq_ignore_ascii_case("catalog");
            continue;
        }
        if !inside {
            continue;
        }
        let Some(rest) = t.strip_prefix('|') else { continue };
        let cell = rest.split('|').next().unwrap_or("").trim().trim_matches('`').to_ascii_lowercase();
        if cell.is_empty() || cell == "id" || cell.chars().all(|c| c == '-' || c == ':') {
            continue;
        }
        out.insert(cell);
    }
    out
}

/// What `langs` reports below the table, for the add-language skill's pre-steps.
#[derive(Debug, Default, PartialEq)]
pub struct CatalogIssues {
    /// In the priority list, but no row in the catalog tables.
    pub missing_entries: Vec<String>,
    /// In the priority list, but already at T3.
    pub implemented: Vec<String>,
}

pub fn catalog_issues(prio: &[PriorityEntry], catalog_ids: &std::collections::BTreeSet<String>, tier: impl Fn(&str) -> u8) -> CatalogIssues {
    CatalogIssues {
        missing_entries: prio.iter().filter(|e| !catalog_ids.contains(&e.id)).map(|e| e.id.clone()).collect(),
        implemented: prio.iter().filter(|e| tier(&e.id) >= 3).map(|e| e.id.clone()).collect(),
    }
}

/// `cargo xtask langs [--all]`: the priority list with each language's implemented tier.
pub fn langs(root: &Path, all: bool) -> anyhow::Result<()> {
    let catalog_path = root.join("docs/languages/CATALOG.md");
    let catalog = std::fs::read_to_string(&catalog_path)
        .map_err(|e| anyhow::anyhow!("reading {}: {e}", catalog_path.display()))?;
    let prio = parse_priority(&catalog);
    let metas: BTreeMap<String, LangMeta> = discover(root)?.into_iter().map(|m| (m.name.clone(), m)).collect();
    println!(
        "{:>3}  {:<14} {:<8} {:<6} {:<12} {:<20} {:<5} note",
        "#", "language", "status", "next", "host", "version", "mise"
    );
    let mut seen = std::collections::BTreeSet::new();
    let row = |pos: String, id: &str, note: &str| {
        let meta = metas.get(id);
        let tier = meta.map(|m| m.tier).unwrap_or(0);
        if tier >= 3 && !all {
            return;
        }
        let status = match (tier, meta.and_then(|m| m.t2.as_deref())) {
            (0, _) => "none".to_string(),
            (3, _) => "done".to_string(),
            (2, Some("lite")) => "T2-lite".to_string(),
            (t, _) => format!("T{t}"),
        };
        let next = match tier {
            0 => "A",
            1 => "B/C",
            2 => "C",
            _ => "-",
        };
        let host = match meta.and_then(|m| m.host.as_ref().map(|h| (h, m.host_version.as_deref()))) {
            Some((h, Some(v))) => format!("{h}@{v}"),
            Some((h, None)) => h.clone(),
            None => String::new(),
        };
        let version = meta.map(|m| m.language_version.clone()).unwrap_or_default();
        let profile = if root.join(format!("mise.{id}.toml")).is_file() { "yes" } else { "no" };
        println!("{pos:>3}  {id:<14} {status:<8} {next:<6} {host:<12} {version:<20} {profile:<5} {note}");
    };
    for (i, e) in prio.iter().enumerate() {
        seen.insert(e.id.clone());
        row((i + 1).to_string(), &e.id, &e.note);
    }
    // Implemented languages missing from the priority list (e.g. the original four).
    for id in metas.keys().filter(|k| !seen.contains(*k)) {
        row("-".into(), id, "(not in the priority list)");
    }
    let issues = catalog_issues(&prio, &parse_catalog_ids(&catalog), |id| metas.get(id).map(|m| m.tier).unwrap_or(0));
    println!();
    if !issues.missing_entries.is_empty() {
        println!("no catalog entry: {}", issues.missing_entries.join(", "));
    }
    if !issues.implemented.is_empty() {
        println!("implemented (T3), still in the priority list: {}", issues.implemented.join(", "));
    }
    Ok(())
}

// -------------------------------------------------------------------------------- lang-check

#[derive(Debug, Deserialize)]
struct ProbeFile {
    cases: Vec<ProbeCase>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProbeCase {
    name: String,
    #[serde(default = "one")]
    tier: u8,
    #[serde(default)]
    mode: Option<String>,
    part: u8,
    #[serde(default)]
    verbosity: u8,
    input: String,
    #[serde(default)]
    env: BTreeMap<String, String>,
    #[serde(default)]
    extra_args: Vec<String>,
    expect: Expect,
}

fn one() -> u8 {
    1
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Expect {
    answer: Option<String>,
    success: Option<bool>,
    #[serde(default)]
    hello: bool,
    #[serde(default)]
    logs: Vec<String>,
    #[serde(default)]
    values: Vec<BTreeMap<String, Value>>,
    error_contains: Option<String>,
    #[serde(default)]
    absent: Vec<String>,
    #[serde(default)]
    present: Vec<String>,
    #[serde(default)]
    grid: BTreeMap<String, Vec<String>>,
    #[serde(default)]
    plain_only: bool,
}

/// What one run produced, normalized for checking.
#[derive(Debug, Default)]
struct Observed {
    success: bool,
    status: String,
    answer: Option<String>,
    messages: Vec<Message>,
    /// Plain stdout lines (ndjson mode: non-message lines; plain mode: all lines).
    text: Vec<String>,
    stderr: Vec<String>,
    build: Vec<String>,
}

fn kind_of(m: &Message) -> String {
    serde_json::to_value(m)
        .ok()
        .and_then(|v| v.get("$adv").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default()
}

fn observe(events: Vec<RunEvent>, outcome: RunOutcome) -> Observed {
    let mut o = Observed {
        success: outcome.status.success(),
        status: format!("{:?}", outcome.status),
        answer: outcome.answer,
        ..Default::default()
    };
    for ev in events {
        match ev {
            RunEvent::Line(Line::Message(m)) => o.messages.push(m),
            RunEvent::Line(Line::Text(t)) => o.text.push(t),
            RunEvent::Line(Line::Invalid { line, error }) => o.text.push(format!("{line}    <invalid: {error}>")),
            RunEvent::Stderr(s) => o.stderr.push(s),
            RunEvent::BuildOutput(s) => o.build.push(s),
            _ => {}
        }
    }
    o
}

/// The failures of `o` against `e` (empty = pass).
fn check(lang: &str, e: &Expect, o: &Observed) -> Vec<String> {
    let mut f = vec![];
    if let Some(want) = &e.answer
        && o.answer.as_deref() != Some(want.as_str())
    {
        f.push(format!("answer: expected {want:?}, got {:?}", o.answer));
    }
    if let Some(want) = e.success
        && want != o.success
    {
        f.push(format!("exit: expected {}, got {}", if want { "success" } else { "failure" }, o.status));
    }
    let kinds: Vec<String> = o.messages.iter().map(kind_of).collect();
    if e.hello && !o.messages.iter().any(|m| matches!(m, Message::Hello { protocol: 1, .. })) {
        f.push("no `hello` message with protocol 1".into());
    }
    // The SDK id names the language (`<id>/<version>`), also for guests built on a host SDK.
    if e.hello {
        let prefix = format!("{lang}/");
        for m in &o.messages {
            if let Message::Hello { sdk, .. } = m
                && !sdk.as_deref().is_some_and(|s| s.starts_with(&prefix))
            {
                f.push(format!("`hello` sdk is {sdk:?}, expected \"{prefix}<version>\""));
            }
        }
    }
    for want in &e.logs {
        if !o.messages.iter().any(|m| matches!(m, Message::Log { msg, .. } if msg == want)) {
            f.push(format!("no log with msg {want:?}"));
        }
    }
    for pair in &e.values {
        for (name, value) in pair {
            let found = o.messages.iter().any(|m| match m {
                Message::Value { name: n, value: v } => n == name && json_eq(v, value),
                _ => false,
            });
            if !found {
                f.push(format!("no value message {name} = {value}"));
            }
        }
    }
    if let Some(want) = &e.error_contains
        && !o.messages.iter().any(|m| matches!(m, Message::Error { msg } if msg.contains(want.as_str())))
    {
        f.push(format!("no error message containing {want:?}"));
    }
    for k in &e.absent {
        if kinds.iter().any(|x| x == k) {
            f.push(format!("unexpected `{k}` message"));
        }
    }
    for k in &e.present {
        if !kinds.iter().any(|x| x == k) {
            f.push(format!("missing `{k}` message"));
        }
    }
    if !e.grid.is_empty() {
        let mut tl = adv_viz::Timeline::with_builtins();
        for m in &o.messages {
            tl.push(m);
        }
        for (id, err) in tl.errors() {
            f.push(format!("viz error in view {id}: {err}"));
        }
        let scene = tl.live().to_json();
        for (id, rows) in &e.grid {
            let view = scene["views"].as_array().and_then(|vs| vs.iter().find(|v| v["id"] == id.as_str()));
            match view {
                None => f.push(format!("no view {id:?}")),
                Some(v) => {
                    let got = &v["state"]["rows"];
                    if got != &serde_json::json!(rows) {
                        f.push(format!("view {id:?} rows: expected {rows:?}, got {got}"));
                    }
                }
            }
        }
    }
    if e.plain_only && o.text.iter().any(|l| l.trim_start().starts_with("{\"$adv\"")) {
        f.push("plain mode printed protocol messages".into());
    }
    f
}

fn json_eq(a: &Value, b: &Value) -> bool {
    match (a.as_f64(), b.as_f64()) {
        (Some(x), Some(y)) => (x - y).abs() < 1e-9,
        _ => a == b,
    }
}

fn solution_ref(dir: &Path) -> anyhow::Result<SolutionRef> {
    let manifest = Manifest::load(&dir.join(adv_core::manifest::MANIFEST_FILE))?;
    Ok(SolutionRef {
        id: SolutionId(adv_core::manifest::path_to_slash(dir)),
        dir: dir.to_path_buf(),
        manifest: Arc::new(manifest),
    })
}

fn scaffold_into(project: &Project, lang: &str, dest: &Path) -> anyhow::Result<ScaffoldRequest> {
    if dest.exists() {
        std::fs::remove_dir_all(dest)?;
    }
    let req = ScaffoldRequest {
        template: lang.into(),
        name: "probe".into(),
        event: "aoc".into(),
        year: 2025,
        day: 1,
        parts: vec![1, 2],
        dest: Some(dest.to_path_buf()),
        parse_hint: Some("lines".into()),
    };
    scaffold::scaffold(project, &req)?;
    Ok(req)
}

/// Run through adv's runner (ndjson), optionally with conflicting env / unknown flags.
async fn run_ndjson(runner: &Runner, sol: &SolutionRef, case: &ProbeCase, skip_build: bool) -> Observed {
    let mut sol = sol.clone();
    if !case.env.is_empty() || !case.extra_args.is_empty() {
        let mut m = (*sol.manifest).clone();
        m.run.env.extend(case.env.clone());
        m.run.command.extend(case.extra_args.clone());
        sol.manifest = Arc::new(m);
    }
    let req = RunRequest {
        solution: sol,
        part: PartRef { puzzle: PuzzleId::aoc(2025, 1), part: case.part },
        input: RunInput { kind: InputKind::Sample, sample_index: Some(0), text: case.input.clone() },
        verbosity: case.verbosity,
        skip_build,
        timeout: Some(std::time::Duration::from_secs(if skip_build { 120 } else { 900 })),
    };
    let (events, outcome) = runner.run_to_end(req).await;
    observe(events, outcome)
}

/// Run the manifest's run command by hand: only `--part N`, no `ADV_*` env, input on stdin.
fn run_plain(root: &Path, sol: &SolutionRef, case: &ProbeCase) -> Observed {
    use std::io::Write;
    let vars = adv_core::manifest::ExpandVars { root, solution_dir: &sol.dir };
    let run = &sol.manifest.run;
    let mut argv: Vec<String> = run.command.iter().map(|a| adv_core::manifest::expand(a, &vars)).collect();
    argv.extend(["--part".into(), case.part.to_string()]);
    let mut o = Observed::default();
    let Some(program) = which(&argv[0], &sol.dir) else {
        o.status = format!("cannot find {}", argv[0]);
        return o;
    };
    let mut cmd = std::process::Command::new(program);
    cmd.args(&argv[1..]).current_dir(&sol.dir);
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("ADV_") {
            cmd.env_remove(k);
        }
    }
    cmd.env("ADV_ROOT", adv_core::manifest::path_to_slash(root));
    cmd.env("ADV_SOLUTION_DIR", adv_core::manifest::path_to_slash(&sol.dir));
    for (k, v) in &run.env {
        cmd.env(k, adv_core::manifest::expand(v, &vars));
    }
    cmd.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            o.status = format!("spawn failed: {e}");
            return o;
        }
    };
    let input = case.input.clone();
    let mut stdin = child.stdin.take().expect("stdin");
    let writer = std::thread::spawn(move || {
        let _ = stdin.write_all(input.as_bytes());
    });
    let out = child.wait_with_output();
    let _ = writer.join();
    let out = match out {
        Ok(out) => out,
        Err(e) => {
            o.status = format!("wait failed: {e}");
            return o;
        }
    };
    o.success = out.status.success();
    o.status = format!("{}", out.status);
    let stdout = String::from_utf8_lossy(&out.stdout);
    let mut collector = adv_protocol::OutputCollector::new();
    for line in stdout.lines() {
        let parsed = adv_protocol::parse_line(line);
        collector.observe(&parsed);
        if let Line::Message(m) = parsed {
            o.messages.push(m);
        }
        o.text.push(line.trim_end_matches('\r').to_string());
    }
    o.answer = collector.answer().map(str::to_string);
    o.stderr = String::from_utf8_lossy(&out.stderr).lines().map(str::to_string).collect();
    o
}

fn dump(o: &Observed) {
    let tail = |label: &str, lines: &[String]| {
        if !lines.is_empty() {
            println!("       {label} (last {}):", lines.len().min(15));
            for l in &lines[lines.len().saturating_sub(15)..] {
                println!("         {l}");
            }
        }
    };
    tail("build", &o.build);
    let msgs: Vec<String> = o.messages.iter().filter_map(|m| serde_json::to_string(m).ok()).collect();
    tail("messages", &msgs);
    tail("stdout text", &o.text);
    tail("stderr", &o.stderr);
    println!("       status: {}", o.status);
}

/// `cargo xtask lang-check <lang> [--verbose]`.
pub fn lang_check(root: &Path, lang: &str, verbose: bool) -> anyhow::Result<()> {
    let metas = discover(root)?;
    let meta = metas
        .iter()
        .find(|m| m.name == lang)
        .ok_or_else(|| anyhow::anyhow!("no sdk/{lang}/lang.toml (known: {})", names(&metas)))?;
    let missing = missing_tools(meta, root);
    if !missing.is_empty() {
        println!("[skip] {lang}: missing {}{}", missing.join(", "), toolchain_hint(meta));
        return Ok(());
    }
    let probe_src = root.join("sdk").join(lang).join("probe").join(format!("{}.tmpl", meta.main));
    let probe =
        std::fs::read_to_string(&probe_src).map_err(|e| anyhow::anyhow!("reading {}: {e}", probe_src.display()))?;
    let cases: ProbeFile = serde_json::from_str(&std::fs::read_to_string(root.join("sdk/spec/probe.json"))?)?;

    let project = Project::open(root)?;
    let base = root.join("solutions").join("lang-dev").join(lang).join("a").join("b");
    let probe_dir = base.join("probe");
    let req = scaffold_into(&project, lang, &probe_dir)?;
    let vars = scaffold::variables(&project, &req, &probe_dir);
    let main_path = probe_dir.join(&meta.main);
    if !main_path.is_file() {
        anyhow::bail!("the template has no {} (lang.toml `main`)", meta.main);
    }
    std::fs::write(&main_path, scaffold::render(&probe, &vars))?;
    let sol = solution_ref(&probe_dir)?;

    let rt = tokio::runtime::Runtime::new()?;
    let runner = Runner::new(root.to_path_buf());
    let (mut pass, mut fail, mut skip) = (0, 0, 0);
    let mut built = false;
    println!(
        "[lang-check] {} {} (min {}), tier {}, in {}",
        meta.display,
        meta.language_version,
        meta.min_version.as_deref().unwrap_or("?"),
        meta.tier,
        probe_dir.display()
    );
    if !meta.dependencies.is_empty() {
        println!("[note] third-party dependencies: {}", meta.dependencies.join(", "));
    }
    for case in &cases.cases {
        if case.tier > meta.tier {
            skip += 1;
            if verbose {
                println!("SKIP {} (needs tier {})", case.name, case.tier);
            }
            continue;
        }
        let o = if case.mode.as_deref() == Some("plain") {
            if !built {
                // Plain mode needs the build output: build through the runner first.
                let warm = ProbeCase {
                    name: "build".into(),
                    tier: 1,
                    mode: None,
                    part: 1,
                    verbosity: 0,
                    input: String::new(),
                    env: BTreeMap::new(),
                    extra_args: vec![],
                    expect: Expect::default(),
                };
                rt.block_on(run_ndjson(&runner, &sol, &warm, false));
                built = true;
            }
            run_plain(root, &sol, case)
        } else {
            let o = rt.block_on(run_ndjson(&runner, &sol, case, built));
            built = true;
            o
        };
        let failures = check(lang, &case.expect, &o);
        if failures.is_empty() {
            pass += 1;
            println!("PASS {}", case.name);
            if verbose {
                dump(&o);
            }
        } else {
            fail += 1;
            println!("FAIL {}", case.name);
            for f in &failures {
                println!("       - {f}");
            }
            dump(&o);
        }
    }

    // The template's own stub main, from a fresh scaffold.
    let stub_dir = base.join("stub");
    scaffold_into(&project, lang, &stub_dir)?;
    let stub = solution_ref(&stub_dir)?;
    let case = ProbeCase {
        name: "template stub".into(),
        tier: 1,
        mode: None,
        part: 1,
        verbosity: 1,
        input: "x\ny\nz\n".into(),
        env: BTreeMap::new(),
        extra_args: vec![],
        expect: Expect { answer: Some("3".into()), success: Some(true), ..Default::default() },
    };
    let o = rt.block_on(run_ndjson(&runner, &stub, &case, false));
    let failures = check(lang, &case.expect, &o);
    if failures.is_empty() {
        pass += 1;
        println!("PASS template stub");
    } else {
        fail += 1;
        println!("FAIL template stub");
        for f in &failures {
            println!("       - {f}");
        }
        dump(&o);
    }

    println!("[lang-check] {lang}: {pass} passed, {fail} failed, {skip} skipped (above tier {})", meta.tier);
    if fail > 0 { anyhow::bail!("lang-check {lang} failed") } else { Ok(()) }
}

pub fn names(metas: &[LangMeta]) -> String {
    metas.iter().map(|m| m.name.as_str()).collect::<Vec<_>>().join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn priority_parsing() {
        let md = "# Catalog\n\n## Priority\nEdit me.\n\n1. csharp — .NET 10\n2. `ruby`\n- cpp: header-only\n* JavaScript\n\n## Catalog\n1. nope\n";
        let p = parse_priority(md);
        let ids: Vec<&str> = p.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["csharp", "ruby", "cpp", "javascript"]);
        assert_eq!(p[0].note, ".NET 10");
        assert_eq!(p[2].note, "header-only");
    }

    #[test]
    fn catalog_entries_and_issues() {
        let md = "## Priority\n* ruby\n* dart\n* go\n\n## Catalog\n### Scripting\n| id | language |\n|---|---|\n| ruby | Ruby |\n| `go` | Go |\n\n## Corrections log\n| dart | not a row |\n";
        let ids = parse_catalog_ids(md);
        assert_eq!(ids.iter().map(String::as_str).collect::<Vec<_>>(), ["go", "ruby"]);
        let issues = catalog_issues(&parse_priority(md), &ids, |id| if id == "go" { 3 } else { 0 });
        assert_eq!(issues, CatalogIssues { missing_entries: vec!["dart".into()], implemented: vec!["go".into()] });
    }

    #[test]
    fn shipped_lang_files_parse() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let metas = discover(root).unwrap();
        for m in &metas {
            assert!(root.join("templates").join(&m.name).join("adv.toml.tmpl").is_file(), "{} has no template", m.name);
            assert!(
                root.join("sdk").join(&m.name).join("probe").join(format!("{}.tmpl", m.main)).is_file(),
                "{} has no probe",
                m.name
            );
            assert!((1..=3).contains(&m.tier), "{}: tier", m.name);
        }
    }

    #[test]
    fn probe_cases_parse() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let f: ProbeFile =
            serde_json::from_str(&std::fs::read_to_string(root.join("sdk/spec/probe.json")).unwrap()).unwrap();
        assert!(f.cases.len() >= 10);
    }
}
