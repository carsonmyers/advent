//! `adv config`: show the configuration with the level each value comes from, and edit one
//! level (`--local`, `--user`, `--system`; default: local inside a local project, else user).
//!
//! The levels merge per key, most specific first: local (`.adv/config.toml`) > user (the
//! per-user config dir, [`adv_core::config::user_dirs`]) > system
//! ([`adv_core::config::system_config_dir`]) > built-in defaults.

use super::init::ask_contact;
use super::interactive;
use super::style::{Tone, paint};
use adv_core::Project;
use adv_core::config::{CONFIG_KEYS, ConfigLevel, ProjectKind, config_key, display_value};
use adv_core::scaffold::list_templates;
use clap::{Args, Subcommand};
use std::path::{Path, PathBuf};

/// Which level to read or write.
#[derive(Debug, Clone, Copy, Default, Args)]
#[group(multiple = false)]
pub struct LevelArgs {
    /// The local project's `.adv/config.toml`.
    #[arg(long)]
    local: bool,
    /// The per-user configuration.
    #[arg(long)]
    user: bool,
    /// The machine-wide configuration (may need administrator/root rights to write).
    #[arg(long, alias = "global")]
    system: bool,
}

impl LevelArgs {
    fn chosen(self) -> Option<ConfigLevel> {
        match (self.local, self.user, self.system) {
            (true, _, _) => Some(ConfigLevel::Local),
            (_, true, _) => Some(ConfigLevel::User),
            (_, _, true) => Some(ConfigLevel::System),
            _ => None,
        }
    }
    fn or_default(self, project: &Project) -> ConfigLevel {
        self.chosen().unwrap_or_else(|| project.default_level())
    }
}

#[derive(Debug, Subcommand)]
pub enum ConfigAction {
    /// Show every level's file and every value with the level it comes from (the default).
    Show,
    /// List the configuration keys.
    Keys,
    /// Print a value: the one in effect, or the one set at the given level.
    Get {
        key: String,
        /// Also print the level the value comes from.
        #[arg(long)]
        show_origin: bool,
        #[command(flatten)]
        level: LevelArgs,
    },
    /// Set a value at a level (creating its file if needed).
    Set {
        key: String,
        /// Lists take a TOML array (`["a", "b"]`) or a single entry.
        value: String,
        #[command(flatten)]
        level: LevelArgs,
    },
    /// Remove a value from a level, so a less specific level (or the default) applies.
    Unset {
        key: String,
        #[command(flatten)]
        level: LevelArgs,
    },
    /// Add a directory searched for solutions (default: the current directory).
    AddDir {
        dir: Option<PathBuf>,
        #[command(flatten)]
        level: LevelArgs,
    },
    /// Stop searching a directory for solutions and forget remembered solutions in it (nothing
    /// is deleted). Without a level flag, every level that lists it is changed.
    RemoveDir {
        dir: PathBuf,
        #[command(flatten)]
        level: LevelArgs,
    },
    /// Print the file of a level (without a level flag: every level).
    Path {
        #[command(flatten)]
        level: LevelArgs,
    },
    /// Create a level's file with every key listed (commented out), if it does not exist.
    Init {
        #[command(flatten)]
        level: LevelArgs,
    },
    /// Open a level's file in $VISUAL / $EDITOR (else the default app), creating it if needed.
    Edit {
        #[command(flatten)]
        level: LevelArgs,
    },
}

