//! Pure path → solution mapping and filtering, independent of notify.
//!
//! [`PathFilter::classify`] decides what a single changed path means. The only filesystem access
//! happens in [`PathFilter::new`] (canonicalizing dirs and reading each solution's `.gitignore`);
//! `classify` itself touches nothing, and callers pass `is_dir` in.

use crate::path::{NormPath, canonicalize_lenient, name_key};
use adv_core::manifest::MANIFEST_FILE;
use adv_core::{Registry, SolutionId};
use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::path::{Path, PathBuf};

/// Directories that never produce events, at any depth below a watch root.
pub const ALWAYS_IGNORED_DIRS: &[&str] = &["target", "node_modules", ".git", "__pycache__", ".adv"];

/// What happened to a single path, after notify's kinds are flattened.
///
/// Renames are split: the old name is `Removed`, the new name is `Created`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Created,
    Modified,
    Removed,
}

/// The meaning of one changed path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Hit {
    /// Solutions may have appeared, disappeared or been edited: re-run discovery.
    Manifests,
    /// A watched source file of this solution changed.
    Solution(SolutionId),
}

struct SolutionFilter {
    id: SolutionId,
    dir: NormPath,
    /// `None` = everything.
    include: Option<GlobSet>,
    exclude: GlobSet,
    gitignore: Gitignore,
}

/// Maps changed paths to solutions. Build one per registry (cheap; reads one `.gitignore` per
/// solution).
pub struct PathFilter {
    roots: Vec<NormPath>,
    /// Sorted deepest dir first, so the first ancestor found is the owner.
    solutions: Vec<SolutionFilter>,
    errors: Vec<String>,
}

impl PathFilter {
    /// `roots` are the watch roots; solution dirs come from `registry.solutions`. Both are
    /// canonicalized leniently (missing paths are fine). Invalid globs and unreadable
    /// `.gitignore` files are skipped and reported via [`PathFilter::errors`].
    pub fn new(roots: &[PathBuf], registry: &Registry) -> Self {
        let roots = roots.iter().map(|r| NormPath::new(&canonicalize_lenient(r))).collect();
        let mut errors = Vec::new();
        let mut solutions: Vec<SolutionFilter> = registry
            .solutions
            .values()
            .map(|s| {
                let dir_path = canonicalize_lenient(&s.dir);
                let dir = NormPath::new(&dir_path);
                let spec = &s.manifest.watch;
                let include = if spec.include.is_empty() {
                    None
                } else {
                    Some(build_globs(&s.id, "include", &spec.include, &mut errors))
                };
                let exclude = build_globs(&s.id, "exclude", &spec.exclude, &mut errors);
                let mut gb = GitignoreBuilder::new(&dir_path);
                let gi_path = dir_path.join(".gitignore");
                if gi_path.is_file()
                    && let Some(e) = gb.add(&gi_path)
                {
                    errors.push(format!("{}: {}: {e}", s.id, gi_path.display()));
                }
                let gitignore = gb.build().unwrap_or_else(|e| {
                    errors.push(format!("{}: .gitignore: {e}", s.id));
                    Gitignore::empty()
                });
                SolutionFilter { id: s.id.clone(), dir, include, exclude, gitignore }
            })
            .collect();
        solutions.sort_by(|a, b| b.dir.len().cmp(&a.dir.len()).then_with(|| a.id.cmp(&b.id)));
        Self { roots, solutions, errors }
    }

    /// Problems found while building (invalid globs, bad `.gitignore`).
    pub fn errors(&self) -> &[String] {
        &self.errors
    }

    /// The owning solution of `path`: the deepest solution dir that is a strict ancestor.
    pub fn owner_of(&self, path: &Path) -> Option<&SolutionId> {
        let p = NormPath::new(path);
        self.owner(&p).map(|s| &s.id)
    }

    fn owner(&self, p: &NormPath) -> Option<&SolutionFilter> {
        self.solutions.iter().find(|s| p.len() > s.dir.len() && p.starts_with(&s.dir))
    }

