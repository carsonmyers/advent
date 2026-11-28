//! Project discovery and layered configuration.
//!
//! [`Project::locate`] picks the project the front ends use:
//! 1. a **local** project: the nearest ancestor directory containing `.adv/` (its root holds the
//!    state, cache and puzzle overrides);
//! 2. otherwise the **user** project, rooted at the per-user data dir, which also holds the
//!    installed `sdk/`, `crates/`, `lib/` and `templates/` (`cargo xtask install`). See
//!    [`user_dirs`].
//!
//! ## Configuration levels
//! Like git, the configuration is read from up to three files and merged **per key**; the most
//! specific level that sets a key wins ([`ConfigLevel`]):
//!
//! | level | file | relative paths are relative to |
//! |---|---|---|
//! | local | `<root>/.adv/config.toml` (local projects only) | the project root |
//! | user | `config.toml` in the per-user config dir ([`user_dirs`]) | the per-user data dir |
//! | system | `config.toml` in [`system_config_dir`] | the per-user data dir |
//!
//! Keys no level sets keep their built-in default ([`ProjectConfig::default`] in a local project,
//! [`ProjectConfig::user_default`] otherwise), relative to the project root. Arrays (e.g.
//! `solution_roots`) are replaced as a whole, never concatenated. Every key is described in
//! [`CONFIG_KEYS`]. Edits go to one level's file and keep its comments and layout
//! ([`Project::set_value`], [`Project::add_solution_root`], ...).
//!
//! Solutions are discovered under every solution root and in every directory remembered in the
//! state (`State::known_solutions`: created or added by the user). New solutions go to
//! `<parent>/<name>`, where the parent defaults to the one used last, else
//! [`Project::default_solution_parent`].
//!
//! Layout under the root (both kinds):
//! ```text
//! .adv/config.toml   local configuration level (committed; local projects only)
//! .adv/state.toml    crate::state::State (gitignored)
//! .adv/cache/<event>/<set>/<puzzle:02>/   provider cache (gitignored)
//! .adv/puzzles/<event>/<set>/<puzzle:02>/samples.toml   user sample overrides (gitignored)
//! .adv/target/       shared CARGO_TARGET_DIR for Rust solutions
//! ```

use crate::tomledit::{self, ValueKind};
use crate::util::same_path;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const ADV_DIR: &str = ".adv";
pub const CONFIG_FILE: &str = "config.toml";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectConfig {
    /// Directories searched for `adv.toml`: absolute, `~/...`, or relative to the level's base.
    /// Default `["solutions"]` (a local project) or none (no local project).
    pub solution_roots: Vec<String>,
    /// Template directory (absolute, `~/...`, or relative). Default `"templates"`.
    pub templates_dir: String,
    /// Where new solutions are created by default (absolute, `~/...`, or relative).
    /// Unset: the first solution root. The new-solution dialog remembers the folder used last,
    /// which takes precedence.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub new_solution_dir: Option<String>,
    /// Verbosity used for sample runs (default 2) and real runs (default 1).
    pub sample_verbosity: u8,
    pub real_verbosity: u8,
    pub aoc: AocConfig,
    pub ai: AiConfig,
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

/// The "Find samples" button: an LLM reads the puzzle text and suggests samples.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AiConfig {
    /// argv of the command that answers. The prompt is written to its stdin; it prints the
    /// samples as JSON (or Claude Code's `--output-format json` envelope around them).
    /// `{schema}` in an argument is replaced by the JSON schema of the answer. Default: the
    /// Claude Code CLI with a small model and no tools, using whatever account it is signed in to.
    pub command: Vec<String>,
}

impl Default for AiConfig {
    fn default() -> Self {
        let argv = [
            "claude",
            "-p",
            "--output-format",
            "json",
            "--model",
            "haiku",
            "--tools",
            "",
            "--no-session-persistence",
            "--strict-mcp-config",
            "--json-schema",
            "{schema}",
        ];
        Self { command: argv.iter().map(|s| s.to_string()).collect() }
    }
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
            ai: AiConfig::default(),
        }
    }
}

impl ProjectConfig {
    /// Defaults outside a local project: no solution directories yet.
    pub fn user_default() -> Self {
        Self { solution_roots: Vec::new(), ..Self::default() }
    }

    /// The built-in defaults for a project kind.
    pub fn defaults_for(kind: &ProjectKind) -> Self {
        match kind {
            ProjectKind::Local => Self::default(),
            ProjectKind::User { .. } => Self::user_default(),
        }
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

/// A configuration level, least specific first (so `Local > User > System`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ConfigLevel {
    System,
    User,
    Local,
}

impl ConfigLevel {
    pub const ALL: [ConfigLevel; 3] = [ConfigLevel::System, ConfigLevel::User, ConfigLevel::Local];

    pub fn name(self) -> &'static str {
        match self {
            ConfigLevel::System => "system",
            ConfigLevel::User => "user",
            ConfigLevel::Local => "local",
        }
    }
}

impl std::fmt::Display for ConfigLevel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.name())
    }
}

impl std::str::FromStr for ConfigLevel {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "system" | "global" => Ok(ConfigLevel::System),
            "user" => Ok(ConfigLevel::User),
            "local" => Ok(ConfigLevel::Local),
            other => Err(format!("unknown config level {other:?} (local, user or system)")),
        }
    }
}

/// One configuration key ([`CONFIG_KEYS`]).
#[derive(Debug, Clone, Copy)]
pub struct KeySpec {
    /// Dotted key, as written in the file (`aoc.user_agent`).
    pub key: &'static str,
    pub kind: ValueKind,
    pub doc: &'static str,
    /// Shown in the file template when the key has no default.
    pub example: Option<&'static str>,
}

