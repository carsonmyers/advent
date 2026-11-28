//! Open a file for editing: `$VISUAL`, else `$EDITOR` (waited for), else the OS default app.

use super::style::{Tone, paint};
use std::path::Path;

/// The editor command from `$VISUAL` / `$EDITOR`, split into words (`code --wait`).
fn editor_command(visual: Option<String>, editor: Option<String>) -> Option<Vec<String>> {
    [visual, editor]
        .into_iter()
        .flatten()
        .map(|v| v.split_whitespace().map(str::to_string).collect::<Vec<_>>())
        .find(|w| !w.is_empty())
}

pub fn open_for_editing(path: &Path) -> anyhow::Result<()> {
    match editor_command(std::env::var("VISUAL").ok(), std::env::var("EDITOR").ok()) {
        Some(words) => {
            let status = std::process::Command::new(&words[0])
                .args(&words[1..])
                .arg(path)
                .status()
                .map_err(|e| anyhow::anyhow!("could not start the editor {:?}: {e}", words[0]))?;
            if !status.success() {
                anyhow::bail!("the editor exited with {status}");
            }
        }
        None => {
            open::that_detached(path)
                .map_err(|e| anyhow::anyhow!("could not open {} with the default app: {e}", path.display()))?;
            println!(
                "{} opened {} with the default app (set $VISUAL or $EDITOR to use another editor)",
                paint(Tone::Dim, "note:"),
                path.display()
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_visual_then_editor() {
        let s = |v: &str| Some(v.to_string());
        assert_eq!(editor_command(s("code --wait"), s("vi")).unwrap(), ["code", "--wait"]);
        assert_eq!(editor_command(s("  "), s("vi")).unwrap(), ["vi"]);
        assert!(editor_command(None, s("")).is_none());
    }
}