    /// Classify one changed path. Rules, in order:
    ///
    /// 1. Paths outside every root, or with an always-ignored dir component below the root, are
    ///    ignored.
    /// 2. A file named `adv.toml` (any change) → [`Hit::Manifests`].
    /// 3. A create/remove of a path that is a solution dir or one of its ancestors (a solution
    ///    folder moved or deleted wholesale) → [`Hit::Manifests`].
    /// 4. Paths not owned by any solution are ignored, except a newly created directory, which may
    ///    have arrived (moved in) with manifests inside → [`Hit::Manifests`].
    /// 5. Inside the owner: editor temp files, then `watch.include` (empty = all), then
    ///    `watch.exclude`, then the solution dir's `.gitignore` are applied to the path relative
    ///    to the solution dir; a survivor → [`Hit::Solution`].
    pub fn classify(&self, path: &Path, kind: ChangeKind, is_dir: bool) -> Option<Hit> {
        let p = NormPath::new(path);
        let root = self.roots.iter().filter(|r| p.starts_with(r)).max_by_key(|r| r.len())?;
        let ignored: Vec<String> = ALWAYS_IGNORED_DIRS.iter().map(|d| name_key(d)).collect();
        if p.keys[root.len()..].iter().any(|k| ignored.contains(k)) {
            return None;
        }
        if !is_dir && p.last_key() == Some(name_key(MANIFEST_FILE).as_str()) {
            return Some(Hit::Manifests);
        }
        if kind != ChangeKind::Modified && self.solutions.iter().any(|s| s.dir.starts_with(&p)) {
            return Some(Hit::Manifests);
        }
        let Some(owner) = self.owner(&p) else {
            return (kind == ChangeKind::Created && is_dir).then_some(Hit::Manifests);
        };
        let rel = p.rel_after(owner.dir.len());
        let file_name = rel.rsplit('/').next().unwrap_or(&rel);
        if is_editor_temp(file_name) {
            return None;
        }
        if let Some(inc) = &owner.include
            && !inc.is_match(&rel)
        {
            return None;
        }
        if owner.exclude.is_match(&rel) {
            return None;
        }
        if owner.gitignore.matched_path_or_any_parents(Path::new(&rel), is_dir).is_ignore() {
            return None;
        }
        Some(Hit::Solution(owner.id.clone()))
    }

    /// Whether nothing below directory `dir` can ever classify as a hit: it is outside every root,
    /// has an always-ignored component below the root, or its owner's `.gitignore` ignores it.
    /// Used to prune the content-cache seeding walk (an optimization: `classify` stays the
    /// authority for each file).
    pub(crate) fn skip_dir(&self, dir: &Path) -> bool {
        let p = NormPath::new(dir);
        let Some(root) = self.roots.iter().filter(|r| p.starts_with(r)).max_by_key(|r| r.len()) else {
            return true;
        };
        if p.keys[root.len()..].iter().any(|k| ALWAYS_IGNORED_DIRS.iter().any(|d| name_key(d) == *k)) {
            return true;
        }
        match self.owner(&p) {
            Some(owner) => {
                let rel = p.rel_after(owner.dir.len());
                owner.gitignore.matched_path_or_any_parents(Path::new(&rel), true).is_ignore()
            }
            None => false,
        }
    }

    /// Canonical dirs of all solutions (as used for matching).
    pub(crate) fn solution_dirs(&self) -> impl Iterator<Item = &Path> {
        self.solutions.iter().map(|s| s.dir.path.as_path())
    }
}

fn build_globs(id: &SolutionId, what: &str, pats: &[String], errors: &mut Vec<String>) -> GlobSet {
    let mut b = GlobSetBuilder::new();
    for pat in pats {
        match GlobBuilder::new(pat).literal_separator(true).build() {
            Ok(g) => {
                b.add(g);
            }
            Err(e) => errors.push(format!("{id}: watch.{what} glob {pat:?}: {e}")),
        }
    }
    b.build().unwrap_or_else(|e| {
        errors.push(format!("{id}: watch.{what}: {e}"));
        GlobSet::empty()
    })
}

/// Files editors create transiently while saving (the real file then gets its own event).
pub fn is_editor_temp(name: &str) -> bool {
    let n = name_key(name);
    n.ends_with('~')
        || n.starts_with(".#")
        || n.ends_with(".swp")
        || n.ends_with(".swo")
        || n.ends_with(".swx")
        || n.ends_with(".tmp")
        || n.ends_with(".crswap")
        || n.contains("___jb_tmp___")
        || n.contains("___jb_old___")
        || n == "4913"
}

#[cfg(test)]
mod tests {
    use super::*;
    use adv_core::SolutionRef;
    use adv_core::manifest::{Command, Manifest, WatchSpec};
    use std::collections::BTreeMap;
    use std::sync::Arc;

    fn manifest(include: &[&str], exclude: &[&str]) -> Manifest {
        Manifest {
            name: "x".into(),
            language: None,
            description: None,
            build: None,
            run: Command { command: vec!["true".into()], env: BTreeMap::new(), timeout_secs: None, lock: None },
            watch: WatchSpec {
                include: include.iter().map(|s| s.to_string()).collect(),
                exclude: exclude.iter().map(|s| s.to_string()).collect(),
            },
            solves: vec![],
        }
    }

