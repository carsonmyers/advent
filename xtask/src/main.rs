//! `cargo xtask <task>`
//!
//! * `sdk-test [<lang>]` — run every SDK's kit conformance runner (from `sdk/<lang>/lang.toml`)
//!   against `sdk/spec/kit/*.json`. SDKs without a runner or toolchain are reported as skipped.
//! * `lang-check <lang>...` — scaffold the language's template inside the repo, swap in its
//!   protocol probe and check it through adv's runner against `sdk/spec/probe.json`
//!   (see `sdk/spec/PROBE.md`).
//! * `langs [--all]` — the priority list of `docs/languages/CATALOG.md` with each language's
//!   implemented tier (`--all` includes finished ones).
//! * `install` — `cargo install` the `adv` CLI/TUI and the `advent` GUI (into cargo's bin dir,
//!   which rustup puts on PATH), copy the SDK, Rust SDK crates, templates and (first time only)
//!   `lib/` into the per-user data dir, and on Windows add an "Advent" Start-menu entry.
//!   Re-run it to update.
//! * `dist [--target TRIPLE] [--no-webview] [--no-build] [--out DIR]` — a release archive for
//!   one platform (binaries + the bundle `adv setup` installs); see `dist.rs`.
//! * `screenshots` — render the README images into `docs/images/` headlessly (`apps/adv-screens`).
//! * `sample-survey [--fetch YEARS] [--cache DIR] [--verbose]` — run the AoC sample extractor over
//!   every cached day page and print per-day samples plus totals; `--fetch 2015..2025` first
//!   fetches missing pages (throttled, into the same cache). See `survey.rs`.

use std::path::{Path, PathBuf};
use std::process::Command;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

mod dist;
mod lang;
mod survey;

/// Run every SDK's kit conformance runner (`[conformance]` of `sdk/<lang>/lang.toml`).
/// Languages without a runner (tier < 3) or without their toolchain on PATH are skipped.
fn sdk_test(only: Option<&str>) -> anyhow::Result<()> {
    let root = root();
    let metas = lang::discover(&root)?;
    if let Some(o) = only
        && !metas.iter().any(|m| m.name == o)
    {
        anyhow::bail!("no sdk/{o}/lang.toml (known: {})", lang::names(&metas));
    }
    let mut failed = vec![];
    for meta in metas.iter().filter(|m| only.is_none_or(|o| o == m.name)) {
        let Some(conf) = &meta.conformance else {
            println!("[skip] {:<10} (no conformance runner; tier {})", meta.name, meta.tier);
            continue;
        };
        let missing = lang::missing_tools(meta, &root);
        if !missing.is_empty() {
            println!("[skip] {:<10} (missing {}){}", meta.name, missing.join(", "), lang::toolchain_hint(meta));
            continue;
        }
        let cwd = root.join(&conf.cwd);
        println!("[run ] {:<10} {}", meta.name, conf.cmd.join(" "));
        let program = lang::which(&conf.cmd[0], &cwd).unwrap_or_else(|| PathBuf::from(&conf.cmd[0]));
        let status = Command::new(program)
            .args(&conf.cmd[1..])
            .current_dir(&cwd)
            .env("ADV_SPEC_DIR", root.join("sdk/spec/kit"))
            .status();
        match status {
            Ok(s) if s.success() => println!("[ ok ] {}", meta.name),
            Ok(s) => {
                println!("[FAIL] {} ({s})", meta.name);
                failed.push(meta.name.clone());
            }
            Err(e) => {
                println!("[FAIL] {} (could not start: {e})", meta.name);
                failed.push(meta.name.clone());
            }
        }
    }
    if failed.is_empty() { Ok(()) } else { anyhow::bail!("conformance failed: {}", failed.join(", ")) }
}

/// Where `cargo install` puts binaries: `$CARGO_INSTALL_ROOT/bin`, `$CARGO_HOME/bin`, `~/.cargo/bin`.
fn cargo_bin_dir() -> anyhow::Result<PathBuf> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let base = env("CARGO_INSTALL_ROOT")
        .or_else(|| env("CARGO_HOME"))
        .or_else(|| home().map(|h| h.join(".cargo")))
        .ok_or_else(|| anyhow::anyhow!("cannot find the cargo home (set CARGO_HOME)"))?;
    Ok(base.join("bin"))
}

