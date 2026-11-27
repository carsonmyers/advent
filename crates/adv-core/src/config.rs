//! Project root discovery and `.adv/config.toml`. **Types are contract; functions are WP 1a.**
//!
//! A project root is the nearest ancestor directory containing a `.adv/` directory.
//! Layout under the root:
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
    /// Directories (relative to root) searched for `adv.toml`. Default `["solutions"]`.
    pub solution_roots: Vec<String>,
    /// Template directory (relative to root). Default `"templates"`.
    pub templates_dir: String,
    /// Default folder pattern for scaffolding; `{year}`, `{day}` (zero-padded), `{name}`.
    /// Default `"solutions/{year}/day{day}/{name}"`.
    pub scaffold_pattern: String,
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
            scaffold_pattern: "solutions/{year}/day{day}/{name}".into(),
            sample_verbosity: 2,
            real_verbosity: 1,
            aoc: AocConfig::default(),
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

/// An opened project.
#[derive(Debug, Clone)]
pub struct Project {
    pub root: PathBuf,
    pub config: ProjectConfig,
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

    /// Open the project rooted exactly at `root` (which must contain `.adv/`).
    pub fn open(root: &Path) -> Result<Self, ProjectError> {
        let root = crate::util::absolute(root);
        if !root.join(ADV_DIR).is_dir() {
            return Err(ProjectError::NotFound(root));
        }
        let config = load_config(&root.join(ADV_DIR).join(CONFIG_FILE))?;
        Ok(Self { root, config })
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
        let project = Self { root, config };
        project.save_config()?;
        Ok(project)
    }

    /// `.adv/config.toml`
    pub fn config_path(&self) -> PathBuf {
        self.adv_dir().join(CONFIG_FILE)
    }

    /// Absolute templates directory.
    pub fn templates_dir(&self) -> PathBuf {
        self.root.join(&self.config.templates_dir)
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
        self.config.solution_roots.iter().map(|r| self.root.join(r)).collect()
    }

    /// Save `config` to `.adv/config.toml`. **WP 1a.**
    pub fn save_config(&self) -> Result<(), ProjectError> {
        let text = toml::to_string_pretty(&self.config).map_err(|e| ProjectError::Config(e.to_string()))?;
        crate::util::atomic_write(&self.config_path(), text.as_bytes())?;
        Ok(())
    }
}

pub const CONFIG_FILE: &str = "config.toml";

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
