//! `adv solution`: show or edit one solution's `adv.toml`, chosen by path (`--dir`, default: the
//! nearest `adv.toml` at or above the current directory). Edits keep the file's comments and
//! layout and are refused when the result would not be a valid manifest.

use super::style::{Tone, paint};
use adv_core::manifest::{
    MANIFEST_FILE, MANIFEST_KEYS, Manifest, Solves, add_solves, manifest_key_kind, remove_solves, set_manifest_value,
    unset_manifest_value,
};
use adv_core::{EventId, Project, Registry};
use clap::{Args, Subcommand};
use std::path::{Path, PathBuf};

#[derive(Debug, Args)]
pub struct SolutionArgs {
    /// The solution: its directory or its adv.toml (default: the nearest adv.toml at or above
    /// the current directory).
    #[arg(long, short = 'C', global = true)]
    dir: Option<PathBuf>,
    #[command(subcommand)]
    action: Option<SolutionAction>,
}

#[derive(Debug, Subcommand)]
enum SolutionAction {
    /// Show the manifest and whether adv discovers the solution (the default).
    Show,
    /// List the keys that `set` and `unset` take.
    Keys,
    /// Print a value (lists as TOML arrays).
    Get { key: String },
    /// Set a value. Commands and globs: a TOML array or words (`"python main.py"`).
    Set { key: String, value: String },
    /// Remove a value.
    Unset { key: String },
    /// Add or remove the puzzles this solution solves.
    Solves {
        #[command(subcommand)]
        action: SolvesAction,
    },
    /// Print the path of the adv.toml.
    Path,
    /// Open the adv.toml in $VISUAL / $EDITOR (else the default app).
    Edit,
}

#[derive(Debug, Subcommand)]
enum SolvesAction {
    /// Add a puzzle (or more parts of one already listed).
    Add {
        #[arg(short = 'y', long)]
        year: u32,
        #[arg(short = 'd', long)]
        day: u32,
        /// Parts, comma-separated (default: 1,2).
        #[arg(short = 'p', long, value_delimiter = ',', default_value = "1,2")]
        parts: Vec<u8>,
        #[arg(long, default_value = EventId::AOC)]
        event: String,
    },
    /// Remove a puzzle.
    Remove {
        #[arg(short = 'y', long)]
        year: u32,
        #[arg(short = 'd', long)]
        day: u32,
        #[arg(long, default_value = EventId::AOC)]
        event: String,
    },
}

/// The manifest `dir` names (a directory or the file), or the nearest one at or above `cwd`.
fn manifest_path(dir: Option<&Path>, cwd: &Path) -> anyhow::Result<PathBuf> {
    match dir {
        Some(d) => {
            let d = if d.is_absolute() { d.to_path_buf() } else { cwd.join(d) };
            let file = if d.is_file() { d } else { d.join(MANIFEST_FILE) };
            if !file.is_file() {
                anyhow::bail!("no {MANIFEST_FILE} at {} (create one with `adv new`)", file.display());
            }
            Ok(file)
        }
        None => {
            cwd.ancestors().map(|a| a.join(MANIFEST_FILE)).find(|f| f.is_file()).ok_or_else(|| {
                anyhow::anyhow!("no {MANIFEST_FILE} in {} or above (pass --dir <solution>)", cwd.display())
            })
        }
    }
}

pub fn run(args: SolutionArgs) -> anyhow::Result<()> {
    let cwd = std::env::current_dir()?;
    let path = manifest_path(args.dir.as_deref(), &cwd)?;
    match args.action.unwrap_or(SolutionAction::Show) {
        SolutionAction::Show => show(&path, &cwd),
        SolutionAction::Keys => {
            for (k, kind, doc) in MANIFEST_KEYS {
                println!("{k:<18} {:<16} {}", kind.describe(), paint(Tone::Dim, doc));
            }
            println!(
                "{:<18} {:<16} {}",
                "run.env.NAME",
                "string",
                paint(Tone::Dim, "environment variable of the run step")
            );
            println!(
                "{:<18} {:<16} {}",
                "build.env.NAME",
                "string",
                paint(Tone::Dim, "environment variable of the build step")
            );
            println!("solves: `adv solution solves add|remove -y <year> -d <day>`");
            Ok(())
        }
        SolutionAction::Get { key } => {
            let text = std::fs::read_to_string(&path)?;
            let doc = adv_core::tomledit::parse_doc(&text, &path.display().to_string()).map_err(anyhow::Error::msg)?;
            match adv_core::tomledit::get(&doc, key.trim()) {
                Some(item) => {
                    match item.as_str() {
                        Some(s) => println!("{s}"),
                        None => println!("{}", item.to_string().trim()),
                    }
                    Ok(())
                }
                None => Err(super::Exit(1).into()),
            }
        }
        SolutionAction::Set { key, value } => {
            if manifest_key_kind(&key).is_none() {
                anyhow::bail!("unknown key {key:?} (see `adv solution keys`)");
            }
            set_manifest_value(&path, &key, &value)?;
            println!("{} {} in {}", paint(Tone::Good, "set"), key.trim(), path.display());
            Ok(())
        }
        SolutionAction::Unset { key } => {
            let (removed, _) = unset_manifest_value(&path, &key)?;
            if removed {
                println!("{} {} in {}", paint(Tone::Good, "unset"), key.trim(), path.display());
            } else {
                println!("{} {} is not set", paint(Tone::Dim, "note:"), key.trim());
            }
            Ok(())
        }
        SolutionAction::Solves { action } => match action {
            SolvesAction::Add { year, day, parts, event } => {
                let s = Solves { event: EventId(event.clone()), year, day, parts };
                let m = add_solves(&path, &s)?;
                println!("{} {}", paint(Tone::Good, "solves"), solves_text(&m));
                Ok(())
            }
            SolvesAction::Remove { year, day, event } => {
                let (n, m) = remove_solves(&path, &EventId(event.clone()), year, day)?;
                if n == 0 {
                    anyhow::bail!("{event} {year} day {day} is not listed in {}", path.display());
                }
                println!("{} {}", paint(Tone::Good, "solves"), solves_text(&m));
                Ok(())
            }
        },
        SolutionAction::Path => {
            println!("{}", path.display());
            Ok(())
        }
        SolutionAction::Edit => {
            super::editor::open_for_editing(&path)?;
            if let Err(e) = Manifest::load(&path) {
                eprintln!("{} {e}", paint(Tone::Bad, "warning:"));
            }
            Ok(())
        }
    }
}

