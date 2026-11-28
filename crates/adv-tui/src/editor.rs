//! Editing a sample in `$VISUAL` / `$EDITOR`: the temp-file format and the spawn.
//!
//! File format:
//! ```text
//! # adv sample for aoc/2025/01 — edit, save and close the editor.
//! # One "# part N: <answer>" line per part the sample applies to (leave the answer empty if unknown).
//! # Delete a part line to remove the sample from that part; add one to add it to that part.
//! # Everything below the "---" line is the input. Other lines starting with '#' above it are ignored.
//! # part 1: 6
//! # part 2:
//! ---
//! 1
//! 2
//! ```

use adv_core::PuzzleId;
use adv_core::samples::{Sample, SampleSource};
use std::collections::BTreeMap;
use std::path::Path;

/// Render a sample into the editable file text: one `# part N: <answer>` header per part it
/// applies to, then `---` and the input.
pub fn format_sample(puzzle: &PuzzleId, sample: &Sample) -> String {
    let mut s = format!(
        "# adv sample for {puzzle} — edit, save and close the editor.\n\
         # One \"# part N: <answer>\" line per part the sample applies to (leave the answer empty if unknown).\n\
         # Delete a part line to remove the sample from that part; add one to add it to that part.\n\
         # Everything below the \"---\" line is the input. Other lines starting with '#' above it are ignored.\n"
    );
    for (part, answer) in &sample.expected {
        let sep = if answer.is_empty() { "" } else { " " };
        s.push_str(&format!("# part {part}:{sep}{answer}\n"));
    }
    s.push_str("---\n");
    s.push_str(&sample.input);
    s
}

/// `# part 2: 34` → `(2, "34")`.
fn part_header(line: &str) -> Option<(u8, String)> {
    let rest = line.strip_prefix('#')?.trim_start().strip_prefix("part")?.trim_start();
    let (num, answer) = rest.split_once(':')?;
    Some((num.trim().parse().ok()?, answer.trim().to_string()))
}

/// Parse the edited file into a user sample. Its parts are exactly the `# part N:` headers.
/// Errors when the `---` separator was removed or no part header is left.
pub fn parse_sample(text: &str) -> Result<Sample, String> {
    let text = text.replace("\r\n", "\n");
    let mut expected = BTreeMap::new();
    let mut lines = text.split_inclusive('\n');
    let mut found = false;
    for line in lines.by_ref() {
        let l = line.trim_end_matches('\n').trim();
        if l == "---" {
            found = true;
            break;
        }
        if let Some((part, answer)) = part_header(l) {
            expected.insert(part, answer);
        }
    }
    if !found {
        return Err("the \"---\" separator line is missing; sample not saved".into());
    }
    if expected.is_empty() {
        return Err("no \"# part N:\" line left; sample not saved (use x to remove it)".into());
    }
    let mut input: String = lines.collect();
    if !input.is_empty() && !input.ends_with('\n') {
        input.push('\n');
    }
    Ok(Sample { input, expected, source: SampleSource::User, replaces: None })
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

    #[test]
    fn round_trip() {
        let puzzle = PuzzleId::aoc(2025, 1);
        let s = Sample::new("1\n2\n", SampleSource::Extracted).with(1, "3").with(2, "");
        let text = format_sample(&puzzle, &s);
        assert!(text.contains("\n# part 1: 3\n# part 2:\n---\n1\n2\n"), "{text}");
        let back = parse_sample(&text).unwrap();
        assert_eq!(back.input, "1\n2\n");
        assert_eq!(back.expected_for(1), Some("3"));
        assert!(back.applies(2));
        assert_eq!(back.expected_for(2), None, "empty = unknown");
        assert_eq!(back.source, SampleSource::User);
    }

    #[test]
    fn headers_add_and_remove_parts() {
        let puzzle = PuzzleId::aoc(2025, 1);
        let s = Sample::new("x\n", SampleSource::Extracted).with(1, "3");
        // Deleting part 1's header and adding part 2's moves the sample to part 2.
        let text = format_sample(&puzzle, &s).replace("# part 1: 3\n", "#part 2 :  9 \r\n");
        let back = parse_sample(&text).unwrap();
        assert_eq!(back.expected.into_iter().collect::<Vec<_>>(), vec![(2, "9".to_string())]);
        // CRLF, no trailing newline on the input.
        let back = parse_sample("# part 1:\r\n---\r\nx").unwrap();
        assert_eq!((back.input.as_str(), back.expected_for(1), back.applies(1)), ("x\n", None, true));
        // The documentation lines are not headers; without a header nothing is saved.
        assert!(parse_sample(&format_sample(&puzzle, &Sample::new("x\n", SampleSource::User))).is_err());
        assert!(parse_sample("# part 1: 1\nno separator").is_err());
    }
}
