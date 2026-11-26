//! `adv.toml` solution manifests. **Types are contract (wave 0); functions are WP 1a.**
//!
//! ```toml
//! name = "bfs-flood"
//! language = "python"
//! description = "flood fill"
//! [build]
//! command = ["cargo", "build", "--release", "--quiet"]
//! [run]
//! command = ["python", "main.py"]
//! env = { PYTHONPATH = "${ADV_ROOT}/sdk/python" }
//! [watch]
//! include = ["**/*"]
//! exclude = ["target/**"]
//! [[solves]]
//! event = "aoc"
//! year = 2025
//! day = 3
//! parts = [1, 2]
//! ```

use crate::ids::{EventId, PuzzleId};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub const MANIFEST_FILE: &str = "adv.toml";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Display name; must be unique among the solutions of one puzzle part.
    pub name: String,
    /// Informational only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build: Option<Command>,
    pub run: Command,
    #[serde(default)]
    pub watch: WatchSpec,
    /// What this solution solves. At least one entry.
    pub solves: Vec<Solves>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Command {
    /// argv; `command[0]` is resolved via PATH. Working directory is the manifest directory.
    pub command: Vec<String>,
    /// Extra environment. Values support `${ADV_ROOT}`, `${ADV_SOLUTION_DIR}` and `${ENV:NAME}`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    /// Kill after this many seconds (run default: none; build default: none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timeout_secs: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub struct WatchSpec {
    /// Globs relative to the manifest dir. Empty = everything.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub include: Vec<String>,
    /// Globs relative to the manifest dir, applied after `include` (and in addition to .gitignore).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Solves {
    #[serde(default)]
    pub event: EventId,
    pub year: u32,
    pub day: u32,
    /// Default: `[1, 2]`.
    #[serde(default = "default_parts")]
    pub parts: Vec<u8>,
}

fn default_parts() -> Vec<u8> {
    vec![1, 2]
}

impl Solves {
    pub fn puzzle(&self) -> PuzzleId {
        PuzzleId { event: self.event.clone(), set: self.year, puzzle: self.day }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ManifestError {
    #[error("reading {path}: {source}")]
    Io { path: String, source: std::io::Error },
    #[error("parsing {path}: {message}")]
    Parse { path: String, message: String },
    #[error("{path}: {message}")]
    Invalid { path: String, message: String },
}

/// Variables available for `${...}` expansion.
#[derive(Debug, Clone)]
pub struct ExpandVars<'a> {
    pub root: &'a Path,
    pub solution_dir: &'a Path,
}

impl Manifest {
    /// Parse and validate a manifest file (non-empty name, non-empty run command, ≥1 `solves`,
    /// parts in 1..=2 for aoc, day/year sane). **WP 1a.**
    pub fn load(path: &Path) -> Result<Self, ManifestError> {
        let _ = path;
        todo!("WP 1a: Manifest::load")
    }

    /// Parse from a string (used by `load` and tests). **WP 1a.**
    pub fn parse(text: &str, path_for_errors: &str) -> Result<Self, ManifestError> {
        let _ = (text, path_for_errors);
        todo!("WP 1a: Manifest::parse")
    }
}

/// Expand `${ADV_ROOT}`, `${ADV_SOLUTION_DIR}`, `${ENV:NAME}` in a string. Paths are rendered with
/// forward slashes. Unknown variables are left untouched. **WP 1a.**
pub fn expand(value: &str, vars: &ExpandVars<'_>) -> String {
    let _ = (value, vars);
    todo!("WP 1a: manifest::expand")
}
