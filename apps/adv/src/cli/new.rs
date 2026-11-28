//! `adv new [TEMPLATE] [--name NAME] [--location DIR]`: scaffold a solution from
//! `templates/<TEMPLATE>/` into `<DIR>/<NAME>`.
//!
//! Missing values are prompted for on a terminal; without one, defaults are used: the template
//! and location used last (else the configured default folder), the cursor's puzzle, parts
//! `[1, 2]` and a name like `2025-day03`/`2025-day03part2`. The new solution is remembered, so it
//! is found wherever it lives.

use super::style::{Tone, paint};
use super::target::resolve_part;
use super::{Ctx, interactive, puzzle_label};
use adv_core::PuzzleId;
use adv_core::scaffold::{ScaffoldRequest, default_name, list_templates, scaffold};
use std::path::PathBuf;

pub fn run(
    ctx: &mut Ctx,
    template: Option<String>,
    name: Option<String>,
    location: Option<PathBuf>,
) -> anyhow::Result<PathBuf> {
    let default = resolve_part(ctx).ok().map(|p| p.puzzle);
    scaffold_flow(ctx, template, name, location, default)
}

/// Parse "1,2" / "1 2" / "2" into a sorted, deduplicated part list (1 and 2 only).
pub fn parse_parts(s: &str) -> anyhow::Result<Vec<u8>> {
    let mut parts: Vec<u8> = Vec::new();
    for tok in s.split(|c: char| c == ',' || c.is_whitespace()).filter(|t| !t.is_empty()) {
        let p: u8 = tok.parse().map_err(|_| anyhow::anyhow!("not a part number: {tok:?}"))?;
        if !(1..=2).contains(&p) {
            anyhow::bail!("parts must be 1 and/or 2 (got {p})");
        }
        parts.push(p);
    }
    parts.sort_unstable();
    parts.dedup();
    if parts.is_empty() {
        anyhow::bail!("no parts given");
    }
    Ok(parts)
}

/// The shared scaffolding flow (also offered by `check`/`solve` when a puzzle has no solution).
pub fn scaffold_flow(
    ctx: &mut Ctx,
    template: Option<String>,
    name: Option<String>,
    location: Option<PathBuf>,
    default_puzzle: Option<PuzzleId>,
) -> anyhow::Result<PathBuf> {
    let templates = list_templates(&ctx.project);
    if templates.is_empty() {
        anyhow::bail!("no templates found in {}", ctx.project.templates_dir().display());
    }
    let tty = interactive();
    let template = match template {
        Some(t) if templates.contains(&t) => t,
        Some(t) => anyhow::bail!("unknown template {t:?}; available: {}", templates.join(", ")),
        None if templates.len() == 1 => templates[0].clone(),
        None if tty => {
            let last = ctx.state.last_template.as_ref().and_then(|t| templates.iter().position(|x| x == t));
            inquire::Select::new("Template:", templates.clone()).with_starting_cursor(last.unwrap_or(0)).prompt()?
        }
        None => match &ctx.state.last_template {
            Some(t) if templates.contains(t) => t.clone(),
            _ => anyhow::bail!("pick a template: `adv new <TEMPLATE>` (available: {})", templates.join(", ")),
        },
    };
    if let Some(n) = &name {
        check_name(n)?;
    }

    let year = ctx.target.year.or(default_puzzle.as_ref().map(|p| p.set));
    let day = ctx.target.day.or(default_puzzle.as_ref().map(|p| p.puzzle));
    let (year, day) = if tty && (ctx.target.year.is_none() || ctx.target.day.is_none()) {
        let y = prompt_num("Year:", year)?;
        let d = prompt_num("Day:", day)?;
        (y, d)
    } else {
        match (year, day) {
            (Some(y), Some(d)) => (y, d),
            _ => anyhow::bail!("which puzzle? pass -y YEAR -d DAY"),
        }
    };
    let parts = if tty {
        let s = inquire::Text::new("Parts:").with_default("1,2").prompt()?;
        parse_parts(&s)?
    } else {
        vec![1, 2]
    };
    let name = match name {
        Some(n) => n,
        None => {
            let suggested = default_name(year, day, &parts, 2);
            if tty { inquire::Text::new("Solution name:").with_default(&suggested).prompt()? } else { suggested }
        }
    };
    let name = check_name(&name)?;
    let parent = match location {
        Some(dir) => dir,
        None => {
            let default = ctx.project.new_solution_parent(&ctx.state);
            match (tty, default) {
                (true, d) => {
                    let shown = d.map(|d| d.display().to_string()).unwrap_or_default();
                    PathBuf::from(inquire::Text::new("Location (parent folder):").with_default(&shown).prompt()?)
                }
                (false, Some(d)) => d,
                (false, None) => anyhow::bail!(
                    "where? pass --location DIR, or set a default with `adv config add-dir <DIR>` ({})",
                    ctx.project.config_path().display()
                ),
            }
        }
    };
    let parent = adv_core::config::expand_home(&parent.to_string_lossy());
    let parent = if parent.is_absolute() { parent } else { std::env::current_dir()?.join(parent) };

    let id = PuzzleId::aoc(year, day);
    let input = ctx.provider.day_cache_dir(&id).join("input.txt");
    let parse_hint = std::fs::read_to_string(&input).ok().map(|t| adv_core::shape::sniff(&t).hint().to_string());
    let req = ScaffoldRequest {
        template: template.clone(),
        name: name.clone(),
        event: id.event.to_string(),
        year,
        day,
        parts,
        dest: Some(parent.join(&name)),
        parse_hint: parse_hint.clone(),
    };
    let dir = scaffold(&ctx.project, &req)?;
    ctx.state.record_scaffold(&template, &dir);
    ctx.save_state()?;
    let shown = dir.strip_prefix(&ctx.project.root).unwrap_or(&dir);
    println!("{} {} ({template}) for {} in {}", paint(Tone::Good, "created"), name, puzzle_label(&id), shown.display());
    if let Some(h) = parse_hint {
        println!("{}", paint(Tone::Dim, &format!("input looks like: {h}")));
    }
    println!("next: edit the solution, add samples if needed, then run `adv check -y {year} -d {day}`");
    ctx.rediscover();
    Ok(dir)
}

/// Trimmed, non-empty, no path separators.
fn check_name(name: &str) -> anyhow::Result<String> {
    let name = name.trim();
    if name.is_empty() || name.contains(['/', '\\']) {
        anyhow::bail!("invalid solution name {name:?}");
    }
    Ok(name.to_string())
}

fn prompt_num(label: &str, default: Option<u32>) -> anyhow::Result<u32> {
    let mut p = inquire::CustomType::<u32>::new(label);
    if let Some(d) = default {
        p = p.with_default(d);
    }
    Ok(p.prompt()?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_parsing() {
        assert_eq!(parse_parts("1,2").unwrap(), vec![1, 2]);
        assert_eq!(parse_parts(" 2 1 2").unwrap(), vec![1, 2]);
        assert_eq!(parse_parts("2").unwrap(), vec![2]);
        assert!(parse_parts("3").is_err());
        assert!(parse_parts("").is_err());
        assert!(parse_parts("x").is_err());
    }
}
