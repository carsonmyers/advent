//! The SDKs and templates adv installs into the per-user data directory.
//!
//! Solutions scaffolded from the templates import the SDKs from the data directory, so adv
//! needs a copy there. Two sources lay the files out the same way:
//!
//! * **the repository** (`cargo xtask install`): `sdk/`, `crates/adv-sdk`, `crates/adv-protocol`,
//!   `templates/<lang>/` and `lib/<lang>/`;
//! * **a release bundle** (`adv setup`): the same folders in `share/` next to the binaries, plus
//!   [`SDK_WORKSPACE`], the Cargo workspace the Rust SDK crates need (written by `cargo xtask dist`).
//!
//! [`install_data`] replaces the SDKs and templates (so files removed upstream disappear) and
//! copies `lib/<lang>/` only when it isn't there yet: those are the user's own helpers.

use std::path::{Path, PathBuf};

/// The Rust SDK crates (they live in the repository's `crates/`).
pub const SDK_CRATES: &[&str] = &["crates/adv-sdk", "crates/adv-protocol"];

/// File name of the Rust SDK crates' workspace manifest in a release bundle.
pub const SDK_WORKSPACE: &str = "sdk-workspace.toml";

/// Directory names never copied (build output, caches).
pub const SKIP: &[&str] = &["target", "node_modules", "__pycache__", ".git", ".adv", "bin", "obj", "_build"];

/// Copy `from` into `to` recursively, overwriting files; [`SKIP`] names are left out.
pub fn copy_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let name = entry.file_name();
        let is_dir = entry.file_type()?.is_dir();
        if is_dir && SKIP.iter().any(|s| name == *s) {
            continue;
        }
        let (src, dst) = (entry.path(), to.join(&name));
        if is_dir {
            copy_tree(&src, &dst)?;
        } else {
            std::fs::copy(&src, &dst)?;
        }
    }
    Ok(())
}

/// Replace `to` with a fresh copy of `from` (files removed upstream disappear too).
pub fn replace_tree(from: &Path, to: &Path) -> std::io::Result<()> {
    if to.exists() {
        std::fs::remove_dir_all(to)?;
    }
    copy_tree(from, to)
}

/// Copy the SDKs, the Rust SDK crates (with `sdk_workspace` as their `Cargo.toml`), the
/// templates, and the `lib/<lang>/` folders that don't exist yet from `src` into `data`.
/// Returns one line per thing done, for the caller to print.
pub fn install_data(src: &Path, data: &Path, sdk_workspace: &str) -> std::io::Result<Vec<String>> {
    let mut report = Vec::new();
    replace_tree(&src.join("sdk"), &data.join("sdk"))?;
    for c in SDK_CRATES {
        replace_tree(&src.join(c), &data.join(c))?;
    }
    std::fs::write(data.join("Cargo.toml"), sdk_workspace)?;
    let mut templates = Vec::new();
    for entry in std::fs::read_dir(src.join("templates"))? {
        let entry = entry?;
        if entry.file_type()?.is_dir() {
            replace_tree(&entry.path(), &data.join("templates").join(entry.file_name()))?;
            templates.push(entry.file_name().to_string_lossy().into_owned());
        }
    }
    templates.sort();
    if let Ok(libs) = std::fs::read_dir(src.join("lib")) {
        for entry in libs {
            let entry = entry?;
            let dst = data.join("lib").join(entry.file_name());
            if entry.file_type()?.is_dir() && !dst.exists() {
                copy_tree(&entry.path(), &dst)?;
                report.push(format!("lib/{} (yours to edit; never overwritten)", entry.file_name().to_string_lossy()));
            }
        }
    }
    report.insert(0, format!("SDKs and templates ({}) in {}", templates.join(", "), data.display()));
    Ok(report)
}

/// The release bundle that came with the binary at `exe`: `<exe dir>/share`, else
/// `<exe dir>/../share/adv` (a `bin/` + `share/adv/` layout). It must contain `templates/`.
/// Symlinks are followed (the install script links `~/.local/bin/adv` to the real binary).
pub fn find_bundle(exe: &Path) -> Option<PathBuf> {
    let candidates = |exe: &Path| {
        let dir = exe.parent()?.to_path_buf();
        [dir.join("share"), dir.join("..").join("share").join("adv")]
            .into_iter()
            .find(|p| p.join("templates").is_dir() && p.join(SDK_WORKSPACE).is_file())
    };
    candidates(exe).or_else(|| candidates(&std::fs::canonicalize(exe).ok()?))
}