fn home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// The Rust SDK crates inherit `version`/`edition`/dependencies from a workspace, so the data dir
/// gets a minimal one: this repo's `[workspace.package]` and the `[workspace.dependencies]` that
/// do not point at crates left behind.
fn sdk_workspace_manifest(members: &[&str]) -> anyhow::Result<String> {
    let text = std::fs::read_to_string(root().join("Cargo.toml"))?;
    let doc: toml::Table = toml::from_str(&text)?;
    let ws = doc.get("workspace").and_then(|w| w.as_table()).ok_or_else(|| anyhow::anyhow!("no [workspace]"))?;
    let mut deps = toml::Table::new();
    if let Some(all) = ws.get("dependencies").and_then(|d| d.as_table()) {
        for (name, spec) in all {
            let path = spec.as_table().and_then(|t| t.get("path")).and_then(|p| p.as_str());
            if path.is_none_or(|p| members.contains(&p)) {
                deps.insert(name.clone(), spec.clone());
            }
        }
    }
    let mut out = toml::Table::new();
    out.insert("resolver".into(), "3".into());
    out.insert("members".into(), members.iter().map(|m| toml::Value::from(*m)).collect::<Vec<_>>().into());
    if let Some(p) = ws.get("package") {
        out.insert("package".into(), p.clone());
    }
    out.insert("dependencies".into(), deps.into());
    let mut top = toml::Table::new();
    top.insert("workspace".into(), out.into());
    Ok(format!(
        "# Written by `cargo xtask install` / `cargo xtask dist`: the workspace of the installed Rust SDK crates.\n{}",
        toml::to_string_pretty(&top)?
    ))
}

/// Copy what solutions link to into the per-user data dir: `sdk/`, the Rust SDK crates, the
/// shipped `templates/` (other templates there are kept) and `lib/<lang>/` (only languages not
/// there yet, so your own helpers are never overwritten).
fn install_data(data: &Path) -> anyhow::Result<()> {
    let manifest = sdk_workspace_manifest(adv_core::bundle::SDK_CRATES)?;
    for line in adv_core::bundle::install_data(&root(), data, &manifest)? {
        println!("[ ok ] {line}");
    }
    Ok(())
}

/// Whether `dir` is one of the `PATH` entries (case-insensitive on Windows).
fn on_path(dir: &Path) -> bool {
    let norm = |p: &Path| {
        let s = p.to_string_lossy().trim_end_matches(['/', '\\']).replace('\\', "/");
        if cfg!(windows) { s.to_lowercase() } else { s }
    };
    let want = norm(dir);
    std::env::var_os("PATH").is_some_and(|p| std::env::split_paths(&p).any(|e| norm(&e) == want))
}

/// Windows: `Advent.lnk` in the user's Start-menu programs, started in the home directory (so
/// the per-user configuration applies, not a project the installer was run from).
fn start_menu_shortcut(exe: &Path) -> anyhow::Result<()> {
    if let Some(lnk) = adv_core::bundle::start_menu_shortcut(exe)? {
        println!("[ ok ] Start-menu shortcut {}", lnk.display());
    }
    Ok(())
}

/// `cargo xtask install`: the `adv` CLI/TUI and the `advent` GUI into cargo's bin dir, the SDK
/// and templates into the per-user data dir, and (Windows) a Start-menu entry.
fn install() -> anyhow::Result<()> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    for (path, bin) in [("apps/adv", "adv"), ("apps/adv-gui", "advent")] {
        let status = Command::new(&cargo)
            .args(["install", "--locked", "--path", path, "--bin", bin])
            .current_dir(root())
            .status()?;
        if !status.success() {
            anyhow::bail!(
                "cargo install of {bin} failed ({status}); if it could not replace {bin}, close it and retry"
            );
        }
    }
    let bin = cargo_bin_dir()?;
    let exe = |name: &str| bin.join(format!("{name}{}", std::env::consts::EXE_SUFFIX));
    println!("[ ok ] installed {} and {}", exe("adv").display(), exe("advent").display());
    if !on_path(&bin) {
        println!("[warn] {} is not on PATH; add it to run `adv` and `advent` from anywhere", bin.display());
    }

    let (config_dir, data_dir) = adv_core::config::user_dirs()?;
    install_data(&data_dir)?;
    let config = config_dir.join(adv_core::config::CONFIG_FILE);
    if !config.exists() {
        println!(
            "[note] no per-user config yet: run `adv config add-dir <DIR>` (or start advent) to pick a solution folder"
        );
    }
    if cfg!(windows) {
        start_menu_shortcut(&exe("advent"))?;
    }
    Ok(())
}