pub fn run(action: Option<ConfigAction>) -> anyhow::Result<()> {
    let cwd = std::env::current_dir()?;
    let mut project = Project::locate(&cwd)?;
    let abs = |d: PathBuf| if d.is_absolute() { d } else { cwd.join(d) };
    match action.unwrap_or(ConfigAction::Show) {
        ConfigAction::Show => show(&project),
        ConfigAction::Keys => {
            for k in CONFIG_KEYS {
                println!("{:<18} {:<14} {}", k.key, k.kind.describe(), paint(Tone::Dim, k.doc));
            }
            Ok(())
        }
        ConfigAction::Get { key, show_origin, level } => get(&project, &key, show_origin, level.chosen()),
        ConfigAction::Set { key, value, level } => {
            let level = level.or_default(&project);
            project.set_value(level, &key, &value)?;
            let spec = config_key(&key).expect("set_value checked the key");
            let shown = project
                .layer(level)
                .and_then(|l| adv_core::tomledit::lookup(&l.table, spec.key))
                .map(display_value)
                .unwrap_or_default();
            println!(
                "{} {} = {shown} [{level}] in {}",
                paint(Tone::Good, "set"),
                spec.key,
                level_path(&project, level)
            );
            shadow_note(&project, spec.key, level);
            Ok(())
        }
        ConfigAction::Unset { key, level } => {
            let level = level.or_default(&project);
            if project.unset_value(level, &key)? {
                println!("{} {key} [{level}]", paint(Tone::Good, "unset"));
                match (project.origin(key.trim()), project.value(key.trim())) {
                    (Some(o), Some(v)) => println!("  now {} [{o}]", display_value(&v)),
                    (None, Some(v)) => println!("  now {} [default]", display_value(&v)),
                    _ => {}
                }
            } else {
                println!("{} {key} is not set at the {level} level", paint(Tone::Dim, "note:"));
            }
            Ok(())
        }
        ConfigAction::AddDir { dir, level } => {
            let level = level.or_default(&project);
            let dir = abs(dir.unwrap_or_else(|| cwd.clone()));
            let first_time = !project.layer(level).is_some_and(|l| l.exists);
            if !project.add_solution_root(&dir, level)? {
                println!("{} {} is already a solution directory [{level}]", paint(Tone::Dim, "note:"), dir.display());
                return Ok(());
            }
            if !dir.exists() {
                std::fs::create_dir_all(&dir)?;
                println!("{} {}", paint(Tone::Good, "created"), dir.display());
            }
            println!("{} {} [{level}] in {}", paint(Tone::Good, "added"), dir.display(), level_path(&project, level));
            shadow_note(&project, "solution_roots", level);
            if first_time && level == ConfigLevel::User && project.origin("aoc.user_agent").is_none() && interactive() {
                ask_contact(&mut project, ConfigLevel::User)?;
            }
            Ok(())
        }
        ConfigAction::RemoveDir { dir, level } => remove_dir(&mut project, &dir, &abs(dir.clone()), level.chosen()),
        ConfigAction::Path { level } => {
            match level.chosen() {
                Some(l) => println!("{}", require_path(&project, l)?.display()),
                None => {
                    for l in project.layers.iter().rev() {
                        println!("{:<7} {}", l.level.name(), l.path.display());
                    }
                }
            }
            Ok(())
        }
        ConfigAction::Init { level } => {
            let level = level.or_default(&project);
            let path = require_path(&project, level)?;
            if project.create_level_file(level)? {
                println!("{} {} [{level}]", paint(Tone::Good, "created"), path.display());
            } else {
                println!("{} {} already exists", paint(Tone::Dim, "note:"), path.display());
            }
            Ok(())
        }
        ConfigAction::Edit { level } => {
            let level = level.or_default(&project);
            let path = require_path(&project, level)?;
            if project.create_level_file(level)? {
                println!("{} {} [{level}]", paint(Tone::Good, "created"), path.display());
            }
            super::editor::open_for_editing(&path)?;
            // Report a broken edit right away.
            if let Err(e) = Project::locate(&cwd) {
                eprintln!("{} the configuration no longer loads: {e}", paint(Tone::Bad, "warning:"));
            }
            Ok(())
        }
    }
}

fn require_path(project: &Project, level: ConfigLevel) -> anyhow::Result<PathBuf> {
    project.level_path(level).ok_or_else(|| match level {
        ConfigLevel::Local => anyhow::anyhow!("there is no local project here (run `adv init` first)"),
        _ => anyhow::anyhow!("the {level} configuration level is not available"),
    })
}

fn level_path(project: &Project, level: ConfigLevel) -> String {
    project.level_path(level).map(|p| p.display().to_string()).unwrap_or_default()
}

/// Warn when `key` set at `level` is overridden by a more specific level here.
fn shadow_note(project: &Project, key: &str, level: ConfigLevel) {
    if let Some(o) = project.origin(key)
        && o > level
    {
        println!(
            "{} the {o} level also sets {key}, so its value applies here (see `adv config get {key} --show-origin`)",
            paint(Tone::Warn, "note:")
        );
    }
}

fn get(project: &Project, key: &str, show_origin: bool, level: Option<ConfigLevel>) -> anyhow::Result<()> {
    let key = key.trim();
    let (value, origin) = match level {
        Some(l) => {
            let layer = project.layer(l).ok_or_else(|| anyhow::anyhow!("the {l} level does not apply here"))?;
            (adv_core::tomledit::lookup(&layer.table, key).cloned(), Some(l))
        }
        None => {
            if config_key(key).is_none() {
                anyhow::bail!("unknown key {key:?} (see `adv config keys`)");
            }
            (project.value(key), project.origin(key))
        }
    };
    let Some(value) = value else {
        return Err(super::Exit(1).into());
    };
    let text = match &value {
        toml::Value::String(s) => s.clone(),
        v => display_value(v),
    };
    if show_origin {
        println!("{}\t{text}", origin.map_or("default", ConfigLevel::name));
    } else {
        println!("{text}");
    }
    Ok(())
}