    fn registry(root: &Path, sols: &[(&str, Manifest)]) -> Registry {
        let mut r = Registry::default();
        for (rel, m) in sols {
            let id = SolutionId(rel.to_string());
            let dir = rel.split('/').fold(root.to_path_buf(), |d, c| d.join(c));
            r.solutions.insert(id.clone(), SolutionRef { id, dir, manifest: Arc::new(m.clone()) });
        }
        r
    }

    fn base() -> PathBuf {
        if cfg!(windows) {
            PathBuf::from(r"C:\nonexistent-adv-watch\proj")
        } else {
            PathBuf::from("/nonexistent-adv-watch/proj")
        }
    }

    fn j(base: &Path, rel: &str) -> PathBuf {
        rel.split('/').fold(base.to_path_buf(), |d, c| d.join(c))
    }

    fn sol(id: &str) -> Option<Hit> {
        Some(Hit::Solution(SolutionId(id.into())))
    }

    const M: ChangeKind = ChangeKind::Modified;
    const C: ChangeKind = ChangeKind::Created;
    const R: ChangeKind = ChangeKind::Removed;

    #[test]
    fn nested_solutions_pick_deepest() {
        let b = base();
        let reg = registry(&b, &[("s/a", manifest(&[], &[])), ("s/a/inner", manifest(&[], &[]))]);
        let f = PathFilter::new(&[j(&b, "s")], &reg);
        assert_eq!(f.classify(&j(&b, "s/a/main.py"), M, false), sol("s/a"));
        assert_eq!(f.classify(&j(&b, "s/a/inner/main.py"), M, false), sol("s/a/inner"));
        assert_eq!(f.classify(&j(&b, "s/a/inner2/main.py"), M, false), sol("s/a"));
        assert_eq!(f.owner_of(&j(&b, "s/a/inner/x/y.rs")), Some(&SolutionId("s/a/inner".into())));
        // Not owned.
        assert_eq!(f.classify(&j(&b, "s/other.txt"), M, false), None);
        assert_eq!(f.classify(&j(&b, "s/b/main.py"), C, false), None);
        // Outside roots entirely.
        assert_eq!(f.classify(&j(&b, "elsewhere/a/main.py"), M, false), None);
    }

    #[cfg(windows)]
    #[test]
    fn windows_case_and_verbatim_prefix() {
        let b = base();
        let reg = registry(&b, &[("s/a", manifest(&[], &[]))]);
        let f = PathFilter::new(&[j(&b, "s")], &reg);
        let p = PathBuf::from(format!(r"\\?\{}", j(&b, "S/A/Main.py").display().to_string().to_uppercase()));
        assert_eq!(f.classify(&p, M, false), sol("s/a"));
        assert_eq!(
            f.classify(Path::new(r"\\?\C:\NONEXISTENT-ADV-WATCH\PROJ\S\A\ADV.TOML"), M, false),
            Some(Hit::Manifests)
        );
    }

    #[test]
    fn include_and_exclude_globs() {
        let b = base();
        let reg = registry(&b, &[("s/a", manifest(&["**/*.py", "data/*"], &["tests/**", "**/*_gen.py"]))]);
        let f = PathFilter::new(&[j(&b, "s")], &reg);
        assert_eq!(f.classify(&j(&b, "s/a/main.py"), M, false), sol("s/a"));
        assert_eq!(f.classify(&j(&b, "s/a/lib/util.py"), M, false), sol("s/a"));
        assert_eq!(f.classify(&j(&b, "s/a/data/in.txt"), M, false), sol("s/a"));
        assert_eq!(f.classify(&j(&b, "s/a/data/deep/in.txt"), M, false), None, "* does not cross /");
        assert_eq!(f.classify(&j(&b, "s/a/README.md"), M, false), None);
        assert_eq!(f.classify(&j(&b, "s/a/tests/test_x.py"), M, false), None);
        assert_eq!(f.classify(&j(&b, "s/a/lib/x_gen.py"), M, false), None);
        // The manifest itself is always a manifest event, regardless of globs.
        assert_eq!(f.classify(&j(&b, "s/a/adv.toml"), M, false), Some(Hit::Manifests));
    }

    #[test]
    fn empty_include_means_everything() {
        let b = base();
        let reg = registry(&b, &[("s/a", manifest(&[], &["*.md"]))]);
        let f = PathFilter::new(&[j(&b, "s")], &reg);
        assert_eq!(f.classify(&j(&b, "s/a/anything.xyz"), M, false), sol("s/a"));
        assert_eq!(f.classify(&j(&b, "s/a/notes.md"), M, false), None);
        assert_eq!(f.classify(&j(&b, "s/a/sub/notes.md"), M, false), sol("s/a"), "*.md is root-only");
    }

