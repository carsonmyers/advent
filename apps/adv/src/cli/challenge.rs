//! `adv challenge [--sample]`: the puzzle description rendered for the terminal.

use super::check::{merged_samples, user_samples_path};
use super::render::doc_to_string;
use super::style::{Tone, enabled, paint, paint_with};
use super::target::resolve_part;
use super::{Ctx, puzzle_label};
use adv_core::provider::{Provider, PuzzleDescription};
use adv_core::samples::{SampleSet, SampleSource};
use std::io::IsTerminal;

/// Wrap width: the terminal width (capped at 100 for readability) or 80 when not a terminal.
pub fn wrap_width() -> usize {
    if std::io::stdout().is_terminal()
        && let Ok((w, _)) = crossterm::terminal::size()
    {
        return (w as usize).saturating_sub(1).clamp(20, 100);
    }
    80
}

/// The full description as text (pure).
pub fn render_description(d: &PuzzleDescription, url: &str, width: usize, color: bool) -> String {
    let mut s = String::new();
    s.push_str(&paint_with(color, Tone::Heading, &format!("{} — {}", puzzle_label(&d.id), d.title)));
    s.push('\n');
    s.push_str(&paint_with(color, Tone::Dim, url));
    s.push_str("\n\n");
    for p in &d.parts {
        s.push_str(&doc_to_string(&p.doc, width, color));
        if let Some(a) = &p.answer {
            s.push('\n');
            s.push_str(&format!("Your puzzle answer was {}.", paint_with(color, Tone::CodeEm, a)));
            s.push('\n');
        }
        s.push('\n');
    }
    if d.parts.len() == 1 {
        s.push_str(&paint_with(color, Tone::Dim, "Part 2 locked until part 1 is solved."));
        s.push('\n');
    }
    s
}

/// Samples and expected answers as text (pure).
pub fn render_samples(set: &SampleSet, color: bool) -> String {
    let mut s = String::new();
    for part in 1..=2u8 {
        for (i, sample) in set.for_part(part).iter().enumerate() {
            let src = match sample.source {
                SampleSource::Extracted => "extracted",
                SampleSource::User => "user",
            };
            let exp =
                sample.expected.as_deref().map(|e| paint_with(color, Tone::CodeEm, e)).unwrap_or_else(|| "?".into());
            s.push_str(&paint_with(color, Tone::Bold, &format!("Part {part} · sample {} ({src})", i + 1)));
            s.push_str(&format!("  expected: {exp}\n"));
            for line in sample.input.trim_end_matches('\n').split('\n') {
                s.push_str(&paint_with(color, Tone::Dim, "  │ "));
                s.push_str(line.strip_suffix('\r').unwrap_or(line));
                s.push('\n');
            }
            s.push('\n');
        }
    }
    s
}

pub fn run(ctx: &mut Ctx, sample: bool) -> anyhow::Result<()> {
    let id = resolve_part(ctx)?.puzzle;
    let fetched = ctx.rt.block_on(ctx.provider.description(&id, false));
    if sample {
        let extracted = match &fetched {
            Ok(d) => Some(&d.samples),
            Err(e) => {
                eprintln!(
                    "{} could not load the description ({e}); showing your own samples only",
                    paint(Tone::Warn, "note:")
                );
                None
            }
        };
        let set = merged_samples(&ctx.project, &id, extracted)?;
        if set.part1.is_empty() && set.part2.is_empty() {
            println!(
                "No samples for {}. Add your own in {}.",
                puzzle_label(&id),
                user_samples_path(&ctx.project, &id).display()
            );
        } else {
            print!("{}", render_samples(&set, enabled()));
        }
        return Ok(());
    }
    let d = fetched.map_err(|e| anyhow::Error::from(e).context(format!("could not load {}", puzzle_label(&id))))?;
    print!("{}", render_description(&d, &ctx.provider.web_url(&id), wrap_width(), enabled()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use adv_core::PuzzleId;
    use adv_core::doc::{Block, Doc, Inline};
    use adv_core::provider::PartDescription;
    use adv_core::samples::Sample;

    fn desc(parts: usize) -> PuzzleDescription {
        let doc = Doc { blocks: vec![Block::Para { inlines: vec![Inline::Text { text: "Count sheep.".into() }] }] };
        PuzzleDescription {
            id: PuzzleId::aoc(2015, 1),
            title: "Counting Sheep".into(),
            parts: (1..=parts as u8)
                .map(|p| PartDescription {
                    part: p,
                    doc: doc.clone(),
                    answer: (p == 1 && parts == 2).then(|| "7".into()),
                })
                .collect(),
            samples: SampleSet::default(),
            fetched_at: chrono::Utc::now(),
        }
    }

    #[test]
    fn locked_part_two_note() {
        let s = render_description(&desc(1), "https://x/2015/day/1", 80, false);
        assert!(s.starts_with("2015 day 1 — Counting Sheep\nhttps://x/2015/day/1\n\nCount sheep.\n"));
        assert!(s.contains("Part 2 locked until part 1 is solved."));
        let s = render_description(&desc(2), "u", 80, false);
        assert!(!s.contains("locked"));
        assert!(s.contains("Your puzzle answer was 7."));
        assert!(!s.contains('\u{1b}'));
    }

    #[test]
    fn samples_text() {
        let set = SampleSet {
            part1: vec![Sample { input: "1\n2\n".into(), expected: Some("3".into()), source: SampleSource::User }],
            part2: vec![],
        };
        assert_eq!(render_samples(&set, false), "Part 1 · sample 1 (user)  expected: 3\n  │ 1\n  │ 2\n\n");
    }
}
