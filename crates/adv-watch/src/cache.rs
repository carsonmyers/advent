//! Content-hash cache: suppresses events for files whose bytes did not actually change.
//!
//! Editors save (or touch) files on focus changes, and on Windows notify cannot tell a metadata
//! change from a content change. So a `Modified` (or re-`Created`) watched file is hashed and
//! compared with its last known hash; only a different hash counts as a change. Anything we
//! cannot hash (too big, unreadable, e.g. locked mid-save) always counts.

use crate::filter::{ChangeKind, PathFilter};
use crate::path::NormPath;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

/// Files larger than this are never hashed and always count as changed.
pub(crate) const MAX_HASH_BYTES: u64 = 1024 * 1024;
/// Upper bound on files hashed by one seeding walk, so a huge tree can't stall the caller.
const SEED_MAX_FILES: usize = 20_000;

/// Cache key: the per-component comparison keys (case-folded on Windows), `\0`-joined.
fn key(p: &Path) -> String {
    NormPath::new(p).keys.join("\0")
}

/// Hash of the file's contents; `None` if it is too big or cannot be read.
pub(crate) fn hash_file(p: &Path) -> Option<u64> {
    let meta = std::fs::metadata(p).ok()?;
    if !meta.is_file() || meta.len() > MAX_HASH_BYTES {
        return None;
    }
    let bytes = std::fs::read(p).ok()?;
    if bytes.len() as u64 > MAX_HASH_BYTES {
        return None;
    }
    // `DefaultHasher::new()` uses fixed keys: stable within a process, which is all we need.
    let mut h = DefaultHasher::new();
    bytes.hash(&mut h);
    Some(h.finish())
}

#[derive(Default)]
pub(crate) struct ContentCache {
    map: HashMap<String, u64>,
}

impl ContentCache {
    /// Record the current content hash of `p` (`None` = unknown). Returns whether this counts as
    /// a change: the hash differs from the cached one, or either is unknown.
    pub fn observe(&mut self, p: &Path, hash: Option<u64>) -> bool {
        let k = key(p);
        match hash {
            Some(h) => self.map.insert(k, h) != Some(h),
            None => {
                self.map.remove(&k);
                true
            }
        }
    }

    /// Forget `p` and everything below it (it was removed; it may have been a directory).
    pub fn forget_tree(&mut self, p: &Path) {
        let k = key(p);
        let prefix = format!("{k}\0");
        self.map.retain(|e, _| *e != k && !e.starts_with(&prefix));
    }

    #[cfg(test)]
    pub fn len(&self) -> usize {
        self.map.len()
    }

    /// Hash every watched file (anything `classify` maps to a hit) below the filter's solution
    /// dirs. Ignored and `.gitignore`d directories are pruned, symlinks are not followed, files
    /// over [`MAX_HASH_BYTES`] are left out (so they always count).
    pub fn seed(filter: &PathFilter) -> Self {
        let dirs: Vec<PathBuf> = filter.solution_dirs().map(Path::to_path_buf).collect();
        let dir_keys: HashSet<String> = dirs.iter().map(|d| key(d)).collect();
        let mut map = HashMap::new();
        let mut budget = SEED_MAX_FILES;
        for dir in &dirs {
            let mut stack = vec![dir.clone()];
            while let Some(d) = stack.pop() {
                let Ok(rd) = std::fs::read_dir(&d) else { continue };
                for entry in rd.flatten() {
                    let Ok(ft) = entry.file_type() else { continue };
                    let p = entry.path();
                    if ft.is_dir() {
                        // Nested solutions are walked on their own.
                        if !dir_keys.contains(&key(&p)) && !filter.skip_dir(&p) {
                            stack.push(p);
                        }
                    } else if ft.is_file() && filter.classify(&p, ChangeKind::Modified, false).is_some() {
                        if budget == 0 {
                            return Self { map };
                        }
                        budget -= 1;
                        if let Some(h) = hash_file(&p) {
                            map.insert(key(&p), h);
                        }
                    }
                }
            }
        }
        Self { map }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use adv_core::manifest::{Command, Manifest, WatchSpec};
    use adv_core::{Registry, SolutionId, SolutionRef};
    use std::collections::BTreeMap;
    use std::sync::Arc;

    #[test]
    fn observe_and_forget() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("a.txt");
        std::fs::write(&f, "x").unwrap();
        let mut c = ContentCache::default();
        assert!(c.observe(&f, hash_file(&f)), "first sighting counts");
        assert!(!c.observe(&f, hash_file(&f)), "same bytes");
        std::fs::write(&f, "y").unwrap();
        assert!(c.observe(&f, hash_file(&f)), "new bytes");
        assert!(c.observe(&f, None), "unknown always counts");
        assert!(c.observe(&f, hash_file(&f)), "unknown dropped the entry");
        c.forget_tree(tmp.path());
        assert_eq!(c.len(), 0);
    }

    #[test]
    fn big_files_are_not_hashed() {
        let tmp = tempfile::tempdir().unwrap();
        let f = tmp.path().join("big.bin");
        std::fs::write(&f, vec![0u8; MAX_HASH_BYTES as usize + 1]).unwrap();
        assert_eq!(hash_file(&f), None);
        assert_eq!(hash_file(tmp.path()), None, "directories are not hashed");
    }

    #[test]
    fn seed_respects_filter() {
        let tmp = tempfile::tempdir().unwrap();
        let root = crate::path::canonicalize_lenient(tmp.path());
        let dir = root.join("a");
        for (rel, body) in [
            ("main.py", "1"),
            ("adv.toml", "name = \"a\""),
            ("sub/x.py", "2"),
            ("target/out.bin", "3"),
            ("ignored/y.py", "4"),
            ("notes.md", "5"),
        ] {
            let p = dir.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        }
        std::fs::write(dir.join(".gitignore"), "ignored/\n").unwrap();
        let m = Manifest {
            name: "a".into(),
            language: None,
            description: None,
            build: None,
            run: Command { command: vec!["true".into()], env: BTreeMap::new(), timeout_secs: None, lock: None },
            watch: WatchSpec { include: vec![], exclude: vec!["*.md".into()] },
            solves: vec![],
        };
        let mut reg = Registry::default();
        let id = SolutionId("a".into());
        reg.solutions.insert(id.clone(), SolutionRef { id, dir: dir.clone(), manifest: Arc::new(m) });
        let filter = PathFilter::new(std::slice::from_ref(&root), &reg);
        let mut c = ContentCache::seed(&filter);
        // main.py, adv.toml, sub/x.py, .gitignore
        assert_eq!(c.len(), 4);
        assert!(!c.observe(&dir.join("main.py"), hash_file(&dir.join("main.py"))));
        assert!(!c.observe(&dir.join("sub").join("x.py"), hash_file(&dir.join("sub").join("x.py"))));
    }
}