fn remove_dir(project: &mut Project, given: &Path, dir: &Path, level: Option<ConfigLevel>) -> anyhow::Result<()> {
    let levels = project.remove_solution_root(given, level)?;
    for l in &levels {
        println!("{} solution directory {} [{l}]", paint(Tone::Good, "removed"), dir.display());
    }
    // Remembered solutions (`adv add`, created ones) at or below the directory.
    let mut forgot = Vec::new();
    if level.is_none() {
        let path = project.state_path();
        let mut state = adv_core::state::State::load(&path)?;
        let gone: Vec<PathBuf> = state.known_solutions.iter().filter(|k| same_or_below(k, dir)).cloned().collect();
        for k in &gone {
            state.forget_solution(k);
        }
        if !gone.is_empty() {
            state.save(&path)?;
        }
        forgot = gone;
    }
    for k in &forgot {
        println!("{} remembered solution {}", paint(Tone::Good, "forgot"), k.display());
    }
    if levels.is_empty() && forgot.is_empty() {
        let at = level.map(|l| format!(" at the {l} level")).unwrap_or_default();
        anyhow::bail!(
            "{} is neither a solution directory{at} nor a remembered solution (see `adv config`)",
            dir.display()
        );
    }
    if !levels.is_empty() && project.solution_roots().iter().any(|r| same_or_below(r, dir) && same_or_below(dir, r)) {
        println!("{} it is still in effect from another level (see `adv config`)", paint(Tone::Warn, "note:"));
    }
    Ok(())
}

/// `path` is `base` or below it (lexically, case-insensitive on Windows).
fn same_or_below(path: &Path, base: &Path) -> bool {
    let norm = |p: &Path| {
        let s = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().replace('\\', "/");
        let s = s.trim_end_matches('/').to_string();
        if cfg!(windows) { s.to_lowercase() } else { s }
    };
    let (p, b) = (norm(path), norm(base));
    p == b || p.starts_with(&format!("{b}/"))
}

fn show(project: &Project) -> anyhow::Result<()> {
    let kind = match project.kind {
        ProjectKind::Local => "local project",
        ProjectKind::User { .. } => "no local project (per-user)",
    };
    println!("{}  {kind}, data in {}", paint(Tone::Info, "project"), project.root.display());
    println!("{}  (most specific first)", paint(Tone::Info, "levels"));
    for l in project.layers.iter().rev() {
        let status = if !l.exists {
            paint(Tone::Dim, " (no file; `adv config init`)")
        } else if !project.level_writable(l.level) {
            paint(Tone::Dim, " (read-only)")
        } else {
            String::new()
        };
        println!("  {:<7} {}{status}", l.level.name(), l.path.display());
    }
    if project.level_path(ConfigLevel::Local).is_none() {
        println!("  {:<7} {}", "local", paint(Tone::Dim, "(not in a local project; `adv init` creates one)"));
    }

    println!("{}", paint(Tone::Info, "settings"));
    let width = CONFIG_KEYS.iter().map(|k| k.key.len()).max().unwrap_or(0);
    for spec in CONFIG_KEYS {
        let value = project.value(spec.key).map(|v| display_value(&v)).unwrap_or_else(|| "(unset)".into());
        let origin = project.origin(spec.key).map_or("default", ConfigLevel::name);
        println!("  {:<width$}  {value}  {}", spec.key, paint(Tone::Dim, &format!("[{origin}]")));
    }
    for l in &project.layers {
        for k in &l.unknown_keys {
            println!(
                "{} unknown key `{k}` in the {} level is ignored (`adv config unset {k} --{}`)",
                paint(Tone::Warn, "note:"),
                l.level,
                l.level
            );
        }
    }

    let templates = list_templates(project);
    println!("{} {} ({} found)", paint(Tone::Info, "templates"), project.templates_dir().display(), templates.len());
    let roots = project.solution_roots();
    let in_effect = project.origin("solution_roots");
    let origin = in_effect.map_or("default", ConfigLevel::name);
    if roots.is_empty() {
        println!(
            "{} {}",
            paint(Tone::Info, "solutions"),
            paint(Tone::Warn, "none configured: run `adv config add-dir <DIR>`")
        );
    } else {
        println!("{} [{origin}]", paint(Tone::Info, "solutions"));
        for r in roots {
            let note = if r.is_dir() { String::new() } else { paint(Tone::Warn, " (missing)") };
            println!("  {}{note}", r.display());
        }
    }
    for (level, _, resolved) in project.solution_roots_by_level() {
        if Some(level) != in_effect {
            println!(
                "  {} {} [{level}]",
                paint(Tone::Dim, "overridden:"),
                paint(Tone::Dim, &resolved.display().to_string())
            );
        }
    }
    let state = adv_core::state::State::load(&project.state_path()).unwrap_or_default();
    if !state.known_solutions.is_empty() {
        println!(
            "{} ({}, created or added with `adv add`; `adv config remove-dir` forgets one)",
            paint(Tone::Info, "remembered"),
            state.known_solutions.len()
        );
        for k in &state.known_solutions {
            let note = if k.is_dir() { String::new() } else { paint(Tone::Warn, " (missing)") };
            println!("  {}{note}", k.display());
        }
    }
    if let Some(parent) = project.new_solution_parent(&state) {
        println!("{} {}", paint(Tone::Info, "new in"), parent.display());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn below() {
        assert!(same_or_below(Path::new("/a/b/c"), Path::new("/a/b")));
        assert!(same_or_below(Path::new("/a/b/"), Path::new("/a/b")));
        assert!(!same_or_below(Path::new("/a/bc"), Path::new("/a/b")));
    }
}
