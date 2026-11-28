//! Project discovery and configuration. **Types are contract; functions are WP 1a.**
//!
//! [`Project::locate`] picks the project the front ends use:
//! 1. a **local** project: the nearest ancestor directory containing `.adv/` (its config is
//!    `.adv/config.toml`, relative paths are relative to that directory);
//! 2. otherwise the **user** project: the config is `config.toml` in the per-user config dir and
//!    the root is the per-user data dir, which also holds the installed `sdk/`, `crates/`, `lib/`
//!    and `templates/` (`cargo xtask install`). See [`user_dirs`].
//!
//! In the user project `solution_roots` are usually absolute (`~/` is expanded). Solutions are
//! discovered under every solution root and in every directory remembered in the state
//! (`State::known_solutions`: created or added by the user). New solutions go to
//! `<parent>/<name>`, where the parent defaults to the one used last, else
//! [`Project::default_solution_parent`].
//!
//! Layout under the root (both kinds):
//! ```text
//! .adv/config.toml   ProjectConfig (committed)
//! .adv/state.toml    crate::state::State (gitignored)
//! .adv/cache/<event>/<set>/<puzzle:02>/   provider cache (gitignored)
//! .adv/puzzles/<event>/<set>/<puzzle:02>/samples.toml   user sample overrides (gitignored)
//! .adv/target/       shared CARGO_TARGET_DIR for Rust solutions
//! ```

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const ADV_DIR: &str = ".adv";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectConfig {
    /// Directories searched for `adv.toml`: absolute, `~/...`, or relative to the root. Default
    /// `["solutions"]` (a local project) or none (the per-user config).
    pub solution_roots: Vec<String>,
    /// Template directory (absolute, `~/...`, or relative to the root). Default `"templates"`.
    pub templates_dir: String,
    /// Where new solutions are created by default (absolute, `~/...`, or relative to the root).
    /// Unset: the first solution root. The new-solution dialog remembers the folder used last,
    /// which takes precedence.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_solution_dir: Option<String>,
    /// Verbosity used for sample runs (default 2) and real runs (default 1).
    pub sample_verbosity: u8,
    pub real_verbosity: u8,
    pub aoc: AocConfig,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AocConfig {
    /// Sent as User-Agent. AoC asks automated tools to include contact info; `adv init` prompts
    /// for it. Default: `"adv (+https://github.com/; contact not configured)"`.
    pub user_agent: String,
    /// Minimum seconds between HTTP requests to adventofcode.com. Default 3.
    pub throttle_secs: f64,
    /// Base URL (overridable for tests). Default `https://adventofcode.com`.
    pub base_url: String,
}

impl Default for ProjectConfig {
    fn default() -> Self {
        Self {
            solution_roots: vec!["solutions".into()],
            templates_dir: "templates".into(),
            new_solution_dir: None,
            sample_verbosity: 2,
            real_verbosity: 1,
            aoc: AocConfig::default(),
        }
    }
}

impl ProjectConfig {
    /// Defaults of the per-user config: no solution directories yet.
    pub fn user_default() -> Self {
        Self { solution_roots: Vec::new(), ..Self::default() }
    }
}

impl Default for AocConfig {
    fn default() -> Self {
        Self {
            user_agent: "adv (+https://github.com/; contact not configured)".into(),
            throttle_secs: 3.0,
            base_url: "https://adventofcode.com".into(),
        }
    }
}

/// An opened project.
#[derive(Debug, Clone)]
pub struct Project {
    pub root: PathBuf,
    pub config: ProjectConfig,
    pub kind: ProjectKind,
}

/// Where a project's configuration comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectKind {
    /// A directory with `.adv/`; the config is `<root>/.adv/config.toml`.
    Local,
    /// The per-user project; the config is this file (in the per-user config dir).
    User { config_file: PathBuf },
}

/// The per-user directories: `(config dir, data dir)`.
///
/// | platform | config | data |
/// |---|---|---|
/// | Windows | `%APPDATA%/adv/config` | `%APPDATA%/adv/data` |
/// | Linux | `$XDG_CONFIG_HOME/adv` (`~/.config/adv`) | `$XDG_DATA_HOME/adv` (`~/.local/share/adv`) |
/// | macOS | `~/Library/Application Support/adv` | same |
///
/// `ADV_CONFIG_DIR` and `ADV_DATA_DIR` override them (tests, portable setups).
pub fn user_dirs() -> Result<(PathBuf, PathBuf), ProjectError> {
    let env = |k: &str| std::env::var_os(k).filter(|v| !v.is_empty()).map(PathBuf::from);
    let dirs = directories::ProjectDirs::from("", "", "adv");
    let config = env("ADV_CONFIG_DIR").or_else(|| dirs.as_ref().map(|d| d.config_dir().to_path_buf()));
    let data = env("ADV_DATA_DIR").or_else(|| dirs.as_ref().map(|d| d.data_dir().to_path_buf()));
    match (config, data) {
        (Some(c), Some(d)) => Ok((crate::util::absolute(&c), crate::util::absolute(&d))),
        _ => Err(ProjectError::Config("cannot determine the per-user config/data directories".into())),
    }
}

