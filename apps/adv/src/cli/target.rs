//! Target resolution for puzzle verbs: `-y/-d/-p/-s` + cursor → (part, solution).

use super::style::{Tone, paint};
use super::{Ctx, interactive, part_label};
use adv_core::cursor::{Resolution, TargetQuery, resolve};
use adv_core::{PartRef, SolutionId, SolutionRef};

pub fn query(ctx: &Ctx) -> anyhow::Result<TargetQuery> {
    let t = &ctx.target;
    if let Some(p) = t.part
        && !(1..=2).contains(&p)
    {
        anyhow::bail!("part must be 1 or 2 (got {p})");
    }
    if let Some(d) = t.day
        && d == 0
    {
        anyhow::bail!("day must be 1 or more");
    }
    Ok(TargetQuery { event: None, set: t.year, puzzle: t.day, part: t.part, solution_name: t.solution.clone() })
}

pub fn resolution(ctx: &Ctx) -> anyhow::Result<Resolution> {
    Ok(resolve(&query(ctx)?, &ctx.registry, &ctx.state, &ctx.cursor_ctx()))
}

/// The targeted part, whatever the solution situation (for `challenge`, `fetch`, `submit`, ...).
pub fn resolve_part(ctx: &Ctx) -> anyhow::Result<PartRef> {
    match resolution(ctx)? {
        Resolution::Run { part, .. } | Resolution::Choose { part, .. } | Resolution::NoSolution { part } => Ok(part),
        Resolution::Nothing => anyhow::bail!(nothing_message()),
    }
}

fn nothing_message() -> &'static str {
    "could not tell which puzzle you mean; pass -y YEAR -d DAY (no cursor, no solutions, and AoC is not running today)"
}

/// The part and solution to run. `Ok(None)` means nothing to run (e.g. the user scaffolded a new
/// solution instead, or declined).
pub fn resolve_run(ctx: &mut Ctx) -> anyhow::Result<Option<(PartRef, SolutionRef)>> {
    match resolution(ctx)? {
        Resolution::Run { part, solution } => Ok(Some((part, get(ctx, &solution)?))),
        Resolution::Choose { part, candidates, preselect } => {
            let picked = choose(ctx, &part, &candidates, preselect.as_ref())?;
            Ok(Some((part, get(ctx, &picked)?)))
        }
        Resolution::NoSolution { part } => {
            println!("No solution for {} yet.", part_label(&part));
            if !interactive() {
                println!(
                    "{} create one with `adv new -y {} -d {}`",
                    paint(Tone::Info, "hint:"),
                    part.puzzle.set,
                    part.puzzle.puzzle
                );
                return Err(super::Exit(1).into());
            }
            let yes = inquire::Confirm::new("Scaffold a new solution now?").with_default(true).prompt()?;
            if yes {
                super::new::scaffold_flow(ctx, None, None, None, Some(part.puzzle.clone()))?;
            }
            Ok(None)
        }
        Resolution::Nothing => anyhow::bail!(nothing_message()),
    }
}

fn get(ctx: &Ctx, id: &SolutionId) -> anyhow::Result<SolutionRef> {
    ctx.registry.get(id).cloned().ok_or_else(|| anyhow::anyhow!("solution {id} vanished from the registry"))
}

/// "name (language) — id"
pub fn solution_label(s: &SolutionRef) -> String {
    match s.language() {
        Some(l) => format!("{} ({l}) — {}", s.name(), s.id),
        None => format!("{} — {}", s.name(), s.id),
    }
}

fn choose(
    ctx: &Ctx,
    part: &PartRef,
    candidates: &[SolutionId],
    preselect: Option<&SolutionId>,
) -> anyhow::Result<SolutionId> {
    let refs: Vec<&SolutionRef> = candidates.iter().filter_map(|c| ctx.registry.get(c)).collect();
    if let Some(name) = &ctx.target.solution {
        eprintln!("{} no solution named {name:?} for {}", paint(Tone::Warn, "note:"), part_label(part));
    }
    if !interactive() {
        let names: Vec<String> = refs.iter().map(|s| format!("  {}", solution_label(s))).collect();
        anyhow::bail!("{} has several solutions; pick one with -s NAME:\n{}", part_label(part), names.join("\n"));
    }
    let labels: Vec<String> = refs.iter().map(|s| solution_label(s)).collect();
    let start = preselect.and_then(|p| candidates.iter().position(|c| c == p)).unwrap_or(0);
    let picked = inquire::Select::new(&format!("Which solution for {}?", part_label(part)), labels.clone())
        .with_starting_cursor(start)
        .prompt()?;
    let idx = labels.iter().position(|l| *l == picked).unwrap_or(0);
    Ok(refs[idx].id.clone())
}

/// Remember the cursor and the last-used solution, and persist the state.
pub fn remember(ctx: &mut Ctx, part: &PartRef, solution: &SolutionId) -> anyhow::Result<()> {
    ctx.state.cursor = Some(part.clone());
    ctx.state.set_last_solution(part, solution.clone());
    ctx.save_state()
}
