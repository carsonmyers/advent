//! Solution discovery and the puzzle → solutions index. **Types contract; functions WP 1a.**

use crate::ids::{PartRef, PuzzleId, SolutionId};
use crate::manifest::{MANIFEST_FILE, Manifest, ManifestError};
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
    ///
    /// `.git/` is skipped as well; `.gitignore` files apply even outside a git repository.
    /// Roots that do not exist are ignored. Manifests are processed in path order, so "later"
    /// (for duplicate names) means later in sorted path order.
    pub fn discover(project_root: &Path, roots: &[PathBuf]) -> Self {
        let items = find_manifests(project_root, roots)
            .into_iter()
            .map(|p| {
                let m = Manifest::load(&p);
                (p, m)
            })
            .collect();
        Self::from_manifests(project_root, items)
    }

    /// Build from already-loaded manifests (used by tests and by `discover`). **WP 1a.**
    ///
    /// Each path is the manifest file (`…/adv.toml`) or its directory. Failed manifests go to
    /// `errors`. A solution whose name collides with an already registered solution on any of
    /// its parts is dropped entirely and reported in `errors`.
    pub fn from_manifests(project_root: &Path, items: Vec<(PathBuf, Result<Manifest, ManifestError>)>) -> Self {
        let root = crate::util::absolute(project_root);
        let mut reg = Registry::default();
        for (path, manifest) in items {
            let abs = crate::util::absolute(&if path.is_absolute() { path.clone() } else { root.join(&path) });
            let dir = if abs.file_name().is_some_and(|n| n == MANIFEST_FILE) {
                abs.parent().map(Path::to_path_buf).unwrap_or(abs.clone())
            } else {
                abs.clone()
            };
            let manifest = match manifest {
                Ok(m) => m,
                Err(e) => {
                    reg.errors.push((path, e.to_string()));
                    continue;
                }
            };
            let id = SolutionId(match crate::util::relative_to(&dir, &root) {
                Some(rel) if crate::util::starts_with(&dir, &root) => crate::util::rel_slash(&rel),
                _ => crate::manifest::path_to_slash(&dir),
            });
            if reg.solutions.contains_key(&id) {
                continue;
            }
            let parts = manifest.parts();
            let clash = parts.iter().find_map(|part| {
                reg.by_part.get(part)?.iter().find(|other| reg.solutions[*other].manifest.name == manifest.name).map(
                    |other| {
                        format!(
                            "duplicate solution name {:?} for {part} (already used by {other}); ignored",
                            manifest.name
                        )
                    },
                )
            });
            if let Some(msg) = clash {
                reg.errors.push((path, msg));
                continue;
            }
            for part in parts {
                reg.by_part.entry(part).or_default().push(id.clone());
            }
            reg.solutions.insert(id.clone(), SolutionRef { id, dir, manifest: Arc::new(manifest) });
        }
        let solutions = &reg.solutions;
        for ids in reg.by_part.values_mut() {
            ids.sort_by(|a, b| solutions[a].manifest.name.cmp(&solutions[b].manifest.name).then_with(|| a.cmp(b)));
        }
        reg
    }

    pub fn get(&self, id: &SolutionId) -> Option<&SolutionRef> {
        self.solutions.get(id)
    }

    /// Candidates for a part (empty if none).
    pub fn candidates(&self, part: &PartRef) -> Vec<&SolutionRef> {
        self.by_part.get(part).map(|ids| ids.iter().filter_map(|i| self.solutions.get(i)).collect()).unwrap_or_default()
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
    ///
    /// Relative paths are resolved against the current directory. Comparison is lexical
    /// (case-insensitive on Windows); symlinks are not resolved.
    pub fn owner_of(&self, path: &Path) -> Option<&SolutionRef> {
        let path = crate::util::absolute(path);
        self.solutions
            .values()
            .filter(|s| crate::util::starts_with(&path, &s.dir))
            .max_by_key(|s| s.dir.components().count())
    }
}