/// `~` or `~/x` (also `~\x` on Windows) → the home directory or a path under it; other paths
/// unchanged.
pub fn expand_home(path: &str) -> PathBuf {
    let rest = match path.strip_prefix('~') {
        Some("") => Some(""),
        Some(r) if r.starts_with('/') || r.starts_with(std::path::MAIN_SEPARATOR) => Some(&r[1..]),
        _ => None,
    };
    match (rest, directories::BaseDirs::new()) {
        (Some(rest), Some(b)) => b.home_dir().join(rest),
        _ => PathBuf::from(path),
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("no adv project found at or above {0} (run `adv init`)")]
    NotFound(PathBuf),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("config: {0}")]
    Config(String),
}

impl Project {
    /// Walk up from `start` to the nearest dir containing `.adv/`; load config (missing file =
    /// defaults). **WP 1a.**
    ///
    /// The returned `root` is absolute and lexically normalized (symlinks are not resolved).
    pub fn find(start: &Path) -> Result<Self, ProjectError> {
        let start = crate::util::absolute(start);
        for dir in start.ancestors() {
            if dir.join(ADV_DIR).is_dir() {
                return Self::open(dir);
            }
        }
        Err(ProjectError::NotFound(start))
    }

    /// The project for a front end started in `start`: the local project at or above it, else
    /// the per-user project ([`Project::user`]).
    pub fn locate(start: &Path) -> Result<Self, ProjectError> {
        match Self::find(start) {
            Err(ProjectError::NotFound(_)) => Self::user(),
            other => other,
        }
    }

    /// The per-user project. A missing config file means [`ProjectConfig::user_default`]
    /// (nothing is written until [`save_config`](Self::save_config)).
    pub fn user() -> Result<Self, ProjectError> {
        let (config_dir, data_dir) = user_dirs()?;
        Self::user_at(&config_dir.join(CONFIG_FILE), &data_dir)
    }

    /// The per-user project with an explicit config file and data dir.
    pub fn user_at(config_file: &Path, data_dir: &Path) -> Result<Self, ProjectError> {
        let config_file = crate::util::absolute(config_file);
        let config = if config_file.exists() { load_config(&config_file)? } else { ProjectConfig::user_default() };
        Ok(Self { root: crate::util::absolute(data_dir), config, kind: ProjectKind::User { config_file } })
    }

    /// Open the project rooted exactly at `root` (which must contain `.adv/`).
    pub fn open(root: &Path) -> Result<Self, ProjectError> {
        let root = crate::util::absolute(root);
        if !root.join(ADV_DIR).is_dir() {
            return Err(ProjectError::NotFound(root));
        }
        let config = load_config(&root.join(ADV_DIR).join(CONFIG_FILE))?;
        Ok(Self { root, config, kind: ProjectKind::Local })
    }

    /// Create `.adv/` and a default `config.toml` in `dir` (idempotent). **WP 1a.**
    ///
    /// `config` is written only when no `config.toml` exists yet; an existing file is kept and
    /// loaded. A `.adv/.gitignore` that ignores everything except `config.toml` is also created
    /// when missing (the cache holds non-redistributable puzzle inputs).
    pub fn init(dir: &Path, config: ProjectConfig) -> Result<Self, ProjectError> {
        let root = crate::util::absolute(dir);
        let adv = root.join(ADV_DIR);
        std::fs::create_dir_all(&adv)?;
        let ignore = adv.join(".gitignore");
        if !ignore.exists() {
            std::fs::write(&ignore, "*\n!.gitignore\n!config.toml\n")?;
        }
        let cfg_path = adv.join(CONFIG_FILE);
        if cfg_path.exists() {
            return Self::open(&root);
        }
        let project = Self { root, config, kind: ProjectKind::Local };
        project.save_config()?;
        Ok(project)
    }

    /// `.adv/config.toml` (local) or the per-user config file.
    pub fn config_path(&self) -> PathBuf {
        match &self.kind {
            ProjectKind::Local => self.adv_dir().join(CONFIG_FILE),
            ProjectKind::User { config_file } => config_file.clone(),
        }
    }

    /// A configured path: `~/` expanded, relative ones resolved against the root.
    pub fn resolve(&self, path: &str) -> PathBuf {
        let p = expand_home(path);
        crate::util::absolute(&if p.is_absolute() { p } else { self.root.join(p) })
    }

