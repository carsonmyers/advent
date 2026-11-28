//! `adv check [--watch]`: run the sample inputs and compare with the expected answers.

use super::output::{is_failure, print_scene, stream_run, verdict_line};
use super::style::{Tone, paint};
use super::target::{remember, resolve_run};
use super::{Ctx, Exit, part_label, provider_hint};
use adv_core::provider::Provider;
use adv_core::run::{RunInput, RunRequest, Runner};
use adv_core::samples::{PartSample, SampleSet};
use adv_core::verdict::{Expected, judge};
use adv_core::{PartRef, Project, PuzzleId, Registry, SolutionId, SolutionRef};
use adv_protocol::InputKind;
use adv_provider::aoc::AocProvider;
use adv_watch::{WatchConfig, WatchEvent, Watcher};
use std::path::PathBuf;

/// `.adv/puzzles/<event>/<set>/<puzzle>/samples.toml`
pub fn user_samples_path(project: &Project, id: &PuzzleId) -> PathBuf {
    project.puzzle_dir(&project.puzzles_dir(), id).join("samples.toml")
}

/// Extracted samples from the provider (cached description), or `None` plus a printed hint when
/// the provider can't supply them (not logged in, locked, offline, ...).
pub async fn extracted_samples(provider: &AocProvider, id: &PuzzleId) -> Option<SampleSet> {
    match provider.description(id, false).await {
        Ok(d) => Some(d.samples),
        Err(e) => {
            let mut msg = format!("could not load the puzzle description ({e}); using your own samples only");
            if let Some(h) = provider_hint(&e) {
                msg.push_str(&format!("\n      hint: {h}"));
            }
            eprintln!("{} {msg}", paint(Tone::Warn, "note:"));
            None
        }
    }
}

/// Merge extracted samples with the user's overrides file.
pub fn merged_samples(project: &Project, id: &PuzzleId, extracted: Option<&SampleSet>) -> anyhow::Result<SampleSet> {
    let user = SampleSet::load(&user_samples_path(project, id))?;
    Ok(SampleSet::merged(extracted.unwrap_or(&SampleSet::default()), &user))
}

/// How to add a sample by hand.
pub fn no_samples_help(project: &Project, part: &PartRef) -> String {
    format!(
        "No samples for {}.\nAdd one to {}:\n\n[[sample]]\ninput = \"\"\"\n<sample input>\n\"\"\"\nsource = \"user\"\nexpected = {{ \"{}\" = \"<expected answer>\" }}\n",
        part_label(part),
        user_samples_path(project, &part.puzzle).display(),
        part.part
    )
}

/// Result of one pass over the samples.
#[derive(Debug, Default, Clone, Copy)]
pub struct Summary {
    pub total: usize,
    pub failed: usize,
}

/// Run every sample of `part` in order, printing logs and verdicts.
pub async fn run_samples(
    runner: Runner,
    solution: SolutionRef,
    part: PartRef,
    samples: Vec<PartSample>,
    verbosity: u8,
    render: bool,
) -> Summary {
    println!(
        "{} {} · {} · {} sample(s)",
        paint(Tone::Bold, "▶"),
        paint(Tone::Bold, solution.name()),
        part_label(&part),
        samples.len()
    );
    let mut summary = Summary { total: samples.len(), failed: 0 };
    for (i, sample) in samples.into_iter().enumerate() {
        let req = RunRequest {
            solution: solution.clone(),
            part: part.clone(),
            input: RunInput { kind: InputKind::Sample, sample_index: Some(sample.index), text: sample.input.clone() },
            verbosity,
            skip_build: i > 0,
            timeout: None,
        };
        let (outcome, timeline) = stream_run(runner.start(req), render).await;
        if let Some(tl) = &timeline {
            print_scene(tl);
        }
        let expected = Expected { correct: sample.expected.clone(), ..Default::default() };
        let verdict = judge(outcome.answer.as_deref(), &expected);
        if is_failure(&outcome, &verdict) {
            summary.failed += 1;
        }
        println!("{}", verdict_line(&format!("sample {}", i + 1), &outcome, &verdict, super::style::enabled()));
        // A failed build fails every sample the same way; don't repeat it.
        if outcome.status == adv_core::run::RunStatus::BuildFailed {
            summary.failed = summary.total;
            break;
        }
    }
    let line = if summary.failed == 0 {
        paint(Tone::Good, &format!("all {} sample(s) passed", summary.total))
    } else {
        paint(Tone::Bad, &format!("{} of {} sample(s) failed", summary.failed, summary.total))
    };
    println!("{line}");
    summary
}