/// Every `adv.toml` under `roots` (relative roots are relative to `project_root`), sorted and
/// deduplicated. See [`Registry::discover`] for what is skipped.
pub fn find_manifests(project_root: &Path, roots: &[PathBuf]) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    for root in roots {
        let root = crate::util::absolute(&if root.is_absolute() { root.clone() } else { project_root.join(root) });
        if !root.is_dir() {
            continue;
        }
        let walker = ignore::WalkBuilder::new(&root)
            .hidden(true)
            .git_ignore(true)
            .git_exclude(true)
            .git_global(false)
            .require_git(false)
            .parents(true)
            .follow_links(false)
            .filter_entry(|e| {
                let is_dir = e.file_type().is_some_and(|t| t.is_dir());
                !(is_dir && e.depth() > 0 && SKIP_DIRS.iter().any(|s| e.file_name() == *s))
            })
            .build();
        for entry in walker.flatten() {
            if entry.file_type().is_some_and(|t| t.is_file()) && entry.file_name() == MANIFEST_FILE {
                found.push(crate::util::absolute(entry.path()));
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

/// The solution directories in `dir` ("open folder"): `dir` itself when it holds an `adv.toml`,
/// else every directory below it that does. Sorted.
pub fn scan(dir: &Path) -> Vec<PathBuf> {
    let dir = crate::util::absolute(dir);
    if dir.join(MANIFEST_FILE).is_file() {
        return vec![dir];
    }
    find_manifests(&dir, std::slice::from_ref(&dir))
        .into_iter()
        .filter_map(|m| m.parent().map(Path::to_path_buf))
        .collect()
}

/// Directory names never descended into during discovery.
pub const SKIP_DIRS: &[&str] = &["target", "node_modules", ".adv", ".git"];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::PuzzleId;

    fn manifest(name: &str, year: u32, day: u32, parts: &[u8]) -> String {
        format!(
            "name = \"{name}\"\n[run]\ncommand = [\"run\"]\n[[solves]]\nyear = {year}\nday = {day}\nparts = {parts:?}\n"
        )
    }

    fn write(root: &Path, rel: &str, text: &str) {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    #[test]
    fn discovers_arbitrary_layouts() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(root, "solutions/2025/day03/fast/adv.toml", &manifest("fast", 2025, 3, &[1, 2]));
        write(root, "solutions/2025/day03/slow/adv.toml", &manifest("slow", 2025, 3, &[1]));
        write(root, "solutions/deep/a/b/c/d/adv.toml", &manifest("deep", 2024, 1, &[2]));
        write(root, "solutions/broken/adv.toml", "name = ");
        write(root, "solutions/invalid/adv.toml", &manifest("inv", 2025, 30, &[1]));
        write(root, "solutions/x/target/release/adv.toml", &manifest("in-target", 2025, 4, &[1]));
        write(root, "solutions/x/node_modules/p/adv.toml", &manifest("in-nm", 2025, 4, &[1]));
        write(root, "solutions/.hidden/adv.toml", &manifest("hidden", 2025, 4, &[1]));
        write(root, "solutions/ignored/adv.toml", &manifest("ignored", 2025, 4, &[1]));
        write(root, ".gitignore", "/solutions/ignored/\n");
        write(root, "elsewhere/adv.toml", &manifest("elsewhere", 2025, 4, &[1]));
        write(root, "solutions/dup/adv.toml", &manifest("fast", 2025, 3, &[2]));

        let reg = Registry::discover(root, &[root.join("solutions"), PathBuf::from("missing")]);
        let ids: Vec<&str> = reg.solutions.keys().map(|s| s.0.as_str()).collect();
        assert_eq!(
            ids,
            vec!["solutions/2025/day03/fast", "solutions/2025/day03/slow", "solutions/deep/a/b/c/d"],
            "errors: {:?}",
            reg.errors
        );
        // broken + invalid + duplicate name
        assert_eq!(reg.errors.len(), 3, "{:?}", reg.errors);
        assert!(reg.errors.iter().any(|(p, e)| p.ends_with("dup/adv.toml") && e.contains("duplicate")));
        assert!(reg.errors.iter().any(|(p, _)| p.ends_with("broken/adv.toml")));

        let p1 = PuzzleId::aoc(2025, 3).part(1);
        let names: Vec<&str> = reg.candidates(&p1).iter().map(|s| s.name()).collect();
        assert_eq!(names, vec!["fast", "slow"]);
        assert_eq!(reg.candidates(&PuzzleId::aoc(2025, 3).part(2)).len(), 1);
        assert_eq!(reg.puzzles(), vec![PuzzleId::aoc(2024, 1), PuzzleId::aoc(2025, 3)]);
        assert_eq!(reg.parts_of(&PuzzleId::aoc(2025, 3)), vec![1, 2]);
        let fast = reg.get(&SolutionId("solutions/2025/day03/fast".into())).unwrap();
        assert!(fast.dir.is_absolute());

        let owner = reg.owner_of(&root.join("solutions/2025/day03/fast/src/main.rs")).unwrap();
        assert_eq!(owner.name(), "fast");
        assert_eq!(reg.owner_of(&root.join("solutions/deep/a/b/c/d")).unwrap().name(), "deep");
        assert!(reg.owner_of(&root.join("solutions/2025/other.txt")).is_none());
    }

    #[test]
    fn scan_finds_one_or_many() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        write(root, "one/adv.toml", &manifest("one", 2025, 1, &[1]));
        write(root, "one/sub/adv.toml", &manifest("sub", 2025, 1, &[2]));
        write(root, "many/a/adv.toml", &manifest("a", 2025, 2, &[1]));
        write(root, "many/x/b/adv.toml", &manifest("b", 2025, 2, &[1]));
        write(root, "many/target/c/adv.toml", &manifest("c", 2025, 2, &[1]));
        let abs = |r: &str| crate::util::absolute(&root.join(r));
        assert_eq!(scan(&root.join("one")), vec![abs("one")]);
        assert_eq!(scan(&root.join("many")), vec![abs("many/a"), abs("many/x/b")]);
        assert!(scan(&root.join("missing")).is_empty());
    }

    #[test]
    fn nested_owner_is_deepest() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let items = vec![
            (root.join("s/outer/adv.toml"), Manifest::parse(&manifest("outer", 2025, 1, &[1]), "o")),
            (root.join("s/outer/inner"), Manifest::parse(&manifest("inner", 2025, 1, &[1]), "i")),
        ];
        let reg = Registry::from_manifests(root, items);
        assert_eq!(reg.owner_of(&root.join("s/outer/inner/x.py")).unwrap().name(), "inner");
        assert_eq!(reg.owner_of(&root.join("s/outer/x.py")).unwrap().name(), "outer");
        assert_eq!(reg.owner_of(&root.join("s/outerx/x.py")).map(|s| s.name()), None);
        let names: Vec<&str> = reg.candidates(&PuzzleId::aoc(2025, 1).part(1)).iter().map(|s| s.name()).collect();
        assert_eq!(names, vec!["inner", "outer"]);
    }
}
