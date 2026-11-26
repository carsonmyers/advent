//! Solution discovery and the puzzle → solutions index. **Types contract; functions WP 1a.**

use crate::ids::{PartRef, PuzzleId, SolutionId};
use crate::manifest::{Manifest, ManifestError};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// A discovered solution.
#[derive(Debug, Clone, PartialEq)]
pub struct SolutionRef {
    pub id: SolutionId,
    /// Absolute directory containing `adv.toml`.
    pub dir: PathBuf,
    pub manifest: Arc<Manifest>,
}

impl SolutionRef {
    pub fn name(&self) -> &str {
        &self.manifest.name
    }
    pub fn language(&self) -> Option<&str> {
        self.manifest.language.as_deref()
    }
}

/// Index of all discovered solutions.
#[derive(Debug, Clone, Default)]
pub struct Registry {
    pub solutions: BTreeMap<SolutionId, SolutionRef>,
    /// Every part some solution claims to solve, with candidates sorted by name.
    pub by_part: BTreeMap<PartRef, Vec<SolutionId>>,
    /// Manifests that failed to load (shown to the user, not fatal).
    pub errors: Vec<(PathBuf, String)>,
}

impl Registry {
    /// Walk `roots` (honoring .gitignore, skipping `target/`, `node_modules/`, `.adv/`, hidden dirs)
    /// and load every `adv.toml`. `project_root` is used to compute [`SolutionId`]s. Duplicate
    /// names within one part are reported in `errors` (later one dropped). **WP 1a.**
    pub fn discover(project_root: &Path, roots: &[PathBuf]) -> Self {
        let _ = (project_root, roots);
        todo!("WP 1a: Registry::discover")
    }

    /// Build from already-loaded manifests (used by tests and by `discover`). **WP 1a.**
    pub fn from_manifests(
        project_root: &Path,
        items: Vec<(PathBuf, Result<Manifest, ManifestError>)>,
    ) -> Self {
        let _ = (project_root, items);
        todo!("WP 1a: Registry::from_manifests")
    }

    pub fn get(&self, id: &SolutionId) -> Option<&SolutionRef> {
        self.solutions.get(id)
    }

    /// Candidates for a part (empty if none).
    pub fn candidates(&self, part: &PartRef) -> Vec<&SolutionRef> {
        self.by_part
            .get(part)
            .map(|ids| ids.iter().filter_map(|i| self.solutions.get(i)).collect())
            .unwrap_or_default()
    }

    /// All puzzles with at least one solution, sorted.
    pub fn puzzles(&self) -> Vec<PuzzleId> {
        let mut v: Vec<PuzzleId> = self.by_part.keys().map(|p| p.puzzle.clone()).collect();
        v.dedup();
        v
    }

    /// Parts of `puzzle` that have solutions, ascending.
    pub fn parts_of(&self, puzzle: &PuzzleId) -> Vec<u8> {
        self.by_part.keys().filter(|p| &p.puzzle == puzzle).map(|p| p.part).collect()
    }

    /// The solution owning `path` (deepest manifest dir that is an ancestor). **WP 1a.**
    pub fn owner_of(&self, path: &Path) -> Option<&SolutionRef> {
        let _ = path;
        todo!("WP 1a: Registry::owner_of")
    }
}
