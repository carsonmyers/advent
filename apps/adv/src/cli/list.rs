//! `adv list`: set → puzzle → part → solutions, with ★ for parts solved (per local state).

use super::Ctx;
use super::style::{Tone, enabled, paint_with};
use adv_core::Registry;
use adv_core::state::State;

/// The tree as lines (pure). Registry errors are listed at the end.
pub fn tree_lines(registry: &Registry, state: &State, root: &std::path::Path, color: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut last_set: Option<(String, u32)> = None;
    let mut last_puzzle = None;
    for (part, ids) in &registry.by_part {
        let set_key = (part.puzzle.event.to_string(), part.puzzle.set);
        if last_set.as_ref() != Some(&set_key) {
            let label = if part.puzzle.event.as_str() == adv_core::EventId::AOC {
                part.puzzle.set.to_string()
            } else {
                format!("{} {}", part.puzzle.event, part.puzzle.set)
            };
            out.push(paint_with(color, Tone::Heading, &label));
            last_set = Some(set_key);
            last_puzzle = None;
        }
        if last_puzzle.as_ref() != Some(&part.puzzle) {
            out.push(format!("  day {:02}", part.puzzle.puzzle));
            last_puzzle = Some(part.puzzle.clone());
        }
        let star = if state.is_solved(part) { paint_with(color, Tone::Star, "★") } else { " ".into() };
        let sols: Vec<String> = ids
            .iter()
            .filter_map(|id| registry.get(id))
            .map(|s| match s.language() {
                Some(l) => format!("{} {}", s.name(), paint_with(color, Tone::Dim, &format!("({l})"))),
                None => s.name().to_string(),
            })
            .collect();
        out.push(format!("    part {} {star}  {}", part.part, sols.join(", ")));
    }
    if registry.by_part.is_empty() {
        out.push("No solutions found.".into());
    }
    if !registry.errors.is_empty() {
        out.push(String::new());
        out.push(paint_with(color, Tone::Bad, &format!("{} problem(s):", registry.errors.len())));
        for (path, msg) in &registry.errors {
            let shown = path.strip_prefix(root).unwrap_or(path);
            out.push(format!("  {}: {msg}", shown.display()));
        }
    }
    out
}

pub fn run(ctx: &Ctx) -> anyhow::Result<()> {
    for l in tree_lines(&ctx.registry, &ctx.state, &ctx.project.root, enabled()) {
        println!("{l}");
    }
    if ctx.registry.by_part.is_empty() {
        let roots: Vec<String> = ctx.project.solution_roots().iter().map(|r| r.display().to_string()).collect();
        if roots.is_empty() {
            println!(
                "No solution directories configured ({}). Add one with `adv config add-dir <DIR>`.",
                ctx.project.config_path().display()
            );
        } else {
            println!("Searched: {}. Create one with `adv new`.", roots.join(", "));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use adv_core::Manifest;
    use adv_core::state::{Submission, SubmissionResult};
    use std::path::PathBuf;

    #[test]
    fn tree() {
        let root = std::env::temp_dir().join("adv-list-test");
        let m = |name: &str, day: u32| {
            Manifest::parse(
                &format!(
                    "name = \"{name}\"\nlanguage = \"go\"\n[run]\ncommand = [\"x\"]\n[[solves]]\nyear = 2024\nday = {day}\nparts = [1, 2]\n"
                ),
                name,
            )
        };
        let items: Vec<(PathBuf, _)> = vec![
            (root.join("a"), m("fast", 1)),
            (root.join("b"), m("slow", 1)),
            (root.join("c"), m("other", 2)),
            (root.join("d"), Manifest::parse("broken", "d/adv.toml")),
        ];
        let reg = Registry::from_manifests(&root, items);
        let mut st = State::default();
        st.record_submission(
            &adv_core::PuzzleId::aoc(2024, 1).part(1),
            Submission { answer: "1".into(), at: chrono::Utc::now(), result: SubmissionResult::Correct },
        );
        let lines = tree_lines(&reg, &st, &root, false);
        assert_eq!(lines[0], "2024");
        assert_eq!(lines[1], "  day 01");
        assert_eq!(lines[2], "    part 1 ★  fast (go), slow (go)");
        assert_eq!(lines[3], "    part 2    fast (go), slow (go)");
        assert_eq!(lines[4], "  day 02");
        assert!(lines.iter().any(|l| l.contains("1 problem(s):")), "{lines:?}");
    }
}
