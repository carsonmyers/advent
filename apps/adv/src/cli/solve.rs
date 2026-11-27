//! `adv solve [--submit]` and `adv submit [ANSWER] [--yes]`.
//!
//! The last real-run answer per part is kept in `.adv/cli-last.toml` (owned by the CLI, since
//! `State` belongs to adv-core); `adv submit` without an answer uses it.

use super::output::{print_scene, status_problem, stream_run};
use super::style::{Tone, paint};
use super::target::{remember, resolve_part, resolve_run};
use super::{Ctx, Exit, interactive, part_label};
use adv_core::cursor::next_part;
use adv_core::provider::{Hint, Provider, SubmitOutcome};
use adv_core::run::{RunInput, RunRequest, Runner};
use adv_core::state::{Submission, SubmissionResult};
use adv_core::verdict::{Expected, Verdict, judge};
use adv_core::{PartRef, Project};
use adv_protocol::InputKind;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

pub const LAST_FILE: &str = "cli-last.toml";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LastAnswer {
    pub answer: String,
    pub solution: String,
    pub at: DateTime<Utc>,
}

/// `.adv/cli-last.toml`: part key (`aoc/2025/03#1`) → last real-run answer.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LastAnswers {
    pub answers: BTreeMap<String, LastAnswer>,
}

impl LastAnswers {
    pub fn path(project: &Project) -> PathBuf {
        project.adv_dir().join(LAST_FILE)
    }
    pub fn load(project: &Project) -> Self {
        std::fs::read_to_string(Self::path(project)).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default()
    }
    pub fn save(&self, project: &Project) -> anyhow::Result<()> {
        std::fs::write(Self::path(project), toml::to_string_pretty(self)?)?;
        Ok(())
    }
}

/// What is known about the real answer: the submission history plus the accepted answer shown
/// on a *cached* description page (never fetched just for this).
pub fn expected_real(ctx: &Ctx, part: &PartRef) -> Expected {
    let mut e = ctx.state.expected_real(part);
    if e.correct.is_none() {
        let cached = ctx.provider.day_cache_dir(&part.puzzle).join("description.html");
        if cached.exists()
            && let Ok(d) = ctx.rt.block_on(ctx.provider.description(&part.puzzle, false))
            && let Some(a) = d.parts.iter().find(|p| p.part == part.part).and_then(|p| p.answer.clone())
        {
            e.correct = Some(a);
        }
    }
    e
}

pub fn run(ctx: &mut Ctx, submit: bool) -> anyhow::Result<()> {
    let Some((part, solution)) = resolve_run(ctx)? else { return Ok(()) };
    let input = ctx
        .rt
        .block_on(ctx.provider.input(&part.puzzle))
        .map_err(|e| anyhow::Error::from(e).context(format!("could not get the input for {}", part_label(&part))))?;
    remember(ctx, &part, &solution.id)?;
    let verbosity = ctx.verbosity(ctx.project.config.real_verbosity);
    let render = ctx.target.verbose >= 2;
    println!("{} {} · {} · real input", paint(Tone::Bold, "▶"), paint(Tone::Bold, solution.name()), part_label(&part));
    let req = RunRequest {
        solution: solution.clone(),
        part: part.clone(),
        input: RunInput { kind: InputKind::Real, sample_index: None, text: input },
        verbosity,
        skip_build: false,
        timeout: None,
    };
    let runner = Runner::new(ctx.project.root.clone());
    // `Runner::start` spawns on the current runtime, so call it inside `block_on`.
    let (outcome, timeline) = ctx.rt.block_on(async { stream_run(runner.start(req), render).await });
    if let Some(tl) = &timeline {
        print_scene(tl);
    }
    let took = super::output::fmt_duration(outcome.duration);
    if let Some(problem) = status_problem(&outcome.status) {
        println!("{} {problem} ({took})", paint(Tone::Bad, "error:"));
        return Err(Exit(1).into());
    }
    let Some(answer) = outcome.answer.clone().filter(|a| !a.trim().is_empty()) else {
        println!("{} the solution printed no answer ({took})", paint(Tone::Bad, "error:"));
        return Err(Exit(1).into());
    };
    println!("answer: {}  {}", paint(Tone::Bold, &answer), paint(Tone::Dim, &format!("({took})")));
    let mut last = LastAnswers::load(&ctx.project);
    last.answers.insert(
        part.to_string(),
        LastAnswer { answer: answer.clone(), solution: solution.id.to_string(), at: Utc::now() },
    );
    if let Err(e) = last.save(&ctx.project) {
        tracing::warn!(error = %e, "could not save {LAST_FILE}");
    }
    submit_answer(ctx, &part, &answer, !submit)
}

