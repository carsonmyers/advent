//! `adv setup`: install the SDKs and templates that came with a release download into the
//! per-user data directory (where scaffolded solutions import them from), and on Windows add an
//! "Advent" Start-menu entry for the GUI. The install scripts run it; re-run it after updating.
//! From a source checkout, `cargo xtask install` does the same from the repository.

use super::style::{Tone, paint};
use adv_core::bundle;
use std::path::PathBuf;

pub fn run(from: Option<PathBuf>, shortcut: bool) -> anyhow::Result<()> {
    let exe = std::env::current_exe()?;
    let src = match from {
        Some(dir) => {
            if !dir.join("templates").is_dir() || !dir.join(bundle::SDK_WORKSPACE).is_file() {
                anyhow::bail!(
                    "{} is not an adv bundle (it needs templates/ and {})",
                    dir.display(),
                    bundle::SDK_WORKSPACE
                );
            }
            dir
        }
        None => bundle::find_bundle(&exe).ok_or_else(|| {
            anyhow::anyhow!(
                "no SDK bundle next to {} (a release download has a share/ folder beside adv); \
                 in a source checkout run `cargo xtask install` instead",
                exe.display()
            )
        })?,
    };
    let manifest = std::fs::read_to_string(src.join(bundle::SDK_WORKSPACE))?;
    let (config_dir, data_dir) = adv_core::config::user_dirs()?;
    for line in bundle::install_data(&src, &data_dir, &manifest)? {
        println!("{} {line}", paint(Tone::Good, "ok"));
    }
    let gui = exe.with_file_name(format!("advent{}", std::env::consts::EXE_SUFFIX));
    if shortcut && gui.is_file() {
        match bundle::start_menu_shortcut(&gui) {
            Ok(Some(lnk)) => println!("{} Start-menu entry {}", paint(Tone::Good, "ok"), lnk.display()),
            Ok(None) => {}
            Err(e) => eprintln!("{} {e}", paint(Tone::Warn, "note:")),
        }
    }
    if !config_dir.join(adv_core::config::CONFIG_FILE).exists() {
        println!();
        println!("Next: pick a folder for your solutions and log in:");
        println!("  adv config add-dir ~/advent");
        println!("  adv auth login");
        println!("or start the desktop app (advent), which asks for both.");
    }
    Ok(())
}
