//! `adv fetch`: download (or confirm cached) description and input, and summarize them.

use super::style::{Tone, paint};
use super::target::resolve_part;
use super::{Ctx, puzzle_label};
use adv_core::provider::Provider;
use adv_core::samples::SampleSet;

/// "part 1: 2 sample(s) (expected 143, ?)"
pub fn samples_summary(set: &SampleSet) -> Vec<String> {
    (1..=2u8)
        .map(|p| {
            let s = set.for_part(p);
            let exp: Vec<&str> = s.iter().map(|x| x.expected.as_deref().unwrap_or("?")).collect();
            if s.is_empty() {
                format!("part {p}: no samples")
            } else {
                format!("part {p}: {} sample(s) (expected {})", s.len(), exp.join(", "))
            }
        })
        .collect()
}

pub fn run(ctx: &mut Ctx) -> anyhow::Result<()> {
    let id = resolve_part(ctx)?.puzzle;
    let mut failed = None;
    match ctx.rt.block_on(ctx.provider.description(&id, true)) {
        Ok(d) => {
            println!("{} {} — {}", paint(Tone::Good, "description"), puzzle_label(&id), d.title);
            let solved: Vec<String> = d
                .parts
                .iter()
                .map(|p| match &p.answer {
                    Some(a) => format!("part {} (answer {a})", p.part),
                    None => format!("part {}", p.part),
                })
                .collect();
            println!("  visible: {}", solved.join(", "));
            let merged = super::check::merged_samples(&ctx.project, &id, Some(&d.samples))?;
            for l in samples_summary(&merged) {
                println!("  {l}");
            }
        }
        Err(e) => {
            eprintln!("{} description: {e}", paint(Tone::Bad, "error:"));
            failed = Some(e);
        }
    }
    match ctx.rt.block_on(ctx.provider.input(&id)) {
        Ok(input) => {
            let shape = adv_core::shape::sniff(&input);
            println!(
                "{} {} bytes, {} line(s): {}",
                paint(Tone::Good, "input"),
                input.len(),
                input.lines().count(),
                shape.describe()
            );
        }
        Err(e) => {
            eprintln!("{} input: {e}", paint(Tone::Bad, "error:"));
            failed = Some(e);
        }
    }
    match failed {
        Some(e) => Err(anyhow::Error::from(e).context(format!("fetching {} was incomplete", puzzle_label(&id)))),
        None => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use adv_core::samples::{Sample, SampleSource};

    #[test]
    fn summary() {
        let set = SampleSet {
            part1: vec![
                Sample { input: "a".into(), expected: Some("1".into()), source: SampleSource::Extracted },
                Sample { input: "b".into(), expected: None, source: SampleSource::User },
            ],
            part2: vec![],
        };
        assert_eq!(samples_summary(&set), vec!["part 1: 2 sample(s) (expected 1, ?)", "part 2: no samples"]);
    }
}
