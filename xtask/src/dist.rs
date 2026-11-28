//! `cargo xtask dist [--target TRIPLE] [--no-webview] [--no-build] [--out DIR]`: a release archive
//! for one platform, as the release workflow (`.github/workflows/release.yml`) publishes it.
//!
//! ```text
//! dist/adv-<target>/
//!   adv[.exe]  advent[.exe]          the CLI/TUI and the GUI (release builds)
//!   install.ps1 | install.sh         installs from this folder (no download)
//!   README.md  INSTALL.txt
//!   share/                           what `adv setup` copies into the per-user data dir
//!     sdk/  crates/adv-sdk/  crates/adv-protocol/  templates/  lib/  sdk-workspace.toml
//! dist/adv-<target>.zip (Windows) | dist/adv-<target>.tar.gz (elsewhere)
//! ```
//!
//! Asset names carry no version, so `releases/latest/download/adv-<target>.zip` always works.
//! The two binaries are built in separate cargo invocations so the CLI's `webview-login`
//! feature doesn't leak into the GUI through feature unification. `--no-webview` builds the CLI
//! without it (Linux release builds: no webkit2gtk runtime dependency; paste login still works).

use std::path::{Path, PathBuf};
use std::process::Command;

struct Opts {
    target: Option<String>,
    webview: bool,
    build: bool,
    out: PathBuf,
}

fn parse(args: &[String], root: &Path) -> anyhow::Result<Opts> {
    let mut o = Opts { target: None, webview: true, build: true, out: root.join("dist") };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--target" => o.target = Some(it.next().ok_or_else(|| anyhow::anyhow!("--target needs a value"))?.clone()),
            "--out" => o.out = PathBuf::from(it.next().ok_or_else(|| anyhow::anyhow!("--out needs a value"))?),
            "--no-webview" => o.webview = false,
            "--no-build" => o.build = false,
            other => anyhow::bail!("unknown option {other}"),
        }
    }
    Ok(o)
}

fn host_target() -> anyhow::Result<String> {
    let out = Command::new("rustc").arg("-vV").output()?;
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .find_map(|l| l.strip_prefix("host: "))
        .map(str::to_string)
        .ok_or_else(|| anyhow::anyhow!("could not read the host target from `rustc -vV`"))
}

fn cargo_build(root: &Path, package: &str, bin: &str, target: &str, extra: &[&str]) -> anyhow::Result<()> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".into());
    let status = Command::new(cargo)
        .args(["build", "--release", "--locked", "-p", package, "--bin", bin, "--target", target])
        .args(extra)
        .current_dir(root)
        .status()?;
    if !status.success() {
        anyhow::bail!("building {bin} failed ({status})");
    }
    Ok(())
}

pub fn run(root: &Path, args: &[String], sdk_workspace: &str) -> anyhow::Result<()> {
    let o = parse(args, root)?;
    let target = match o.target {
        Some(t) => t,
        None => host_target()?,
    };
    let windows = target.contains("windows");
    let exe = if windows { ".exe" } else { "" };
    if o.build {
        cargo_build(root, "adv", "adv", &target, if o.webview { &[] } else { &["--no-default-features"] })?;
        cargo_build(root, "adv-gui", "advent", &target, &[])?;
    }
    let name = format!("adv-{target}");
    let dir = o.out.join(&name);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    std::fs::create_dir_all(&dir)?;
    let bins = root.join("target").join(&target).join("release");
    for b in ["adv", "advent"] {
        let file = format!("{b}{exe}");
        std::fs::copy(bins.join(&file), dir.join(&file))
            .map_err(|e| anyhow::anyhow!("{}: {e} (build it, or drop --no-build)", bins.join(&file).display()))?;
    }
    // The data `adv setup` installs, laid out like the repository.
    let share = dir.join("share");
    for sub in ["sdk", "templates", "lib"] {
        adv_core::bundle::copy_tree(&root.join(sub), &share.join(sub))?;
    }
    for c in adv_core::bundle::SDK_CRATES {
        adv_core::bundle::copy_tree(&root.join(c), &share.join(c))?;
    }
    std::fs::write(share.join(adv_core::bundle::SDK_WORKSPACE), sdk_workspace)?;
    let script = if windows { "install.ps1" } else { "install.sh" };
    std::fs::copy(root.join("scripts").join(script), dir.join(script))?;
    std::fs::copy(root.join("README.md"), dir.join("README.md"))?;
    std::fs::write(dir.join("INSTALL.txt"), install_text(windows))?;

    let archive = if windows { format!("{name}.zip") } else { format!("{name}.tar.gz") };
    let archive_path = o.out.join(&archive);
    let _ = std::fs::remove_file(&archive_path);
    // bsdtar (Windows 10+, macOS) writes zip with -a; GNU tar on Linux only needs tar.gz.
    let flags = if windows { "-a -cf" } else { "-czf" };
    let status = Command::new("tar").args(flags.split(' ')).arg(&archive).arg(&name).current_dir(&o.out).status()?;
    if !status.success() {
        anyhow::bail!("tar failed ({status})");
    }
    println!("[ ok ] {}", archive_path.display());
    Ok(())
}

fn install_text(windows: bool) -> String {
    let run = if windows {
        "Right-click install.ps1 > Run with PowerShell, or in PowerShell:\n\n    powershell -ExecutionPolicy Bypass -File .\\install.ps1\n"
    } else {
        "In a terminal, in this folder:\n\n    sh install.sh\n"
    };
    format!(
        "adv: an Advent of Code companion (CLI, terminal UI and desktop app)\n\n\
         To install from this folder:\n\n{run}\n\
         It puts adv and advent on your PATH and installs the language SDKs and templates\n\
         (`adv setup`). Then open a new terminal and run `adv` (terminal UI) or `advent`\n\
         (desktop app). See README.md for a tour.\n"
    )
}
