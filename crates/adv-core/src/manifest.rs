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
        let shown = path.display().to_string();
        let text = std::fs::read_to_string(path).map_err(|source| ManifestError::Io { path: shown.clone(), source })?;
        Self::parse(&text, &shown)
    }

    /// Parse from a string (used by `load` and tests). **WP 1a.**
    pub fn parse(text: &str, path_for_errors: &str) -> Result<Self, ManifestError> {
        let m: Manifest = toml::from_str(text).map_err(|e| ManifestError::Parse {
            path: path_for_errors.to_string(),
            message: e.to_string().trim_end().to_string(),
        })?;
        m.validate().map_err(|message| ManifestError::Invalid { path: path_for_errors.to_string(), message })?;
        Ok(m)
    }

    /// Semantic checks applied by [`Manifest::parse`]. The AoC calendar rules (year ≥ 2015,
    /// day ≤ 25, parts 1..=2) only apply to `event = "aoc"`; other events only need day ≥ 1 and
    /// 1-based parts.
    pub fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("`name` must not be empty".into());
        }
        if self.run.command.is_empty() || self.run.command[0].trim().is_empty() {
            return Err("`run.command` must not be empty".into());
        }
        if let Some(b) = &self.build
            && (b.command.is_empty() || b.command[0].trim().is_empty())
        {
            return Err("`build.command` must not be empty (omit [build] instead)".into());
        }
        if self.solves.is_empty() {
            return Err("at least one [[solves]] entry is required".into());
        }
        for (i, s) in self.solves.iter().enumerate() {
            let at = format!("solves[{i}]");
            if s.event.as_str().trim().is_empty() {
                return Err(format!("{at}: `event` must not be empty"));
            }
            if s.day < 1 {
                return Err(format!("{at}: `day` must be >= 1"));
            }
            if s.parts.is_empty() {
                return Err(format!("{at}: `parts` must not be empty"));
            }
            if s.parts.contains(&0) {
                return Err(format!("{at}: `parts` are 1-based"));
            }
            if s.event.as_str() == EventId::AOC {
                if s.year < 2015 {
                    return Err(format!("{at}: aoc `year` must be >= 2015 (got {})", s.year));
                }
                if s.day > 25 {
                    return Err(format!("{at}: aoc `day` must be in 1..=25 (got {})", s.day));
                }
                if let Some(p) = s.parts.iter().find(|p| !(1..=2).contains(*p)) {
                    return Err(format!("{at}: aoc `parts` must be 1 or 2 (got {p})"));
                }
            }
        }
        Ok(())
    }

    /// Every part this manifest claims, deduplicated, in declaration order.
    pub fn parts(&self) -> Vec<crate::ids::PartRef> {
        let mut out: Vec<crate::ids::PartRef> = Vec::new();
        for s in &self.solves {
            for &p in &s.parts {
                let r = s.puzzle().part(p);
                if !out.contains(&r) {
                    out.push(r);
                }
            }
        }
        out
    }
}

/// Render a path for use inside expanded strings: forward slashes, no `\\?\` verbatim prefix.
pub fn path_to_slash(p: &Path) -> String {
    let s = p.to_string_lossy();
    let s = if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        format!(r"\\{rest}")
    } else if let Some(rest) = s.strip_prefix(r"\\?\") {
        rest.to_string()
    } else {
        s.into_owned()
    };
    s.replace('\\', "/")
}

/// Expand `${ADV_ROOT}`, `${ADV_SOLUTION_DIR}`, `${ENV:NAME}` in a string. Paths are rendered with
/// forward slashes. Unknown variables are left untouched. **WP 1a.**
///
/// `${ENV:NAME}` for an unset variable expands to the empty string (shell-like).
pub fn expand(value: &str, vars: &ExpandVars<'_>) -> String {
    expand_with(value, vars, |k| std::env::var(k).ok())
}

