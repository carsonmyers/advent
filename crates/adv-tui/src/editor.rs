//! Editing a sample in `$VISUAL` / `$EDITOR`: the temp-file format and the spawn.
//!
//! File format:
//! ```text
//! # adv sample for aoc/2025/01#1 — edit, save and close the editor.
//! # The "expected:" line is the expected answer (leave empty if unknown).
//! # Everything below the "---" line is the input. Lines starting with '#' above it are ignored.
//! expected: 6
//! ---
//! 1
//! 2
//! ```

use adv_core::PartRef;
use adv_core::samples::{Sample, SampleSource};
use std::path::Path;

/// Render a sample into the editable file text.
pub fn format_sample(part: &PartRef, sample: &Sample) -> String {
    format!(
        "# adv sample for {part} — edit, save and close the editor.\n\
         # The \"expected:\" line is the expected answer (leave empty if unknown).\n\
         # Everything below the \"---\" line is the input. Lines starting with '#' above it are ignored.\n\
         expected: {}\n---\n{}",
        sample.expected.as_deref().unwrap_or(""),
        sample.input
    )
}

/// Parse the edited file. `None` when the `---` separator was removed.
pub fn parse_sample(text: &str) -> Option<Sample> {
    let text = text.replace("\r\n", "\n");
    let mut expected = None;
    let mut lines = text.split_inclusive('\n');
    let mut found = false;
    for line in lines.by_ref() {
        let l = line.trim_end_matches('\n');
        if l.trim() == "---" {
            found = true;
            break;
        }
        if l.starts_with('#') {
            continue;
        }
        if let Some(v) = l.trim().strip_prefix("expected:") {
            let v = v.trim();
            expected = (!v.is_empty()).then(|| v.to_string());
        }
    }
    if !found {
        return None;
    }
    let mut input: String = lines.collect();
    if !input.is_empty() && !input.ends_with('\n') {
        input.push('\n');
    }
    Some(Sample { input, expected, source: SampleSource::User })
}

/// The editor command from `$VISUAL` / `$EDITOR`, if set and non-empty.
pub fn editor_from_env() -> Option<String> {
    ["VISUAL", "EDITOR"].iter().find_map(|v| std::env::var(v).ok().filter(|s| !s.trim().is_empty()))
}

/// Run `editor file` and wait. The command is split on whitespace (`code -w` works); on
/// Windows it runs through `cmd /C` so `.cmd`/`.bat` shims resolve.
pub fn spawn_editor(editor: &str, file: &Path) -> std::io::Result<std::process::ExitStatus> {
    let parts: Vec<&str> = editor.split_whitespace().collect();
    let (prog, args) = parts.split_first().ok_or_else(|| std::io::Error::other("empty editor command"))?;
    let mut cmd = if cfg!(windows) {
        let mut c = std::process::Command::new("cmd");
        c.arg("/C").arg(prog);
        c
    } else {
        std::process::Command::new(prog)
    };
    cmd.args(args).arg(file).status()
}

#[cfg(test)]
mod tests {
    use super::*;
    use adv_core::PuzzleId;

    #[test]
    fn round_trip() {
        let part = PuzzleId::aoc(2025, 1).part(1);
        let s = Sample { input: "1\n2\n".into(), expected: Some("3".into()), source: SampleSource::Extracted };
        let text = format_sample(&part, &s);
        let back = parse_sample(&text).unwrap();
        assert_eq!(back.input, "1\n2\n");
        assert_eq!(back.expected.as_deref(), Some("3"));
        assert_eq!(back.source, SampleSource::User);
        let none = parse_sample("expected:\r\n---\r\nx").unwrap();
        assert_eq!((none.input.as_str(), none.expected), ("x\n", None));
        assert!(parse_sample("expected: 1\nno separator").is_none());
    }
}