    /// Absolute templates directory.
    pub fn templates_dir(&self) -> PathBuf {
        self.resolve(&self.config.templates_dir)
    }

    /// The configured default parent folder for new solutions: `new_solution_dir`, else the
    /// first solution root (`None` when there is neither).
    pub fn default_solution_parent(&self) -> Option<PathBuf> {
        match &self.config.new_solution_dir {
            Some(d) if !d.trim().is_empty() => Some(self.resolve(d)),
            _ => self.solution_roots().into_iter().next(),
        }
    }

    /// The parent folder the next new solution defaults to: the one used last (if it still
    /// exists), else [`default_solution_parent`](Self::default_solution_parent).
    pub fn new_solution_parent(&self, state: &crate::state::State) -> Option<PathBuf> {
        state.last_solution_parent.clone().filter(|p| p.is_dir()).or_else(|| self.default_solution_parent())
    }

    /// Everything discovery walks: the solution roots, then the remembered solution directories
    /// (missing ones are skipped by discovery).
    pub fn discovery_roots(&self, state: &crate::state::State) -> Vec<PathBuf> {
        let mut roots = self.solution_roots();
        for k in &state.known_solutions {
            if !roots.iter().any(|r| crate::util::starts_with(k, r)) {
                roots.push(k.clone());
            }
        }
        roots
    }

    pub fn adv_dir(&self) -> PathBuf {
        self.root.join(ADV_DIR)
    }
    pub fn state_path(&self) -> PathBuf {
        self.adv_dir().join("state.toml")
    }
    pub fn cache_dir(&self) -> PathBuf {
        self.adv_dir().join("cache")
    }
    pub fn puzzles_dir(&self) -> PathBuf {
        self.adv_dir().join("puzzles")
    }
    /// `.adv/<kind>/<event>/<set>/<puzzle:02>`
    pub fn puzzle_dir(&self, base: &Path, id: &crate::PuzzleId) -> PathBuf {
        base.join(id.event.as_str()).join(id.set.to_string()).join(format!("{:02}", id.puzzle))
    }
    pub fn solution_roots(&self) -> Vec<PathBuf> {
        self.config.solution_roots.iter().map(|r| self.resolve(r)).collect()
    }

    /// Add `dir` to `solution_roots` (stored absolute with `/` separators) unless it already is
    /// one. Returns whether it was added; call [`save_config`](Self::save_config) to keep it.
    pub fn add_solution_root(&mut self, dir: &Path) -> bool {
        let dir = crate::util::absolute(dir);
        if self.solution_roots().iter().any(|r| same_path(r, &dir)) {
            return false;
        }
        self.config.solution_roots.push(crate::manifest::path_to_slash(&dir));
        true
    }

    /// Remove every `solution_roots` entry that resolves to `dir`. Returns whether one was removed.
    pub fn remove_solution_root(&mut self, dir: &Path) -> bool {
        let dir = crate::util::absolute(dir);
        let before = self.config.solution_roots.len();
        let keep: Vec<String> =
            self.config.solution_roots.iter().filter(|r| !same_path(&self.resolve(r), &dir)).cloned().collect();
        self.config.solution_roots = keep;
        self.config.solution_roots.len() != before
    }

    /// Save `config` to [`config_path`](Self::config_path), creating its directory. **WP 1a.**
    pub fn save_config(&self) -> Result<(), ProjectError> {
        let text = toml::to_string_pretty(&self.config).map_err(|e| ProjectError::Config(e.to_string()))?;
        let path = self.config_path();
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        crate::util::atomic_write(&path, text.as_bytes())?;
        Ok(())
    }
}

pub const CONFIG_FILE: &str = "config.toml";

use crate::util::same_path;

