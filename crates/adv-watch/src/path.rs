//! Path normalization so that paths from the registry, the config and notify compare equal.
//!
//! Windows differences handled here:
//! * verbatim prefixes (`\\?\C:\x` → `C:\x`, `\\?\UNC\srv\share` → `\\srv\share`), which
//!   `std::fs::canonicalize` adds;
//! * case: comparison keys are lowercased on Windows (NTFS is case-insensitive by default);
//! * `/` vs `\` separators;
//! * 8.3 short names (`RUNNER~1`) and symlinked temp dirs (macOS `/var` → `/private/var`), via a
//!   lenient canonicalization of roots and solution dirs (see [`canonicalize_lenient`]).

use std::path::{Component, Path, PathBuf};

/// A path together with per-component comparison keys.
#[derive(Debug, Clone)]
pub(crate) struct NormPath {
    /// The path with any verbatim prefix stripped (original case kept).
    pub path: PathBuf,
    /// One key per component (`CurDir` dropped); lowercased on Windows.
    pub keys: Vec<String>,
}

impl NormPath {
    pub fn new(p: &Path) -> Self {
        let path = strip_verbatim(p);
        let keys = path
            .components()
            .filter(|c| !matches!(c, Component::CurDir))
            .map(key)
            .collect();
        Self { path, keys }
    }

    pub fn len(&self) -> usize {
        self.keys.len()
    }

    /// `self` is `ancestor` or lies below it.
    pub fn starts_with(&self, ancestor: &NormPath) -> bool {
        self.keys.len() >= ancestor.keys.len()
            && self.keys[..ancestor.keys.len()] == ancestor.keys[..]
    }

    /// The components of `self` after the first `n`, joined with `/` (original case).
    pub fn rel_after(&self, n: usize) -> String {
        let parts: Vec<String> = self
            .path
            .components()
            .filter(|c| !matches!(c, Component::CurDir))
            .skip(n)
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        parts.join("/")
    }

    /// Comparison key of the last component, if any.
    pub fn last_key(&self) -> Option<&str> {
        self.keys.last().map(String::as_str)
    }
}

fn key(c: Component<'_>) -> String {
    let s = c.as_os_str().to_string_lossy();
    if cfg!(windows) {
        s.replace('/', "\\").to_lowercase()
    } else {
        s.into_owned()
    }
}

/// Comparison key for a single file name (lowercased on Windows).
pub(crate) fn name_key(name: &str) -> String {
    if cfg!(windows) {
        name.to_lowercase()
    } else {
        name.to_owned()
    }
}

/// Strip Windows verbatim prefixes. A no-op on other platforms.
pub fn strip_verbatim(p: &Path) -> PathBuf {
    if !cfg!(windows) {
        return p.to_path_buf();
    }
    let Some(s) = p.to_str() else {
        return p.to_path_buf();
    };
    if let Some(rest) = s.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = s.strip_prefix(r"\\?\") {
        let b = rest.as_bytes();
        if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
            return PathBuf::from(rest);
        }
    }
    p.to_path_buf()
}

/// Make `p` absolute and canonicalize its nearest existing ancestor, re-appending the missing
/// tail. The result never has a verbatim prefix. Never fails: falls back to the absolute path.
pub fn canonicalize_lenient(p: &Path) -> PathBuf {
    let abs = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    let mut existing = abs.as_path();
    let mut tail: Vec<&std::ffi::OsStr> = Vec::new();
    loop {
        if let Ok(c) = std::fs::canonicalize(existing) {
            let mut out = strip_verbatim(&c);
            for t in tail.iter().rev() {
                out.push(t);
            }
            return out;
        }
        match (existing.parent(), existing.file_name()) {
            (Some(parent), Some(name)) => {
                tail.push(name);
                existing = parent;
            }
            _ => return strip_verbatim(&abs),
        }
    }
}

/// Nearest existing ancestor directory of `p` (excluding `p` itself).
pub(crate) fn nearest_existing_ancestor(p: &Path) -> Option<PathBuf> {
    let mut cur = p.parent();
    while let Some(c) = cur {
        if c.is_dir() {
            return Some(c.to_path_buf());
        }
        cur = c.parent();
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn strips_verbatim_and_ignores_case() {
        assert_eq!(
            strip_verbatim(Path::new(r"\\?\C:\a\b")),
            PathBuf::from(r"C:\a\b")
        );
        assert_eq!(
            strip_verbatim(Path::new(r"\\?\UNC\srv\share\x")),
            PathBuf::from(r"\\srv\share\x")
        );
        let a = NormPath::new(Path::new(r"\\?\C:\Projects\Adv"));
        let b = NormPath::new(Path::new(r"c:/projects/adv/Sol/main.py"));
        assert!(b.starts_with(&a));
        assert_eq!(b.rel_after(a.len()), "Sol/main.py");
    }

    #[test]
    fn starts_with_is_component_wise() {
        let a = NormPath::new(Path::new("/x/ab"));
        assert!(!NormPath::new(Path::new("/x/abc/d")).starts_with(&a));
        assert!(NormPath::new(Path::new("/x/ab/./d")).starts_with(&a));
    }

    #[test]
    fn lenient_canonicalize_keeps_missing_tail() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("missing").join("deeper");
        let c = canonicalize_lenient(&p);
        assert!(c.ends_with(Path::new("missing").join("deeper")));
        assert!(c.is_absolute());
        assert!(!c.to_string_lossy().starts_with(r"\\?\"));
        assert_eq!(
            nearest_existing_ancestor(&c).map(|a| canonicalize_lenient(&a)),
            Some(canonicalize_lenient(tmp.path()))
        );
    }
}