    #[test]
    fn always_ignored_dirs_and_temp_files() {
        let b = base();
        let reg = registry(&b, &[("s/a", manifest(&[], &[]))]);
        let f = PathFilter::new(&[j(&b, "s")], &reg);
        for rel in [
            "s/a/target/debug/x",
            "s/a/node_modules/p/index.js",
            "s/a/.git/index",
            "s/a/pkg/__pycache__/m.pyc",
            "s/a/.adv/cache",
            "s/a/target",
            "s/a/main.py~",
            "s/a/.main.py.swp",
            "s/a/main.py___jb_tmp___",
            "s/a/4913",
        ] {
            assert_eq!(f.classify(&j(&b, rel), M, false), None, "{rel}");
        }
        // adv.toml under an ignored dir is not a manifest either.
        assert_eq!(f.classify(&j(&b, "s/a/node_modules/p/adv.toml"), C, false), None);
        // But a root that happens to live under a dir named `target` still works.
        let b2 = j(&b, "target/proj");
        let reg2 = registry(&b2, &[("a", manifest(&[], &[]))]);
        let f2 = PathFilter::new(std::slice::from_ref(&b2), &reg2);
        assert_eq!(f2.classify(&j(&b2, "a/main.rs"), M, false), sol("a"));
    }

    #[test]
    fn manifest_changes() {
        let b = base();
        let reg = registry(&b, &[("s/a", manifest(&[], &[]))]);
        let f = PathFilter::new(&[j(&b, "s")], &reg);
        // New manifest in an unowned directory.
        assert_eq!(f.classify(&j(&b, "s/new/adv.toml"), C, false), Some(Hit::Manifests));
        assert_eq!(f.classify(&j(&b, "s/a/adv.toml"), R, false), Some(Hit::Manifests));
        // Solution dir removed / renamed away, or an ancestor of it.
        assert_eq!(f.classify(&j(&b, "s/a"), R, false), Some(Hit::Manifests));
        assert_eq!(f.classify(&j(&b, "s"), R, false), Some(Hit::Manifests));
        // A plain modify of the dir (Windows reports these for child changes) is not.
        assert_eq!(f.classify(&j(&b, "s/a"), M, true), None);
        // A directory moved in from elsewhere may contain manifests.
        assert_eq!(f.classify(&j(&b, "s/moved"), C, true), Some(Hit::Manifests));
        // ...but a new dir inside a solution is just a source change.
        assert_eq!(f.classify(&j(&b, "s/a/sub"), C, true), sol("s/a"));
        // An adv.toml directory (weird) is not a manifest.
        assert_eq!(f.classify(&j(&b, "s/a/adv.toml"), M, true), sol("s/a"));
    }

    #[test]
    fn gitignore_in_solution_dir() {
        let tmp = tempfile::tempdir().unwrap();
        let b = canonicalize_lenient(tmp.path());
        std::fs::create_dir_all(j(&b, "s/a")).unwrap();
        std::fs::write(j(&b, "s/a/.gitignore"), "*.log\nout/\n!keep.log\n").unwrap();
        let reg = registry(&b, &[("s/a", manifest(&[], &[]))]);
        let f = PathFilter::new(&[j(&b, "s")], &reg);
        assert!(f.errors().is_empty(), "{:?}", f.errors());
        assert_eq!(f.classify(&j(&b, "s/a/main.py"), M, false), sol("s/a"));
        assert_eq!(f.classify(&j(&b, "s/a/run.log"), M, false), None);
        assert_eq!(f.classify(&j(&b, "s/a/sub/run.log"), M, false), None);
        assert_eq!(f.classify(&j(&b, "s/a/keep.log"), M, false), sol("s/a"));
        assert_eq!(f.classify(&j(&b, "s/a/out/result.txt"), M, false), None);
        assert_eq!(f.classify(&j(&b, "s/a/out"), C, true), None);
        assert_eq!(f.classify(&j(&b, "s/a/.gitignore"), M, false), sol("s/a"));
    }

    #[test]
    fn invalid_globs_are_reported_not_fatal() {
        let b = base();
        let reg = registry(&b, &[("s/a", manifest(&["src/[", "**/*.rs"], &[]))]);
        let f = PathFilter::new(&[j(&b, "s")], &reg);
        assert_eq!(f.errors().len(), 1);
        assert_eq!(f.classify(&j(&b, "s/a/src/main.rs"), M, false), sol("s/a"));
    }
}