/// `adv submit [ANSWER] [--yes]`
pub fn submit_verb(ctx: &mut Ctx, answer: Option<String>, yes: bool) -> anyhow::Result<()> {
    let part = resolve_part(ctx)?;
    let answer = match answer {
        Some(a) => a,
        None => {
            let last = LastAnswers::load(&ctx.project);
            let Some(l) = last.answers.get(&part.to_string()) else {
                anyhow::bail!(
                    "no answer recorded for {}; run `adv solve` first or pass the answer: `adv submit ANSWER`",
                    part_label(&part)
                );
            };
            println!(
                "Using the last real-run answer {} (from {}, {}).",
                paint(Tone::Bold, &l.answer),
                l.solution,
                l.at.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M")
            );
            l.answer.clone()
        }
    };
    let answer = answer.trim().to_string();
    if answer.is_empty() {
        anyhow::bail!("the answer is empty");
    }
    ctx.state.cursor = Some(part.clone());
    ctx.save_state()?;
    submit_answer(ctx, &part, &answer, !yes)
}

/// Local judgement before submitting. `Ok(true)` = may submit.
fn precheck(verdict: &Verdict, answer: &str) -> anyhow::Result<bool> {
    match verdict {
        Verdict::Pass => {
            println!("{} {answer} is the accepted answer.", paint(Tone::Good, "✓"));
            Ok(false)
        }
        Verdict::Fail { expected } => {
            println!("{} {answer} is wrong: the accepted answer is {expected}.", paint(Tone::Bad, "✗"));
            Err(Exit(1).into())
        }
        Verdict::KnownWrong { reason } => {
            println!("{} not submitting {answer}: {reason}.", paint(Tone::Bad, "✗"));
            Err(Exit(1).into())
        }
        Verdict::NoAnswer => anyhow::bail!("no answer to submit"),
        Verdict::Unknown => Ok(true),
    }
}

/// Judge, confirm (when `ask`), submit, record and report. Known-wrong answers are never sent.
pub fn submit_answer(ctx: &mut Ctx, part: &PartRef, answer: &str, ask: bool) -> anyhow::Result<()> {
    let expected = expected_real(ctx, part);
    let verdict = judge(Some(answer), &expected);
    if !precheck(&verdict, answer)? {
        if verdict == Verdict::Pass && !ctx.state.is_solved(part) {
            ctx.state.solved.insert(part.to_string(), answer.to_string());
            ctx.save_state()?;
        }
        return Ok(());
    }
    if ask {
        if !interactive() {
            println!(
                "Not submitting (no terminal to confirm). Run `adv submit --yes` or `adv solve --submit` to send {answer}."
            );
            return Ok(());
        }
        let q = format!("Submit {answer} for {}?", part_label(part));
        if !inquire::Confirm::new(&q).with_default(false).prompt()? {
            println!("Not submitted. `adv submit` sends it later.");
            return Ok(());
        }
    }
    let outcome = ctx
        .rt
        .block_on(ctx.provider.submit(part, answer))
        .map_err(|e| anyhow::Error::from(e).context("submitting failed"))?;
    ctx.state.record_submission(
        part,
        Submission { answer: answer.to_string(), at: Utc::now(), result: submission_result(&outcome) },
    );
    let msg = outcome_message(&outcome, answer);
    let ok = outcome == SubmitOutcome::Correct;
    println!("{msg}");
    if ok {
        let next = next_part(part, &ctx.cursor_ctx());
        match &next {
            Some(n) => {
                println!("Next up: {}{}", part_label(n), if n.part == 2 { " (`adv challenge` shows it)" } else { "" });
                ctx.state.cursor = Some(n.clone());
            }
            None => println!("That was the last puzzle of {}. {}", part.puzzle.set, paint(Tone::Star, "★")),
        }
    }
    ctx.save_state()?;
    if ok || outcome == SubmitOutcome::WrongLevel { Ok(()) } else { Err(Exit(1).into()) }
}