pub fn run(ctx: &mut Ctx, watch: bool) -> anyhow::Result<()> {
    let Some((part, solution)) = resolve_run(ctx)? else { return Ok(()) };
    remember(ctx, &part, &solution.id)?;
    let extracted = ctx.rt.block_on(extracted_samples(&ctx.provider, &part.puzzle));
    let verbosity = ctx.verbosity(ctx.project.config.sample_verbosity);
    let render = ctx.target.verbose >= 2;
    let runner = Runner::new(ctx.project.root.clone());

    if !watch {
        let samples = merged_samples(&ctx.project, &part.puzzle, extracted.as_ref())?.for_part(part.part);
        if samples.is_empty() {
            print!("{}", no_samples_help(&ctx.project, &part));
            return Err(Exit(2).into());
        }
        let summary = ctx.rt.block_on(run_samples(runner, solution, part, samples, verbosity, render));
        return if summary.failed > 0 { Err(Exit(1).into()) } else { Ok(()) };
    }

    let roots = ctx.project.discovery_roots(&ctx.state);
    let Ctx { rt, project, registry, .. } = ctx;
    let w = Watch { project, roots: &roots, solution_id: solution.id };
    rt.block_on(watch_loop(w, registry, runner, part, extracted, verbosity, render))
}

enum Next {
    Rerun,
    Ignore,
    Quit,
}

/// What `check --watch` watches: the solution, and where discovery looks when manifests change.
struct Watch<'a> {
    project: &'a Project,
    roots: &'a [std::path::PathBuf],
    solution_id: SolutionId,
}

/// React to one watcher event (re-discovering on manifest changes).
fn on_event(ev: Option<WatchEvent>, w: &Watch, registry: &mut Registry, watcher: &Watcher) -> Next {
    match ev {
        None => Next::Quit,
        Some(WatchEvent::SolutionsChanged(ids)) if ids.contains(&w.solution_id) => Next::Rerun,
        Some(WatchEvent::SolutionsChanged(_)) => Next::Ignore,
        Some(WatchEvent::ManifestsChanged) => {
            *registry = Registry::discover(&w.project.root, w.roots);
            watcher.set_registry(registry.clone());
            Next::Rerun
        }
        Some(WatchEvent::Error(e)) => {
            eprintln!("{} watcher: {e}", paint(Tone::Warn, "note:"));
            Next::Ignore
        }
    }
}

/// `check --watch`: run once, then re-run whenever the solution's files (or any manifest) change.
/// A change during a run cancels it (dropping the run future drops its `RunHandle`, which kills
/// the process tree). Ctrl-C exits cleanly with code 0.
#[allow(clippy::too_many_arguments)]
async fn watch_loop(
    w: Watch<'_>,
    registry: &mut Registry,
    runner: Runner,
    part: PartRef,
    extracted: Option<SampleSet>,
    verbosity: u8,
    render: bool,
) -> anyhow::Result<()> {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
    let config = WatchConfig { roots: w.roots.to_vec(), ..Default::default() };
    let watcher = Watcher::start(config, registry.clone(), tx)?;
    let ctrl_c = tokio::signal::ctrl_c();
    tokio::pin!(ctrl_c);

    let mut pending = true;
    loop {
        if pending {
            pending = false;
            clear_screen();
            if let Some((solution, samples)) = prepare(w.project, registry, &w.solution_id, &part, extracted.as_ref()) {
                let fut = run_samples(runner.clone(), solution, part.clone(), samples, verbosity, render);
                tokio::pin!(fut);
                loop {
                    tokio::select! {
                        _ = &mut fut => break,
                        ev = rx.recv() => match on_event(ev, &w, registry, &watcher) {
                            Next::Quit => return Ok(()),
                            Next::Rerun => {
                                pending = true;
                                break;
                            }
                            Next::Ignore => {}
                        },
                        _ = &mut ctrl_c => return Ok(()),
                    }
                }
            }
            if pending {
                println!("{}", paint(Tone::Dim, "change detected, restarting…"));
                continue;
            }
            println!("{}", paint(Tone::Dim, "watching for changes (Ctrl-C to exit)…"));
        }
        tokio::select! {
            ev = rx.recv() => match on_event(ev, &w, registry, &watcher) {
                Next::Quit => return Ok(()),
                Next::Rerun => pending = true,
                Next::Ignore => {}
            },
            _ = &mut ctrl_c => return Ok(()),
        }
    }
}

/// The current solution and samples for a watch run, or `None` (with a printed reason).
fn prepare(
    project: &Project,
    registry: &Registry,
    solution_id: &SolutionId,
    part: &PartRef,
    extracted: Option<&SampleSet>,
) -> Option<(SolutionRef, Vec<PartSample>)> {
    let Some(solution) = registry.get(solution_id).cloned() else {
        println!("{} {solution_id} is gone (its adv.toml was removed or is broken).", paint(Tone::Warn, "note:"));
        return None;
    };
    let samples = match merged_samples(project, &part.puzzle, extracted) {
        Ok(s) => s.for_part(part.part),
        Err(e) => {
            println!("{} {e}", paint(Tone::Bad, "error:"));
            return None;
        }
    };
    if samples.is_empty() {
        print!("{}", no_samples_help(project, part));
        return None;
    }
    Some((solution, samples))
}

/// Clear the terminal between watch runs (only when stdout is a terminal).
fn clear_screen() {
    use std::io::IsTerminal;
    if std::io::stdout().is_terminal() {
        let _ = crossterm::execute!(
            std::io::stdout(),
            crossterm::terminal::Clear(crossterm::terminal::ClearType::All),
            crossterm::cursor::MoveTo(0, 0)
        );
    }
}
