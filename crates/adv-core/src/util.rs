//! Small filesystem/path helpers shared by the modules of this crate.

use std::io;
use std::path::{Component, Path, PathBuf};

/// Write `contents` to `path` atomically: write a sibling temp file, then rename over `path`.
/// Creates the parent directory if needed.
pub(crate) fn atomic_write(path: &Path, contents: &[u8]) -> io::Result<()> {
    let parent = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent)?;
    let file_name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "file".into());
    let tmp = parent.join(format!(".{file_name}.tmp-{}", std::process::id()));
    {
        use std::io::Write;
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(contents)?;
        f.sync_all()?;
    }
    // `fs::rename` replaces an existing destination on every platform (MoveFileExW with
    // MOVEFILE_REPLACE_EXISTING on Windows).
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Absolute, lexically normalized path (`.` and `..` resolved without touching the filesystem,
/// symlinks not followed, no `\\?\` prefix introduced).
pub(crate) fn absolute(p: &Path) -> PathBuf {
    let abs = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    normalize(&abs)
}

/// Lexically resolve `.` and `..` components.
pub(crate) fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    out.push("..");
                }
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// `path` relative to `base` (both absolute and normalized), using `..` where needed.
/// Returns `None` when there is no common root (e.g. different drives on Windows).
pub(crate) fn relative_to(path: &Path, base: &Path) -> Option<PathBuf> {
    let p: Vec<Component> = path.components().collect();
    let b: Vec<Component> = base.components().collect();
    let common = p.iter().zip(&b).take_while(|(x, y)| same_component(x, y)).count();
    if common == 0 {
        return None;
    }
    let mut out = PathBuf::new();
    for _ in common..b.len() {
        out.push("..");
    }
    for c in &p[common..] {
        out.push(c.as_os_str());
    }
    Some(out)
}

fn same_component(a: &Component, b: &Component) -> bool {
    if cfg!(windows) {
        a.as_os_str().to_string_lossy().eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
    } else {
        a == b
    }
}

/// `path.starts_with(base)`, case-insensitive on Windows.
pub(crate) fn starts_with(path: &Path, base: &Path) -> bool {
    let mut p = path.components();
    for bc in base.components() {
        match p.next() {
            Some(pc) if same_component(&pc, &bc) => {}
            _ => return false,
        }
    }
    true
}

/// Render a relative path with `/` separators; empty becomes `.`.
pub(crate) fn rel_slash(p: &Path) -> String {
    let parts: Vec<String> = p.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    if parts.is_empty() { ".".into() } else { parts.join("/") }
}

/// Same absolute path (lexical; case-insensitive on Windows).
pub(crate) fn same_path(a: &Path, b: &Path) -> bool {
    starts_with(a, b) && starts_with(b, a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths() {
        let root = absolute(Path::new("proj"));
        let sol = root.join("solutions").join("2025").join("day03").join("x");
        assert_eq!(rel_slash(&relative_to(&root, &sol).unwrap()), "../../../..");
        assert_eq!(rel_slash(&relative_to(&sol, &root).unwrap()), "solutions/2025/day03/x");
        assert_eq!(rel_slash(&relative_to(&root, &root).unwrap()), ".");
        let sibling = root.parent().unwrap().join("other");
        assert_eq!(rel_slash(&relative_to(&root, &sibling).unwrap()), "../proj");
        assert!(starts_with(&sol, &root));
        assert!(!starts_with(&root, &sol));
        assert_eq!(normalize(Path::new("a/./b/../c")), PathBuf::from("a").join("c"));
    }

    #[test]
    fn atomic_write_replaces() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sub").join("f.toml");
        atomic_write(&p, b"one").unwrap();
        atomic_write(&p, b"two").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "two");
        assert_eq!(std::fs::read_dir(p.parent().unwrap()).unwrap().count(), 1);
    }
}