/// Every configuration key.
pub const CONFIG_KEYS: &[KeySpec] = &[
    KeySpec {
        key: "solution_roots",
        kind: ValueKind::PathList,
        doc: "Directories searched for solutions (folders with an adv.toml).",
        example: None,
    },
    KeySpec {
        key: "templates_dir",
        kind: ValueKind::Path,
        doc: "Directory with the solution templates (`adv new`).",
        example: None,
    },
    KeySpec {
        key: "new_solution_dir",
        kind: ValueKind::Path,
        doc: "Default parent folder for new solutions (unset: the first solution root).",
        example: Some("\"~/advent\""),
    },
    KeySpec {
        key: "sample_verbosity",
        kind: ValueKind::Int,
        doc: "Solution verbosity for sample runs (0-3).",
        example: None,
    },
    KeySpec {
        key: "real_verbosity",
        kind: ValueKind::Int,
        doc: "Solution verbosity for real runs (0-3).",
        example: None,
    },
    KeySpec {
        key: "aoc.user_agent",
        kind: ValueKind::Str,
        doc: "User-Agent sent to adventofcode.com; AoC asks tools to include a contact (email or repo URL).",
        example: None,
    },
    KeySpec {
        key: "aoc.throttle_secs",
        kind: ValueKind::Float,
        doc: "Minimum seconds between requests to adventofcode.com.",
        example: None,
    },
    KeySpec { key: "aoc.base_url", kind: ValueKind::Str, doc: "Base URL of Advent of Code (tests).", example: None },
    KeySpec {
        key: "ai.command",
        kind: ValueKind::StrList,
        doc: "Command behind \"Find samples\": reads the prompt on stdin, prints JSON; `{schema}` becomes the answer's JSON schema. Default: the `claude` CLI (your Claude login).",
        example: None,
    },
];

/// The spec of a configuration key.
pub fn config_key(key: &str) -> Option<&'static KeySpec> {
    CONFIG_KEYS.iter().find(|k| k.key == key.trim())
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