fn load_config(path: &Path) -> Result<ProjectConfig, ProjectError> {
    match std::fs::read_to_string(path) {
        Ok(text) => toml::from_str(&text).map_err(|e| ProjectError::Config(format!("{}: {e}", path.display()))),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(ProjectConfig::default()),
        Err(e) => Err(e.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_project_roots_and_scaffold_base() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = tmp.path().join("cfg").join(CONFIG_FILE);
        let data = tmp.path().join("data");
        let mut p = Project::user_at(&cfg, &data).unwrap();
        assert_eq!(p.config, ProjectConfig::user_default());
        assert_eq!(p.config_path(), crate::util::absolute(&cfg));
        assert_eq!(p.templates_dir(), crate::util::absolute(&data.join("templates")));
        assert_eq!(p.adv_dir(), crate::util::absolute(&data.join(ADV_DIR)));
        assert!(p.default_solution_parent().is_none());

        let a = tmp.path().join("aoc");
        assert!(p.add_solution_root(&a));
        assert!(!p.add_solution_root(&a.join(".")), "already present");
        assert!(p.add_solution_root(&tmp.path().join("ec")));
        p.save_config().unwrap();
        let p2 = Project::user_at(&cfg, &data).unwrap();
        assert_eq!(p2.solution_roots(), vec![crate::util::absolute(&a), crate::util::absolute(&tmp.path().join("ec"))]);
        assert_eq!(p2.default_solution_parent(), Some(crate::util::absolute(&a)));

        // The parent used last wins while it exists; remembered solutions outside the roots are
        // discovered too.
        let mut st = crate::state::State::default();
        let elsewhere = tmp.path().join("elsewhere");
        std::fs::create_dir_all(elsewhere.join("x")).unwrap();
        st.record_scaffold("rust", &elsewhere.join("x"));
        assert_eq!(st.last_template.as_deref(), Some("rust"));
        assert_eq!(p2.new_solution_parent(&st), Some(crate::util::absolute(&elsewhere)));
        st.remember_solution(&a.join("inside"));
        let roots = p2.discovery_roots(&st);
        assert_eq!(roots.len(), 3, "{roots:?}");
        assert!(roots.contains(&crate::util::absolute(&elsewhere.join("x"))));
        st.last_solution_parent = Some(tmp.path().join("gone"));
        assert_eq!(p2.new_solution_parent(&st), Some(crate::util::absolute(&a)));

        let mut p3 = p2.clone();
        assert!(p3.remove_solution_root(&a));
        assert!(!p3.remove_solution_root(&a));
        assert_eq!(p3.config.solution_roots.len(), 1);
    }

    #[test]
    fn home_expansion() {
        let home = directories::BaseDirs::new().unwrap().home_dir().to_path_buf();
        assert_eq!(expand_home("~"), home);
        assert_eq!(expand_home("~/aoc"), home.join("aoc"));
        assert_eq!(expand_home("~x"), PathBuf::from("~x"));
        assert_eq!(expand_home("a/~/b"), PathBuf::from("a/~/b"));
    }

    #[test]
    fn locate_prefers_local() {
        let tmp = tempfile::tempdir().unwrap();
        Project::init(tmp.path(), ProjectConfig::default()).unwrap();
        let p = Project::locate(&tmp.path().join("x")).unwrap();
        assert_eq!(p.kind, ProjectKind::Local);
        assert_eq!(p.default_solution_parent(), Some(p.root.join("solutions")));
    }

    #[test]
    fn find_walks_up_and_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        let deep = tmp.path().join("a").join("b");
        std::fs::create_dir_all(&deep).unwrap();
        // No `.adv/` inside the temp tree yet (an unrelated ancestor might have one).
        if let Ok(p) = Project::find(&deep) {
            assert!(!crate::util::starts_with(&p.root, &crate::util::absolute(tmp.path())));
        }
        std::fs::create_dir(tmp.path().join(ADV_DIR)).unwrap();
        let p = Project::find(&deep).unwrap();
        assert_eq!(p.config, ProjectConfig::default());
        assert_eq!(p.root, crate::util::absolute(tmp.path()));
        assert_eq!(p.state_path(), p.root.join(".adv").join("state.toml"));
    }

    #[test]
    fn init_is_idempotent_and_save_roundtrips() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = ProjectConfig { solution_roots: vec!["sols".into(), "more".into()], ..Default::default() };
        let mut p = Project::init(tmp.path(), cfg.clone()).unwrap();
        assert_eq!(Project::find(tmp.path()).unwrap().config, cfg);
        // A second init with different config keeps the existing file.
        let again = Project::init(tmp.path(), ProjectConfig::default()).unwrap();
        assert_eq!(again.config, cfg);
        assert!(tmp.path().join(".adv/.gitignore").is_file());
        p.config.aoc.throttle_secs = 5.5;
        p.save_config().unwrap();
        assert_eq!(Project::find(tmp.path()).unwrap().config.aoc.throttle_secs, 5.5);
        assert_eq!(p.solution_roots(), vec![p.root.join("sols"), p.root.join("more")]);
    }

    #[test]
    fn partial_and_bad_config() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::create_dir(tmp.path().join(ADV_DIR)).unwrap();
        std::fs::write(tmp.path().join(".adv/config.toml"), "templates_dir = \"tpl\"\n[aoc]\nthrottle_secs = 9\n")
            .unwrap();
        let p = Project::find(tmp.path()).unwrap();
        assert_eq!(p.config.templates_dir, "tpl");
        assert_eq!(p.config.aoc.throttle_secs, 9.0);
        assert_eq!(p.config.solution_roots, vec!["solutions".to_string()]);
        std::fs::write(tmp.path().join(".adv/config.toml"), "solution_roots = 3").unwrap();
        assert!(matches!(Project::find(tmp.path()), Err(ProjectError::Config(_))));
    }
}