fn solves_text(m: &Manifest) -> String {
    m.solves
        .iter()
        .map(|s| {
            let parts: Vec<String> = s.parts.iter().map(u8::to_string).collect();
            format!("{} {} day {} part {}", s.event.as_str(), s.year, s.day, parts.join(","))
        })
        .collect::<Vec<_>>()
        .join("; ")
}

fn cmd_text(c: &adv_core::manifest::Command) -> String {
    let mut s = c.command.join(" ");
    if let Some(t) = c.timeout_secs {
        s.push_str(&format!("  (timeout {t}s)"));
    }
    if let Some(l) = &c.lock {
        s.push_str(&format!("  (lock {l})"));
    }
    s
}

fn show(path: &Path, cwd: &Path) -> anyhow::Result<()> {
    let dir = path.parent().unwrap_or(path).to_path_buf();
    let row = |k: &str, v: &str| println!("{} {v}", paint(Tone::Info, &format!("{k:<11}")));
    row("file", &path.display().to_string());
    let m = match Manifest::load(path) {
        Ok(m) => m,
        Err(e) => {
            println!("{} {e}", paint(Tone::Bad, "invalid:"));
            return Ok(());
        }
    };
    row("name", &m.name);
    if let Some(l) = &m.language {
        row("language", l);
    }
    if let Some(d) = &m.description {
        row("description", d);
    }
    if let Some(b) = &m.build {
        row("build", &cmd_text(b));
        for (k, v) in &b.env {
            row("  env", &format!("{k}={v}"));
        }
    }
    row("run", &cmd_text(&m.run));
    for (k, v) in &m.run.env {
        row("  env", &format!("{k}={v}"));
    }
    if !m.watch.include.is_empty() {
        row("watch", &m.watch.include.join(" "));
    }
    if !m.watch.exclude.is_empty() {
        row("unwatched", &m.watch.exclude.join(" "));
    }
    row("solves", &solves_text(&m));

    // How the project in effect here finds it.
    let Ok(project) = Project::locate(cwd) else { return Ok(()) };
    let state = adv_core::state::State::load(&project.state_path()).unwrap_or_default();
    let reg = Registry::discover(&project.root, &project.discovery_roots(&state));
    let same = |a: &Path| match (std::fs::canonicalize(a), std::fs::canonicalize(&dir)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    };
    let found = reg.solutions.values().find(|s| same(&s.dir));
    let origin = project.origin("solution_roots").map_or("default", |l| l.name());
    let root = project.solution_roots().into_iter().find(|r| {
        std::fs::canonicalize(r).ok().zip(std::fs::canonicalize(&dir).ok()).is_some_and(|(r, d)| d.starts_with(r))
    });
    let how = match (&found, root) {
        (Some(s), Some(r)) => format!("{} (under the solution directory {} [{origin}])", s.id.0, r.display()),
        (Some(s), None) => format!("{} (remembered)", s.id.0),
        (None, _) => {
            let err = reg.errors.iter().find(|(p, _)| same(p.parent().unwrap_or(p)) || same(p)).map(|(_, e)| e.clone());
            match err {
                Some(e) => paint(Tone::Bad, &format!("not loaded: {e}")),
                None => paint(Tone::Warn, &format!("not discovered here (run `adv add {}`)", dir.display())),
            }
        }
    };
    row("discovered", &how);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_manifest() {
        let tmp = tempfile::tempdir().unwrap();
        let sol = tmp.path().join("sol");
        std::fs::create_dir_all(sol.join("src")).unwrap();
        std::fs::write(sol.join(MANIFEST_FILE), "").unwrap();
        assert_eq!(
            manifest_path(None, &sol.join("src")).unwrap(),
            sol.join("src").parent().unwrap().join(MANIFEST_FILE)
        );
        assert_eq!(manifest_path(Some(Path::new("sol")), tmp.path()).unwrap(), sol.join(MANIFEST_FILE));
        assert_eq!(manifest_path(Some(&sol.join(MANIFEST_FILE)), tmp.path()).unwrap(), sol.join(MANIFEST_FILE));
        assert!(manifest_path(Some(Path::new("nope")), tmp.path()).is_err());
    }
}