/// [`expand`] with an injectable environment lookup (tests, or callers with a custom env).
pub fn expand_with(value: &str, vars: &ExpandVars<'_>, env: impl Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        let Some(end) = after.find('}') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let name = &after[..end];
        let replacement = match name {
            "ADV_ROOT" => Some(path_to_slash(vars.root)),
            "ADV_SOLUTION_DIR" => Some(path_to_slash(vars.solution_dir)),
            _ => name.strip_prefix("ENV:").filter(|n| !n.is_empty()).map(|n| env(n).unwrap_or_default()),
        };
        match replacement {
            Some(r) => out.push_str(&r),
            None => out.push_str(&rest[start..start + 2 + end + 1]),
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"
name = "bfs-flood"
language = "python"
[run]
command = ["python", "main.py"]
env = { PYTHONPATH = "${ADV_ROOT}/sdk/python" }
[[solves]]
year = 2025
day = 3
"#;

    #[test]
    fn parses_with_defaults() {
        let m = Manifest::parse(GOOD, "adv.toml").unwrap();
        assert_eq!(m.name, "bfs-flood");
        assert_eq!(m.solves[0].event, EventId::aoc());
        assert_eq!(m.solves[0].parts, vec![1, 2]);
        assert_eq!(m.watch, WatchSpec::default());
        assert!(m.build.is_none());
        assert_eq!(m.parts().len(), 2);
        assert_eq!(m.run.env["PYTHONPATH"], "${ADV_ROOT}/sdk/python");
    }

    fn err(text: &str) -> ManifestError {
        Manifest::parse(text, "x/adv.toml").unwrap_err()
    }

    fn invalid(text: &str) -> String {
        match err(text) {
            ManifestError::Invalid { path, message } => {
                assert_eq!(path, "x/adv.toml");
                message
            }
            other => panic!("expected Invalid, got {other:?}"),
        }
    }

    #[test]
    fn rejects_bad_manifests() {
        assert!(matches!(err("name = "), ManifestError::Parse { .. }));
        assert!(matches!(err("name = \"a\"\nbogus = 1\n[run]\ncommand=[\"x\"]"), ManifestError::Parse { .. }));
        assert!(matches!(err("name = \"a\"\n[[solves]]\nyear=2025\nday=1"), ManifestError::Parse { .. }));
        let base = |name: &str, cmd: &str, solves: &str| format!("name = \"{name}\"\n[run]\ncommand = {cmd}\n{solves}");
        let one = "[[solves]]\nyear = 2025\nday = 3\n";
        assert!(invalid(&base(" ", "[\"x\"]", one)).contains("name"));
        assert!(invalid(&base("a", "[]", one)).contains("run.command"));
        assert!(invalid("name = \"a\"\nsolves = []\n[run]\ncommand = [\"x\"]\n").contains("solves"));
        assert!(invalid(&base("a", "[\"x\"]", "[[solves]]\nyear = 2025\nday = 0\n")).contains("day"));
        assert!(invalid(&base("a", "[\"x\"]", "[[solves]]\nyear = 2025\nday = 26\n")).contains("day"));
        assert!(invalid(&base("a", "[\"x\"]", "[[solves]]\nyear = 2014\nday = 1\n")).contains("year"));
        assert!(invalid(&base("a", "[\"x\"]", "[[solves]]\nyear = 2025\nday = 1\nparts = [3]\n")).contains("parts"));
        assert!(invalid(&base("a", "[\"x\"]", "[[solves]]\nyear = 2025\nday = 1\nparts = []\n")).contains("parts"));
        let with_build = format!("{}[build]\ncommand = []\n", base("a", "[\"x\"]", one));
        assert!(invalid(&with_build).contains("build.command"));
        // Other events are not bound by AoC's calendar.
        Manifest::parse(&base("a", "[\"x\"]", "[[solves]]\nevent = \"ec\"\nyear = 1\nday = 40\nparts = [3]\n"), "p")
            .unwrap();
    }

    #[test]
    fn load_reports_io_errors() {
        let e = Manifest::load(Path::new("definitely/not/here/adv.toml")).unwrap_err();
        assert!(matches!(e, ManifestError::Io { .. }));
    }

    #[test]
    fn expansion() {
        let vars = ExpandVars { root: Path::new(r"C:\proj\x"), solution_dir: Path::new("/home/u/sol") };
        let env = |k: &str| (k == "HOME").then(|| "/h".to_string());
        assert_eq!(expand_with("${ADV_ROOT}/sdk", &vars, env), "C:/proj/x/sdk");
        assert_eq!(expand_with("a${ADV_SOLUTION_DIR}b", &vars, env), "a/home/u/solb");
        assert_eq!(expand_with("${ENV:HOME}:${ENV:NOPE}.", &vars, env), "/h:.");
        assert_eq!(
            expand_with("${OTHER} ${ENV:} $ADV_ROOT ${ADV_ROOT", &vars, env),
            "${OTHER} ${ENV:} $ADV_ROOT ${ADV_ROOT"
        );
        assert_eq!(expand_with("${ADV_ROOT}${ADV_ROOT}", &vars, env), "C:/proj/xC:/proj/x");
        assert_eq!(path_to_slash(Path::new(r"\\?\C:\a\b")), "C:/a/b");
        assert_eq!(expand("plain", &vars), "plain");
    }
}