/// Whether the data directory has templates installed (a quick "is adv set up?" check).
pub fn is_installed(data: &Path) -> bool {
    std::fs::read_dir(data.join("templates")).is_ok_and(|mut d| d.next().is_some())
}

/// First start of a release download whose install script didn't run: when the data directory
/// has no templates yet and a bundle sits next to the binary `exe`, install it. `None` when
/// there was nothing to do; otherwise the report or the error.
pub fn ensure_installed(exe: &Path, data: &Path) -> Option<std::io::Result<Vec<String>>> {
    if is_installed(data) {
        return None;
    }
    let src = find_bundle(exe)?;
    Some(std::fs::read_to_string(src.join(SDK_WORKSPACE)).and_then(|m| install_data(&src, data, &m)))
}

/// Windows: an `Advent.lnk` in the user's Start-menu programs pointing at `exe`, started in the
/// home directory (so the per-user configuration applies). Elsewhere: nothing.
pub fn start_menu_shortcut(exe: &Path) -> std::io::Result<Option<PathBuf>> {
    if !cfg!(windows) {
        return Ok(None);
    }
    let appdata = std::env::var_os("APPDATA").ok_or_else(|| std::io::Error::other("APPDATA is not set"))?;
    let lnk = PathBuf::from(appdata).join("Microsoft/Windows/Start Menu/Programs/Advent.lnk");
    let home = std::env::var_os("USERPROFILE").unwrap_or_default();
    // Paths go in through the environment, so no quoting is needed in the script.
    let script = "$s = (New-Object -ComObject WScript.Shell).CreateShortcut($env:ADV_LNK); \
                  $s.TargetPath = $env:ADV_EXE; $s.WorkingDirectory = $env:ADV_DIR; \
                  $s.Description = 'adv puzzle companion'; $s.Save()";
    let status = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("ADV_LNK", &lnk)
        .env("ADV_EXE", exe)
        .env("ADV_DIR", home)
        .status()?;
    if !status.success() {
        return Err(std::io::Error::other(format!(
            "could not create the Start-menu shortcut {} ({status})",
            lnk.display()
        )));
    }
    Ok(Some(lnk))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(p: &Path, s: &str) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }

    #[test]
    fn installs_a_bundle_and_keeps_user_libs() {
        let tmp = tempfile::tempdir().unwrap();
        let bundle = tmp.path().join("dist/share");
        write(&bundle.join("sdk/python/adv/__init__.py"), "x");
        write(&bundle.join("sdk/python/adv/__pycache__/junk.pyc"), "x");
        write(&bundle.join("crates/adv-sdk/Cargo.toml"), "[package]");
        write(&bundle.join("crates/adv-protocol/Cargo.toml"), "[package]");
        write(&bundle.join("templates/python/main.py.tmpl"), "t");
        write(&bundle.join("templates/rust/Cargo.toml.tmpl"), "t");
        write(&bundle.join("lib/python/mylib.py"), "fresh");
        write(&bundle.join(SDK_WORKSPACE), "[workspace]");
        let exe = tmp.path().join("dist/adv.exe");
        write(&exe, "");
        assert_eq!(find_bundle(&exe).as_deref(), Some(bundle.as_path()));
        assert!(find_bundle(&tmp.path().join("elsewhere/adv")).is_none());

        let data = tmp.path().join("data");
        write(&data.join("lib/python/mylib.py"), "mine");
        write(&data.join("sdk/stale.txt"), "old");
        assert!(!is_installed(&data));
        let report = install_data(&bundle, &data, "[workspace]\n").unwrap();
        assert!(report[0].contains("python, rust"), "{report:?}");
        assert!(is_installed(&data));
        assert!(data.join("sdk/python/adv/__init__.py").is_file());
        assert!(!data.join("sdk/python/adv/__pycache__").exists());
        assert!(!data.join("sdk/stale.txt").exists(), "replaced, not merged");
        assert_eq!(std::fs::read_to_string(data.join("lib/python/mylib.py")).unwrap(), "mine");
        assert_eq!(std::fs::read_to_string(data.join("Cargo.toml")).unwrap(), "[workspace]\n");
    }
}
