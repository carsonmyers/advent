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
    pub fn find(start: &Path) -> Result<Self, ProjectError> {
        let _ = start;
        todo!("WP 1a: Project::find")
    }

    /// Create `.adv/` and a default `config.toml` in `dir` (idempotent). **WP 1a.**
    pub fn init(dir: &Path, config: ProjectConfig) -> Result<Self, ProjectError> {
        let _ = (dir, config);
        todo!("WP 1a: Project::init")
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
        todo!("WP 1a: Project::save_config")
    }
}