pub fn submission_result(o: &SubmitOutcome) -> SubmissionResult {
    match o {
        SubmitOutcome::Correct => SubmissionResult::Correct,
        SubmitOutcome::Wrong { hint: Some(Hint::TooHigh), .. } => SubmissionResult::TooHigh,
        SubmitOutcome::Wrong { hint: Some(Hint::TooLow), .. } => SubmissionResult::TooLow,
        SubmitOutcome::Wrong { hint: None, .. } => SubmissionResult::Wrong,
        SubmitOutcome::RateLimited { .. } => SubmissionResult::RateLimited,
        SubmitOutcome::WrongLevel => SubmissionResult::WrongLevel,
    }
}

fn fmt_wait(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 60 { format!("{}m {:02}s", s / 60, s % 60) } else { format!("{s}s") }
}

/// Human-readable submit outcome (plain text, styled via the global switch).
pub fn outcome_message(o: &SubmitOutcome, answer: &str) -> String {
    match o {
        SubmitOutcome::Correct => format!("{} {answer} is correct!", paint(Tone::Good, "★ That's the right answer:")),
        SubmitOutcome::Wrong { hint, wait } => {
            let h = match hint {
                Some(Hint::TooHigh) => " (too high)",
                Some(Hint::TooLow) => " (too low)",
                None => "",
            };
            let w = wait.map(|w| format!("; wait {} before trying again", fmt_wait(w))).unwrap_or_default();
            format!("{} {answer} is not the right answer{h}{w}.", paint(Tone::Bad, "✗"))
        }
        SubmitOutcome::RateLimited { wait } => {
            let w = wait.map(|w| format!(" Try again in {}.", fmt_wait(w))).unwrap_or_default();
            format!("{} you submitted too recently.{w}", paint(Tone::Warn, "rate limited:"))
        }
        SubmitOutcome::WrongLevel => format!(
            "{} that part is not the current one (already solved, or locked). The description will be refreshed.",
            paint(Tone::Warn, "note:")
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcomes() {
        let wrong = SubmitOutcome::Wrong { hint: Some(Hint::TooHigh), wait: Some(Duration::from_secs(60)) };
        assert_eq!(submission_result(&wrong), SubmissionResult::TooHigh);
        let m = outcome_message(&wrong, "99");
        assert!(m.contains("99 is not the right answer (too high); wait 1m 00s"), "{m}");
        let rl = SubmitOutcome::RateLimited { wait: Some(Duration::from_secs(42)) };
        assert!(outcome_message(&rl, "1").contains("Try again in 42s."));
        assert!(outcome_message(&SubmitOutcome::Correct, "7").contains("7 is correct"));
    }

    #[test]
    fn precheck_never_allows_known_wrong() {
        assert!(precheck(&Verdict::KnownWrong { reason: "x".into() }, "1").is_err());
        assert!(precheck(&Verdict::Fail { expected: "2".into() }, "1").is_err());
        assert!(!precheck(&Verdict::Pass, "1").unwrap());
        assert!(precheck(&Verdict::Unknown, "1").unwrap());
    }

    #[test]
    fn last_answers_roundtrip() {
        let mut l = LastAnswers::default();
        l.answers.insert(
            "aoc/2025/03#1".into(),
            LastAnswer { answer: "5".into(), solution: "s".into(), at: "2025-12-03T05:00:00Z".parse().unwrap() },
        );
        let text = toml::to_string_pretty(&l).unwrap();
        assert_eq!(toml::from_str::<LastAnswers>(&text).unwrap(), l);
    }
}