/// The machine-wide configuration directory (the system level):
///
/// | platform | dir |
/// |---|---|
/// | Windows | `%PROGRAMDATA%/adv` (`C:/ProgramData/adv`) |
/// | Linux and other Unix | `/etc/adv` |
/// | macOS | `/Library/Application Support/adv` |
///
/// `ADV_SYSTEM_CONFIG_DIR` overrides it; set but empty, there is no system level (tests).
pub fn system_config_dir() -> Option<PathBuf> {
    if let Some(v) = std::env::var_os("ADV_SYSTEM_CONFIG_DIR") {
        return (!v.is_empty()).then(|| crate::util::absolute(Path::new(&v)));
    }
    if cfg!(windows) {
        let base =
            std::env::var_os("PROGRAMDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
        Some(base.join("adv"))
    } else if cfg!(target_os = "macos") {
        Some(PathBuf::from("/Library/Application Support/adv"))
    } else {
        Some(PathBuf::from("/etc/adv"))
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

/// Where the system and user levels are read from.
#[derive(Debug, Clone, Default)]
pub struct ConfigSources {
    /// The system level's file (`None`: no system level).
    pub system: Option<PathBuf>,
    /// The user level (`None`: no user level).
    pub user: Option<UserSource>,
}

#[derive(Debug, Clone)]
pub struct UserSource {
    pub config_file: PathBuf,
    /// The per-user data dir: the root of the user project, and the base of relative paths in
    /// the user and system levels.
    pub data_dir: PathBuf,
}

impl ConfigSources {
    /// The real locations ([`system_config_dir`], [`user_dirs`]); a level whose location cannot
    /// be determined is left out.
    pub fn detect() -> Self {
        Self {
            system: system_config_dir().map(|d| d.join(CONFIG_FILE)),
            user: user_dirs().ok().map(|(c, d)| UserSource { config_file: c.join(CONFIG_FILE), data_dir: d }),
        }
    }

    /// No system or user level (tests that must not see the machine's configuration).
    pub fn none() -> Self {
        Self::default()
    }
}

/// One configuration level as loaded.
#[derive(Debug, Clone)]
pub struct Layer {
    pub level: ConfigLevel,
    pub path: PathBuf,
    /// Relative paths in this level are relative to this directory.
    pub base: PathBuf,
    pub exists: bool,
    /// The file's contents (empty when it does not exist).
    pub table: toml::Table,
    /// Keys in the file that are not in [`CONFIG_KEYS`] (ignored).
    pub unknown_keys: Vec<String>,
}

/// An opened project.
#[derive(Debug, Clone)]
pub struct Project {
    pub root: PathBuf,
    /// The merged configuration (in-memory changes are not saved; use the editing methods).
    pub config: ProjectConfig,
    pub kind: ProjectKind,
    /// The levels that apply, least specific first.
    pub layers: Vec<Layer>,
    sources: ConfigSources,
}

/// Which kind of project this is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectKind {
    /// A directory with `.adv/`; it has a local level `<root>/.adv/config.toml`.
    Local,
    /// The per-user project; this is its user-level file.
    User { config_file: PathBuf },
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

fn config_err(e: impl std::fmt::Display) -> ProjectError {
    ProjectError::Config(e.to_string())
}

impl Project {
    /// Walk up from `start` to the nearest dir containing `.adv/` and open it.
    ///
    /// The returned `root` is absolute and lexically normalized (symlinks are not resolved).
    pub fn find(start: &Path) -> Result<Self, ProjectError> {
        Self::find_with(start, &ConfigSources::detect())
    }

    /// [`find`](Self::find) with explicit system/user levels.
    pub fn find_with(start: &Path, sources: &ConfigSources) -> Result<Self, ProjectError> {
        let start = crate::util::absolute(start);
        for dir in start.ancestors() {
            if dir.join(ADV_DIR).is_dir() {
                return Self::open_with(dir, sources);
            }
        }
        Err(ProjectError::NotFound(start))
    }

    /// The project for a front end started in `start`: the local project at or above it, else
    /// the per-user project ([`Project::user`]).
    pub fn locate(start: &Path) -> Result<Self, ProjectError> {
        Self::locate_with(start, &ConfigSources::detect())
    }

    /// [`locate`](Self::locate) with explicit system/user levels.
    pub fn locate_with(start: &Path, sources: &ConfigSources) -> Result<Self, ProjectError> {
        match Self::find_with(start, sources) {
            Err(ProjectError::NotFound(_)) => Self::user_with(sources),
            other => other,
        }
    }

    /// The per-user project. Missing files mean defaults (nothing is written until an edit).
    pub fn user() -> Result<Self, ProjectError> {
        let (config_dir, data_dir) = user_dirs()?;
        Self::user_at(&config_dir.join(CONFIG_FILE), &data_dir)
    }

    /// The per-user project with an explicit user-level file and data dir (and the detected
    /// system level).
    pub fn user_at(config_file: &Path, data_dir: &Path) -> Result<Self, ProjectError> {
        let sources = ConfigSources {
            system: ConfigSources::detect().system,
            user: Some(UserSource { config_file: config_file.to_path_buf(), data_dir: data_dir.to_path_buf() }),
        };
        Self::user_with(&sources)
    }

    /// The per-user project for explicit sources (which must have a user level).
    pub fn user_with(sources: &ConfigSources) -> Result<Self, ProjectError> {
        let user = sources
            .user
            .as_ref()
            .ok_or_else(|| ProjectError::Config("cannot determine the per-user config/data directories".into()))?;
        let config_file = crate::util::absolute(&user.config_file);
        Self::assemble(crate::util::absolute(&user.data_dir), ProjectKind::User { config_file }, sources.clone())
    }

    /// Open the project rooted exactly at `root` (which must contain `.adv/`).
    pub fn open(root: &Path) -> Result<Self, ProjectError> {
        Self::open_with(root, &ConfigSources::detect())
    }

    /// [`open`](Self::open) with explicit system/user levels.
    pub fn open_with(root: &Path, sources: &ConfigSources) -> Result<Self, ProjectError> {
        let root = crate::util::absolute(root);
        if !root.join(ADV_DIR).is_dir() {
            return Err(ProjectError::NotFound(root));
        }
        Self::assemble(root, ProjectKind::Local, sources.clone())
    }

    /// Create `.adv/` and its `config.toml` in `dir` (idempotent).
    ///
    /// The new local file sets `solution_roots` and every key of `config` that differs from the
    /// built-in default; the other keys are listed commented out, so values from the user and
    /// system levels keep applying. An existing `config.toml` is kept as it is. A
    /// `.adv/.gitignore` that ignores everything except `config.toml` is created when missing
    /// (the cache holds non-redistributable puzzle inputs).
    pub fn init(dir: &Path, config: ProjectConfig) -> Result<Self, ProjectError> {
        Self::init_with(dir, config, &ConfigSources::detect())
    }

    /// [`init`](Self::init) with explicit system/user levels.
    pub fn init_with(dir: &Path, config: ProjectConfig, sources: &ConfigSources) -> Result<Self, ProjectError> {
        let root = crate::util::absolute(dir);
        let adv = root.join(ADV_DIR);
        std::fs::create_dir_all(&adv)?;
        let ignore = adv.join(".gitignore");
        if !ignore.exists() {
            std::fs::write(&ignore, "*\n!.gitignore\n!config.toml\n")?;
        }
        let cfg_path = adv.join(CONFIG_FILE);
        if !cfg_path.exists() {
            crate::util::atomic_write(&cfg_path, initial_local_config(&config)?.as_bytes())?;
        }
        Self::open_with(&root, sources)
    }

    /// Re-read every level (after an edit, or a change made outside adv).
    pub fn reload(&mut self) -> Result<(), ProjectError> {
        *self = Self::assemble(self.root.clone(), self.kind.clone(), self.sources.clone())?;
        Ok(())
    }

    fn assemble(root: PathBuf, kind: ProjectKind, sources: ConfigSources) -> Result<Self, ProjectError> {
        let user_base =
            sources.user.as_ref().map(|u| crate::util::absolute(&u.data_dir)).unwrap_or_else(|| root.clone());
        let mut layers = Vec::new();
        if let Some(sys) = &sources.system {
            layers.push(read_layer(ConfigLevel::System, sys, &user_base)?);
        }
        match &kind {
            ProjectKind::User { config_file } => layers.push(read_layer(ConfigLevel::User, config_file, &user_base)?),
            ProjectKind::Local => {
                if let Some(u) = &sources.user {
                    layers.push(read_layer(ConfigLevel::User, &u.config_file, &user_base)?);
                }
                layers.push(read_layer(ConfigLevel::Local, &root.join(ADV_DIR).join(CONFIG_FILE), &root)?);
            }
        }
        let config = merge(&kind, &layers)?;
        Ok(Self { root, config, kind, layers, sources })
    }

    /// The project's own file: `.adv/config.toml` (local) or the user-level file.
    pub fn config_path(&self) -> PathBuf {
        match &self.kind {
            ProjectKind::Local => self.adv_dir().join(CONFIG_FILE),
            ProjectKind::User { config_file } => config_file.clone(),
        }
    }

    /// The level edits go to unless another is chosen: local in a local project, else user.
    pub fn default_level(&self) -> ConfigLevel {
        match self.kind {
            ProjectKind::Local => ConfigLevel::Local,
            ProjectKind::User { .. } => ConfigLevel::User,
        }
    }

    /// The levels that exist for this project (local only in a local project), least specific
    /// first.
    pub fn levels(&self) -> Vec<ConfigLevel> {
        self.layers.iter().map(|l| l.level).collect()
    }

    pub fn layer(&self, level: ConfigLevel) -> Option<&Layer> {
        self.layers.iter().find(|l| l.level == level)
    }

    /// The file of `level` (`None` when the level does not apply here).
    pub fn level_path(&self, level: ConfigLevel) -> Option<PathBuf> {
        self.layer(level).map(|l| l.path.clone())
    }

    /// Whether adv may write `level`'s file (best effort: an existing file is opened for
    /// appending; a missing one counts as writable).
    pub fn level_writable(&self, level: ConfigLevel) -> bool {
        match self.layer(level) {
            None => false,
            Some(l) if l.exists => std::fs::OpenOptions::new().append(true).open(&l.path).is_ok(),
            Some(_) => true,
        }
    }

    /// The level that sets `key` (`None`: the built-in default applies).
    pub fn origin(&self, key: &str) -> Option<ConfigLevel> {
        self.layers.iter().rev().find(|l| tomledit::lookup(&l.table, key).is_some()).map(|l| l.level)
    }

    /// The effective value of `key` (`None` for an unset key without default, like
    /// `new_solution_dir`).
    pub fn value(&self, key: &str) -> Option<toml::Value> {
        let table = toml::Table::try_from(&self.config).ok()?;
        tomledit::lookup(&table, key).cloned()
    }

    /// The directory relative paths of `level` are relative to (`None`: the default's, the root).
    pub fn level_base(&self, level: Option<ConfigLevel>) -> PathBuf {
        level.and_then(|l| self.layer(l)).map(|l| l.base.clone()).unwrap_or_else(|| self.root.clone())
    }

    /// A configured path: `~/` expanded, relative ones resolved against the root.
    pub fn resolve(&self, path: &str) -> PathBuf {
        resolve_in(&self.root, path)
    }

    /// The configured path `raw` of `key`, resolved against the base of the level it comes from.
    pub fn resolve_key(&self, key: &str, raw: &str) -> PathBuf {
        resolve_in(&self.level_base(self.origin(key)), raw)
    }

    /// Absolute templates directory.
    pub fn templates_dir(&self) -> PathBuf {
        self.resolve_key("templates_dir", &self.config.templates_dir)
    }

    /// The configured default parent folder for new solutions: `new_solution_dir`, else the
    /// first solution root (`None` when there is neither).
    pub fn default_solution_parent(&self) -> Option<PathBuf> {
        match &self.config.new_solution_dir {
            Some(d) if !d.trim().is_empty() => Some(self.resolve_key("new_solution_dir", d)),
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

    /// The effective solution roots, absolute.
    pub fn solution_roots(&self) -> Vec<PathBuf> {
        self.config.solution_roots.iter().map(|r| self.resolve_key("solution_roots", r)).collect()
    }

    /// Every level's own `solution_roots` entries: `(level, entry as written, resolved)`. Only the
    /// most specific level's list is in effect ([`solution_roots`](Self::solution_roots)).
    pub fn solution_roots_by_level(&self) -> Vec<(ConfigLevel, String, PathBuf)> {
        let mut out = Vec::new();
        for l in &self.layers {
            for raw in layer_roots(l) {
                out.push((l.level, raw.clone(), resolve_in(&l.base, &raw)));
            }
        }
        out
    }

    /// Add `dir` to `level`'s `solution_roots` (stored absolute with `/` separators) and save
    /// it. A level that does not set `solution_roots` yet starts from the list it inherits, so
    /// the directories in effect there stay. Returns `false` (and changes nothing) when `dir` is
    /// already in that level's list. The new list is shadowed if a more specific level sets
    /// `solution_roots` (see [`origin`](Self::origin)).
    pub fn add_solution_root(&mut self, dir: &Path, level: ConfigLevel) -> Result<bool, ProjectError> {
        let dir = crate::util::absolute(dir);
        let layer = self.require_layer(level)?.clone();
        let own = tomledit::lookup(&layer.table, "solution_roots").is_some();
        let mut entries: Vec<String> = if own {
            layer_roots(&layer)
        } else {
            // Inherit what is in effect at this level, rewriting relative entries that come from
            // a level with another base as absolute paths.
            let (from, base, raws) = self.roots_up_to(level);
            raws.into_iter()
                .map(|r| {
                    let keep = from == Some(level) || same_path(&base, &layer.base) || is_rooted(&r);
                    if keep { r } else { crate::manifest::path_to_slash(&resolve_in(&base, &r)) }
                })
                .collect()
        };
        if own && entries.iter().any(|r| same_path(&resolve_in(&layer.base, r), &dir)) {
            return Ok(false);
        }
        entries.push(crate::manifest::path_to_slash(&dir));
        let value = toml_edit::Value::Array(entries.iter().map(String::as_str).collect());
        self.edit_level(level, |doc| tomledit::set(doc, "solution_roots", value))?;
        Ok(true)
    }

    /// Remove every `solution_roots` entry that resolves to `dir` (or is written exactly as
    /// `dir`), from `level` or, with `None`, from every level. The directory does not need to
    /// exist. Returns the levels it was removed from.
    pub fn remove_solution_root(
        &mut self,
        dir: &Path,
        level: Option<ConfigLevel>,
    ) -> Result<Vec<ConfigLevel>, ProjectError> {
        let abs = crate::util::absolute(dir);
        let given = dir.to_string_lossy().replace('\\', "/");
        let mut removed = Vec::new();
        let targets: Vec<Layer> = self.layers.iter().filter(|l| level.is_none_or(|w| w == l.level)).cloned().collect();
        for layer in targets {
            let matches = |raw: &str| raw.replace('\\', "/") == given || same_path(&resolve_in(&layer.base, raw), &abs);
            if !layer_roots(&layer).iter().any(|r| matches(r)) {
                continue;
            }
            self.edit_level(layer.level, |doc| {
                if let Some(a) = doc.get_mut("solution_roots").and_then(|i| i.as_array_mut()) {
                    a.retain(|v| !v.as_str().is_some_and(matches));
                }
                Ok(())
            })?;
            removed.push(layer.level);
        }
        Ok(removed)
    }

    /// Set `key` (a [`CONFIG_KEYS`] entry) at `level` from its textual form ([`ValueKind::parse`])
    /// and save it, creating the file when needed. An invalid value is refused and nothing is
    /// written.
    pub fn set_value(&mut self, level: ConfigLevel, key: &str, raw: &str) -> Result<(), ProjectError> {
        let spec = config_key(key).ok_or_else(|| unknown_key(key))?;
        let value = spec.kind.parse(raw).map_err(|e| ProjectError::Config(format!("{}: {e}", spec.key)))?;
        self.edit_level(level, |doc| tomledit::set(doc, spec.key, value))
    }

    /// Remove `key` from `level`'s file (any key, so stale ones can be cleaned up). Returns
    /// whether it was set there; a missing file is left missing.
    pub fn unset_value(&mut self, level: ConfigLevel, key: &str) -> Result<bool, ProjectError> {
        let layer = self.require_layer(level)?;
        if !layer.exists {
            return Ok(false);
        }
        let key = key.trim().to_string();
        self.edit_level(level, |doc| tomledit::remove(doc, &key))
    }

    /// Create `level`'s file from the commented template ([`config_template`]) when it does not
    /// exist. Returns whether it was created.
    pub fn create_level_file(&mut self, level: ConfigLevel) -> Result<bool, ProjectError> {
        if self.require_layer(level)?.exists {
            return Ok(false);
        }
        self.edit_level(level, |_| Ok(()))?;
        Ok(true)
    }

    fn require_layer(&self, level: ConfigLevel) -> Result<&Layer, ProjectError> {
        self.layer(level).ok_or_else(|| match level {
            ConfigLevel::Local => ProjectError::Config("there is no local project here (run `adv init` first)".into()),
            _ => ProjectError::Config(format!("the {level} configuration level is not available")),
        })
    }

    /// The `solution_roots` in effect when only the levels up to `level` are considered:
    /// `(origin, base, entries)`.
    fn roots_up_to(&self, level: ConfigLevel) -> (Option<ConfigLevel>, PathBuf, Vec<String>) {
        for l in self.layers.iter().rev().filter(|l| l.level <= level) {
            if tomledit::lookup(&l.table, "solution_roots").is_some() {
                return (Some(l.level), l.base.clone(), layer_roots(l));
            }
        }
        // The built-in default: `["solutions"]` only applies to a local project's own level.
        let default = if level == ConfigLevel::Local {
            ProjectConfig::defaults_for(&self.kind).solution_roots
        } else {
            ProjectConfig::user_default().solution_roots
        };
        (None, self.root.clone(), default)
    }

    /// Edit `level`'s file (a missing one starts from the template), check that the merged
    /// configuration is still valid, write it and reload.
    fn edit_level<T>(
        &mut self,
        level: ConfigLevel,
        f: impl FnOnce(&mut toml_edit::DocumentMut) -> Result<T, String>,
    ) -> Result<T, ProjectError> {
        let layer = self.require_layer(level)?.clone();
        let shown = layer.path.display().to_string();
        let existing = match std::fs::read_to_string(&layer.path) {
            Ok(t) => Some(t),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.into()),
        };
        let mut doc = tomledit::parse_doc(existing.as_deref().unwrap_or(""), &shown).map_err(ProjectError::Config)?;
        let out = f(&mut doc).map_err(ProjectError::Config)?;
        let new_text = match existing {
            Some(_) => doc.to_string(),
            // A new file: the header, the values just set, then every other key commented out.
            None => {
                let defaults =
                    if level == ConfigLevel::Local { ProjectConfig::default() } else { ProjectConfig::user_default() };
                new_file_text(level, &defaults, &doc)
            }
        };
        let table: toml::Table =
            toml::from_str(&new_text).map_err(|e| ProjectError::Config(format!("{shown}: {e}")))?;
        let mut layers = self.layers.clone();
        if let Some(l) = layers.iter_mut().find(|l| l.level == level) {
            l.table = table;
        }
        merge(&self.kind, &layers).map_err(|e| ProjectError::Config(format!("not saved: {e}")))?;
        if let Some(dir) = layer.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        crate::util::atomic_write(&layer.path, new_text.as_bytes())
            .map_err(|e| ProjectError::Config(format!("could not write {shown}: {e}")))?;
        self.reload()?;
        Ok(out)
    }
}

fn unknown_key(key: &str) -> ProjectError {
    let keys: Vec<&str> = CONFIG_KEYS.iter().map(|k| k.key).collect();
    ProjectError::Config(format!("unknown key {key:?} (known keys: {})", keys.join(", ")))
}

/// `~` and absolute paths.
fn is_rooted(raw: &str) -> bool {
    raw.starts_with('~') || Path::new(raw).is_absolute()
}

fn resolve_in(base: &Path, raw: &str) -> PathBuf {
    let p = expand_home(raw);
    crate::util::absolute(&if p.is_absolute() { p } else { base.join(p) })
}

fn layer_roots(layer: &Layer) -> Vec<String> {
    match tomledit::lookup(&layer.table, "solution_roots").and_then(|v| v.as_array()) {
        Some(a) => a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect(),
        None => Vec::new(),
    }
}

fn read_layer(level: ConfigLevel, path: &Path, base: &Path) -> Result<Layer, ProjectError> {
    let path = crate::util::absolute(path);
    let (exists, table) = match std::fs::read_to_string(&path) {
        Ok(text) => {
            (true, toml::from_str::<toml::Table>(&text).map_err(|e| config_err(format!("{}: {e}", path.display())))?)
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (false, toml::Table::new()),
        Err(e) => return Err(ProjectError::Config(format!("{}: {e}", path.display()))),
    };
    let unknown_keys = tomledit::leaf_keys(&table).into_iter().filter(|k| config_key(k).is_none()).collect();
    Ok(Layer { level, path, base: base.to_path_buf(), exists, table, unknown_keys })
}

/// Merge the levels over the kind's defaults and deserialize. An error names the file at fault.
fn merge(kind: &ProjectKind, layers: &[Layer]) -> Result<ProjectConfig, ProjectError> {
    let defaults = toml::Table::try_from(ProjectConfig::defaults_for(kind)).map_err(config_err)?;
    let mut merged = defaults.clone();
    for l in layers {
        tomledit::deep_merge(&mut merged, &l.table);
    }
    match toml::Value::Table(merged).try_into::<ProjectConfig>() {
        Ok(c) => Ok(c),
        Err(e) => {
            for l in layers {
                let mut alone = defaults.clone();
                tomledit::deep_merge(&mut alone, &l.table);
                if let Err(e) = toml::Value::Table(alone).try_into::<ProjectConfig>() {
                    return Err(ProjectError::Config(format!("{}: {}", l.path.display(), e.to_string().trim_end())));
                }
            }
            Err(ProjectError::Config(e.to_string().trim_end().to_string()))
        }
    }
}

fn render_value(v: &toml::Value) -> String {
    match v {
        toml::Value::String(s) => toml_edit::Value::from(s.as_str()).to_string().trim().to_string(),
        toml::Value::Array(a) => format!("[{}]", a.iter().map(render_value).collect::<Vec<_>>().join(", ")),
        other => other.to_string(),
    }
}

/// The value of `v` as it would be written in a file (`"text"`, `["a"]`, `3.0`).
pub fn display_value(v: &toml::Value) -> String {
    render_value(v)
}

fn template_header(level: ConfigLevel) -> String {
    let what =
        if level == ConfigLevel::Local { "local level (this project)".to_string() } else { format!("{level} level") };
    format!(
        "# adv configuration: {what}.\n\
         # Levels: local (.adv/config.toml) overrides user, which overrides system; keys no level\n\
         # sets keep their default. `adv config` shows where each value comes from.\n\
         # Uncomment a line to set it at this level.\n\n"
    )
}

/// A commented-out listing of every key with its documentation and default, for a new file.
pub fn config_template(level: ConfigLevel, defaults: &ProjectConfig) -> String {
    let mut out = template_header(level);
    out.push_str(&template_body(defaults, &[]));
    out
}

/// A new file holding the values of `doc`: the header, the values, then the other keys
/// commented out.
fn new_file_text(level: ConfigLevel, defaults: &ProjectConfig, doc: &toml_edit::DocumentMut) -> String {
    let set: Vec<String> =
        toml::from_str::<toml::Table>(&doc.to_string()).map(|t| tomledit::leaf_keys(&t)).unwrap_or_default();
    let set: Vec<&str> = set.iter().map(String::as_str).collect();
    let values = doc.to_string();
    let values = if values.trim().is_empty() { String::new() } else { format!("{}\n\n", values.trim_end()) };
    format!("{}{values}{}", template_header(level), template_body(defaults, &set))
}

fn template_body(defaults: &ProjectConfig, skip: &[&str]) -> String {
    let table = toml::Table::try_from(defaults).unwrap_or_default();
    let mut out = String::new();
    for spec in CONFIG_KEYS.iter().filter(|s| !skip.contains(&s.key)) {
        let value = tomledit::lookup(&table, spec.key).map(render_value).or(spec.example.map(str::to_string));
        out.push_str(&format!("# {}\n# {} = {}\n\n", spec.doc, spec.key, value.unwrap_or_default()));
    }
    out
}

/// The text of a new local `config.toml` for `config` ([`Project::init`]).
fn initial_local_config(config: &ProjectConfig) -> Result<String, ProjectError> {
    let defaults = ProjectConfig::default();
    let mine = toml::Table::try_from(config).map_err(config_err)?;
    let base = toml::Table::try_from(&defaults).map_err(config_err)?;
    let mut doc = toml_edit::DocumentMut::new();
    for spec in CONFIG_KEYS {
        let v = tomledit::lookup(&mine, spec.key);
        if let Some(v) = v
            && (spec.key == "solution_roots" || Some(v) != tomledit::lookup(&base, spec.key))
        {
            let ev: toml_edit::Value = render_value(v).parse().map_err(config_err)?;
            tomledit::set(&mut doc, spec.key, ev).map_err(ProjectError::Config)?;
        }
    }
    Ok(new_file_text(ConfigLevel::Local, &defaults, &doc))
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fx {
        _tmp: tempfile::TempDir,
        dir: PathBuf,
        sources: ConfigSources,
    }

    fn fx() -> Fx {
        let tmp = tempfile::tempdir().unwrap();
        let dir = crate::util::absolute(tmp.path());
        let sources = ConfigSources {
            system: Some(dir.join("sys").join(CONFIG_FILE)),
            user: Some(UserSource { config_file: dir.join("cfg").join(CONFIG_FILE), data_dir: dir.join("data") }),
        };
        Fx { _tmp: tmp, dir, sources }
    }

    fn write(p: &Path, text: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn keys_cover_the_config() {
        let cfg = ProjectConfig { new_solution_dir: Some("x".into()), ..Default::default() };
        let mut keys = tomledit::leaf_keys(&toml::Table::try_from(&cfg).unwrap());
        keys.sort();
        let mut specs: Vec<&str> = CONFIG_KEYS.iter().map(|k| k.key).collect();
        specs.sort();
        assert_eq!(keys, specs);
        // The template parses (all comments) and uncommenting it gives the defaults.
        let t = config_template(ConfigLevel::User, &ProjectConfig::default());
        assert!(toml::from_str::<toml::Table>(&t).unwrap().is_empty());
        let uncommented: String = t
            .lines()
            .filter(|l| l.starts_with("# ") && l.contains(" = ") && !l.contains("new_solution_dir"))
            .map(|l| format!("{}\n", &l[2..]))
            .collect();
        let back: ProjectConfig = toml::from_str(&uncommented).unwrap();
        assert_eq!(back, ProjectConfig::default());
    }

    #[test]
    fn levels_merge_per_key() {
        let f = fx();
        write(
            f.sources.system.as_ref().unwrap(),
            "templates_dir = \"sys-tpl\"\n[aoc]\nthrottle_secs = 5\nuser_agent = \"sys\"\n",
        );
        write(
            &f.sources.user.as_ref().unwrap().config_file,
            "aoc.throttle_secs = 4\nsolution_roots = [\"mine\"]\nbogus = 1\n",
        );
        let proj = f.dir.join("proj");
        Project::init_with(&proj, ProjectConfig::default(), &f.sources).unwrap();
        let p = Project::find_with(&proj.join("x"), &f.sources).unwrap();
        assert_eq!(p.kind, ProjectKind::Local);
        assert_eq!(p.levels(), ConfigLevel::ALL);
        assert_eq!(p.config.aoc.throttle_secs, 4.0);
        assert_eq!(p.origin("aoc.throttle_secs"), Some(ConfigLevel::User));
        assert_eq!(p.config.aoc.user_agent, "sys");
        assert_eq!(p.origin("aoc.user_agent"), Some(ConfigLevel::System));
        assert_eq!(p.origin("aoc.base_url"), None);
        // init wrote solution_roots, so the local list wins.
        assert_eq!(p.origin("solution_roots"), Some(ConfigLevel::Local));
        assert_eq!(p.solution_roots(), vec![p.root.join("solutions")]);
        // Relative paths resolve against their level's base.
        assert_eq!(p.templates_dir(), f.dir.join("data").join("sys-tpl"));
        assert_eq!(p.layer(ConfigLevel::User).unwrap().unknown_keys, vec!["bogus".to_string()]);
        let by_level = p.solution_roots_by_level();
        assert!(by_level.contains(&(ConfigLevel::User, "mine".into(), f.dir.join("data").join("mine"))));

        // The user project sees system + user.
        let u = Project::locate_with(&f.dir, &f.sources).unwrap();
        assert!(matches!(u.kind, ProjectKind::User { .. }));
        assert_eq!(u.levels(), [ConfigLevel::System, ConfigLevel::User]);
        assert_eq!(u.solution_roots(), vec![f.dir.join("data").join("mine")]);
        assert!(u.level_path(ConfigLevel::Local).is_none());
    }

    #[test]
    fn edits_keep_comments_and_validate() {
        let f = fx();
        let mut p = Project::user_with(&f.sources).unwrap();
        assert!(!p.layer(ConfigLevel::User).unwrap().exists);
        p.set_value(ConfigLevel::User, "aoc.throttle_secs", "7").unwrap();
        let path = p.level_path(ConfigLevel::User).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("# adv configuration: user level"), "{text}");
        assert_eq!(p.config.aoc.throttle_secs, 7.0);
        assert_eq!(p.origin("aoc.throttle_secs"), Some(ConfigLevel::User));
        write(&path, &format!("# mine\n{text}"));
        p.reload().unwrap();
        p.set_value(ConfigLevel::User, "sample_verbosity", "3").unwrap();
        let t = std::fs::read_to_string(&path).unwrap();
        assert!(t.contains("# mine\n") && t.contains("sample_verbosity = 3"), "{t}");
        // Out of range / wrong type / unknown keys are refused, and nothing is written.
        let before = std::fs::read_to_string(&path).unwrap();
        assert!(p.set_value(ConfigLevel::User, "sample_verbosity", "300").is_err());
        assert!(p.set_value(ConfigLevel::User, "aoc.throttle_secs", "fast").is_err());
        assert!(p.set_value(ConfigLevel::User, "nope", "1").is_err());
        assert!(p.set_value(ConfigLevel::Local, "templates_dir", "x").is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), before);
        // System level overridden by user.
        p.set_value(ConfigLevel::System, "aoc.throttle_secs", "9").unwrap();
        assert_eq!(p.config.aoc.throttle_secs, 7.0);
        assert!(p.unset_value(ConfigLevel::User, "aoc.throttle_secs").unwrap());
        assert_eq!(p.config.aoc.throttle_secs, 9.0);
        assert!(!p.unset_value(ConfigLevel::User, "aoc.throttle_secs").unwrap());
        // A missing file stays missing on unset; create writes the template.
        let mut q = Project::user_with(&ConfigSources {
            system: None,
            user: Some(UserSource { config_file: f.dir.join("q").join(CONFIG_FILE), data_dir: f.dir.join("qd") }),
        })
        .unwrap();
        assert!(!q.unset_value(ConfigLevel::User, "x").unwrap());
        assert!(!q.layer(ConfigLevel::User).unwrap().exists);
        assert!(q.create_level_file(ConfigLevel::User).unwrap());
        assert!(!q.create_level_file(ConfigLevel::User).unwrap());
        assert!(q.layer(ConfigLevel::User).unwrap().exists);
    }

    #[test]
    fn solution_root_editing() {
        let f = fx();
        let mut p = Project::user_with(&f.sources).unwrap();
        assert!(p.default_solution_parent().is_none());
        let a = f.dir.join("aoc");
        assert!(p.add_solution_root(&a, ConfigLevel::User).unwrap());
        assert!(!p.add_solution_root(&a.join("."), ConfigLevel::User).unwrap(), "already present");
        assert!(p.add_solution_root(&f.dir.join("ec"), ConfigLevel::User).unwrap());
        let p2 = Project::user_with(&f.sources).unwrap();
        assert_eq!(p2.solution_roots(), vec![a.clone(), f.dir.join("ec")]);
        assert_eq!(p2.default_solution_parent(), Some(a.clone()));

        // The parent used last wins while it exists; remembered solutions outside the roots are
        // discovered too.
        let mut st = crate::state::State::default();
        let elsewhere = f.dir.join("elsewhere");
        std::fs::create_dir_all(elsewhere.join("x")).unwrap();
        st.record_scaffold("rust", &elsewhere.join("x"));
        assert_eq!(p2.new_solution_parent(&st), Some(elsewhere.clone()));
        st.remember_solution(&a.join("inside"));
        let roots = p2.discovery_roots(&st);
        assert_eq!(roots.len(), 3, "{roots:?}");
        st.last_solution_parent = Some(f.dir.join("gone"));
        assert_eq!(p2.new_solution_parent(&st), Some(a.clone()));

        // Removing works for missing directories and by the written form.
        assert_eq!(p.remove_solution_root(&a, None).unwrap(), vec![ConfigLevel::User]);
        assert!(p.remove_solution_root(&a, None).unwrap().is_empty());
        assert_eq!(p.config.solution_roots.len(), 1);
        p.set_value(ConfigLevel::User, "solution_roots", "[\"rel\", \"~/x\"]").unwrap();
        assert_eq!(p.remove_solution_root(Path::new("rel"), Some(ConfigLevel::User)).unwrap(), vec![ConfigLevel::User]);
        assert_eq!(p.config.solution_roots, vec!["~/x".to_string()]);

        // A local level that does not set solution_roots inherits the default list.
        let proj = f.dir.join("proj");
        std::fs::create_dir_all(proj.join(ADV_DIR)).unwrap();
        let mut l = Project::open_with(&proj, &ConfigSources::none()).unwrap();
        assert!(l.add_solution_root(&f.dir.join("more"), ConfigLevel::Local).unwrap());
        assert_eq!(l.solution_roots(), vec![l.root.join("solutions"), f.dir.join("more")]);
        // ...but a user-level list started from inside a local project does not take the local
        // default with it.
        let proj2 = f.dir.join("proj2");
        std::fs::create_dir_all(proj2.join(ADV_DIR)).unwrap();
        let g = fx();
        let mut l = Project::open_with(&proj2, &g.sources).unwrap();
        assert!(l.add_solution_root(&f.dir.join("mine"), ConfigLevel::User).unwrap());
        let user = l.layer(ConfigLevel::User).unwrap();
        assert_eq!(layer_roots(user), vec![crate::manifest::path_to_slash(&f.dir.join("mine"))]);
        let text = std::fs::read_to_string(&user.path).unwrap();
        assert!(text.starts_with("# adv configuration: user level.\n"), "{text}");
        assert!(!text.contains("# solution_roots ="), "the set key is not repeated as a comment: {text}");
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
    fn find_walks_up_and_defaults() {
        let tmp = tempfile::tempdir().unwrap();
        let none = ConfigSources::none();
        let deep = tmp.path().join("a").join("b");
        std::fs::create_dir_all(&deep).unwrap();
        // No `.adv/` inside the temp tree yet (an unrelated ancestor might have one).
        if let Ok(p) = Project::find_with(&deep, &none) {
            assert!(!crate::util::starts_with(&p.root, &crate::util::absolute(tmp.path())));
        }
        std::fs::create_dir(tmp.path().join(ADV_DIR)).unwrap();
        let p = Project::find_with(&deep, &none).unwrap();
        assert_eq!(p.config, ProjectConfig::default());
        assert_eq!(p.root, crate::util::absolute(tmp.path()));
        assert_eq!(p.state_path(), p.root.join(".adv").join("state.toml"));
        assert_eq!(p.default_solution_parent(), Some(p.root.join("solutions")));
    }

    #[test]
    fn init_is_idempotent_and_minimal() {
        let tmp = tempfile::tempdir().unwrap();
        let none = ConfigSources::none();
        let cfg = ProjectConfig { solution_roots: vec!["sols".into(), "more".into()], ..Default::default() };
        let p = Project::init_with(tmp.path(), cfg.clone(), &none).unwrap();
        assert_eq!(p.config, cfg);
        let text = std::fs::read_to_string(p.config_path()).unwrap();
        let table: toml::Table = toml::from_str(&text).unwrap();
        assert_eq!(tomledit::leaf_keys(&table), vec!["solution_roots".to_string()], "{text}");
        // A second init with different config keeps the existing file.
        let again = Project::init_with(tmp.path(), ProjectConfig::default(), &none).unwrap();
        assert_eq!(again.config, cfg);
        assert!(tmp.path().join(".adv/.gitignore").is_file());
        assert_eq!(p.solution_roots(), vec![p.root.join("sols"), p.root.join("more")]);
        let custom =
            ProjectConfig { aoc: AocConfig { throttle_secs: 5.5, ..Default::default() }, ..Default::default() };
        let t2 = tempfile::tempdir().unwrap();
        let q = Project::init_with(t2.path(), custom, &none).unwrap();
        assert_eq!(q.config.aoc.throttle_secs, 5.5);
        assert_eq!(q.origin("aoc.throttle_secs"), Some(ConfigLevel::Local));
    }

    #[test]
    fn partial_and_bad_config() {
        let tmp = tempfile::tempdir().unwrap();
        let none = ConfigSources::none();
        std::fs::create_dir(tmp.path().join(ADV_DIR)).unwrap();
        std::fs::write(tmp.path().join(".adv/config.toml"), "templates_dir = \"tpl\"\n[aoc]\nthrottle_secs = 9\n")
            .unwrap();
        let p = Project::find_with(tmp.path(), &none).unwrap();
        assert_eq!(p.config.templates_dir, "tpl");
        assert_eq!(p.config.aoc.throttle_secs, 9.0);
        assert_eq!(p.config.solution_roots, vec!["solutions".to_string()]);
        std::fs::write(tmp.path().join(".adv/config.toml"), "solution_roots = 3").unwrap();
        match Project::find_with(tmp.path(), &none) {
            Err(ProjectError::Config(m)) => assert!(m.contains("config.toml"), "{m}"),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn level_names() {
        assert_eq!("Global".parse::<ConfigLevel>().unwrap(), ConfigLevel::System);
        assert_eq!("local".parse::<ConfigLevel>().unwrap(), ConfigLevel::Local);
        assert!("x".parse::<ConfigLevel>().is_err());
        assert!(ConfigLevel::Local > ConfigLevel::User && ConfigLevel::User > ConfigLevel::System);
    }
}
