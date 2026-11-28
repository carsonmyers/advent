//! `adv config`: show which configuration is in use; `adv config add-dir [DIR]` /
//! `adv config remove-dir DIR` edit its solution directories.
//!
//! Outside a local project (a folder with `.adv/`) this is the per-user configuration in the
//! platform's config directory ([`adv_core::config::user_dirs`]).

use super::init::ask_contact;
use super::interactive;
use super::style::{Tone, paint};
use adv_core::Project;
use adv_core::config::ProjectKind;
use adv_core::scaffold::list_templates;
use clap::Subcommand;
use std::path::PathBuf;

#[derive(Debug, Subcommand)]
pub enum ConfigAction {
    /// Add a directory searched for solutions (default: the current directory).
    AddDir { dir: Option<PathBuf> },
    /// Stop searching a directory for solutions (nothing is deleted).
    RemoveDir { dir: PathBuf },
}

pub fn run(action: Option<ConfigAction>) -> anyhow::Result<()> {
    let cwd = std::env::current_dir()?;
    let mut project = Project::locate(&cwd)?;
    let abs = |d: PathBuf| if d.is_absolute() { d } else { cwd.join(d) };
    match action {
        None => show(&project),
        Some(ConfigAction::AddDir { dir }) => {
            let dir = abs(dir.unwrap_or_else(|| cwd.clone()));
            let first_time = !project.config_path().exists();
            if !project.add_solution_root(&dir) {
                println!("{} {} is already a solution directory", paint(Tone::Dim, "note:"), dir.display());
                return Ok(());
            }
            if !dir.exists() {
                std::fs::create_dir_all(&dir)?;
                println!("{} {}", paint(Tone::Good, "created"), dir.display());
            }
            if first_time && matches!(project.kind, ProjectKind::User { .. }) && interactive() {
                ask_contact(&mut project);
            }
            project.save_config()?;
            println!("{} {} (in {})", paint(Tone::Good, "added"), dir.display(), project.config_path().display());
            Ok(())
        }
        Some(ConfigAction::RemoveDir { dir }) => {
            let dir = abs(dir);
            if !project.remove_solution_root(&dir) {
                anyhow::bail!("{} is not a solution directory (see `adv config`)", dir.display());
            }
            project.save_config()?;
            println!("{} {}", paint(Tone::Good, "removed"), dir.display());
            Ok(())
        }
    }
}

fn show(project: &Project) -> anyhow::Result<()> {
    let kind = match project.kind {
        ProjectKind::Local => "local project",
        ProjectKind::User { .. } => "per-user",
    };
    let config = project.config_path();
    let missing = if config.exists() { "" } else { " (not created yet; defaults apply)" };
    println!("config     {} [{kind}]{missing}", config.display());
    println!("data       {}", project.root.display());
    let templates = list_templates(project);
    println!("templates  {} ({} found)", project.templates_dir().display(), templates.len());
    let roots = project.solution_roots();
    if roots.is_empty() {
        println!("solutions  {}", paint(Tone::Warn, "none configured: run `adv config add-dir <DIR>`"));
    } else {
        println!("solutions");
        for r in roots {
            let note = if r.is_dir() { String::new() } else { paint(Tone::Warn, " (missing)") };
            println!("  {}{note}", r.display());
        }
    }
    let state = adv_core::state::State::load(&project.state_path()).unwrap_or_default();
    if !state.known_solutions.is_empty() {
        println!("remembered ({} created or added with `adv add`)", state.known_solutions.len());
        for k in &state.known_solutions {
            let note = if k.is_dir() { String::new() } else { paint(Tone::Warn, " (missing)") };
            println!("  {}{note}", k.display());
        }
    }
    if let Some(parent) = project.new_solution_parent(&state) {
        println!("new in     {}", parent.display());
    }
    Ok(())
}