/// `cargo xtask screenshots`: build `adv-screens` (and its demo solution) and render the README
/// images into `docs/images/` (GUI offscreen as PNG, TUI as SVG; nothing opens on screen).
fn screenshots() -> anyhow::Result<()> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let root = root();
    let status =
        Command::new(&cargo).args(["build", "--release", "-p", "adv-screens", "--bins"]).current_dir(&root).status()?;
    if !status.success() {
        anyhow::bail!("building adv-screens failed ({status})");
    }
    let exe = root.join("target/release").join(format!("adv-screens{}", std::env::consts::EXE_SUFFIX));
    let status = Command::new(exe).arg(root.join("docs/images")).current_dir(&root).status()?;
    if !status.success() {
        anyhow::bail!("adv-screens failed ({status})");
    }
    Ok(())
}

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        Some("sdk-test") => sdk_test(args.get(1).map(|s| s.as_str())),
        Some("lang-check") => {
            let rest: Vec<&str> = args[1..].iter().map(|s| s.as_str()).collect();
            let verbose = rest.contains(&"--verbose");
            let langs: Vec<&str> = rest.into_iter().filter(|a| !a.starts_with("--")).collect();
            if langs.is_empty() {
                anyhow::bail!("usage: cargo xtask lang-check <lang>... [--verbose]");
            }
            let root = root();
            let mut failed = vec![];
            for l in langs {
                if let Err(e) = lang::lang_check(&root, l, verbose) {
                    println!("[FAIL] {e:#}");
                    failed.push(l);
                }
            }
            if failed.is_empty() { Ok(()) } else { anyhow::bail!("lang-check failed: {}", failed.join(", ")) }
        }
        Some("langs") => lang::langs(&root(), args.iter().any(|a| a == "--all")),
        Some("install") => install(),
        Some("screenshots") => screenshots(),
        Some("dist") => dist::run(&root(), &args[1..], &sdk_workspace_manifest(adv_core::bundle::SDK_CRATES)?),
        Some("sample-survey") => survey::run(&args[1..]),
        _ => {
            eprintln!(
                "usage: cargo xtask sdk-test [<lang>]\n       cargo xtask lang-check <lang>... [--verbose]\n       \
                 cargo xtask langs [--all]\n       cargo xtask install\n       \
                 cargo xtask dist [--target TRIPLE] [--no-webview] [--no-build] [--out DIR]\n       \
                 cargo xtask screenshots\n       \
                 cargo xtask sample-survey [--fetch YEARS] [--cache DIR] [--verbose]"
            );
            std::process::exit(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn install_data_is_a_standalone_sdk() {
        let tmp = std::env::temp_dir().join(format!("adv-xtask-install-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        install_data(&tmp).unwrap();
        for f in ["sdk/python/adv", "sdk/go/go.mod", "templates/rust/adv.toml.tmpl", "lib/rust/Cargo.toml"] {
            assert!(tmp.join(f).exists(), "{f}");
        }
        assert!(!tmp.join("crates/adv-sdk/target").exists());
        // User edits to lib/ survive a reinstall; shipped templates are refreshed.
        std::fs::write(tmp.join("lib/rust/mine.txt"), "x").unwrap();
        std::fs::write(tmp.join("templates/rust/stale.txt"), "x").unwrap();
        install_data(&tmp).unwrap();
        assert!(tmp.join("lib/rust/mine.txt").exists());
        assert!(!tmp.join("templates/rust/stale.txt").exists());
        // The SDK crates resolve their inherited fields from the generated workspace.
        let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
        let out = Command::new(cargo)
            .args(["metadata", "--no-deps", "--format-version", "1", "--offline", "--manifest-path"])
            .arg(tmp.join("crates/adv-sdk/Cargo.toml"))
            .output()
            .unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        std::fs::remove_dir_all(&tmp).unwrap();
    }
}
