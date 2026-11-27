//! Run batches: one task runs a list of inputs for one (part, solution) in order and folds the
//! runner's events into the session's [`RunRecord`]s.
//!
//! **Event coalescing.** Lifecycle events (`Started`, `BuildFinished`, `Spawned`, `Truncated`,
//! `Finished`) are forwarded one-to-one as [`Event::Run`]. Output events (`Line`, `Stderr`,
//! `BuildOutput`) are applied to the record but *not* forwarded individually: instead the task
//! emits [`Event::SessionChanged`] at most every [`THROTTLE`] while output keeps arriving (and
//! once more when it stops). Events that are already queued are applied in one batch under a
//! single session lock.

use crate::engine::{Inner, lock};
use crate::{Event, InputKindKey, LogLine, RunKey};
use adv_core::run::{RunEvent, RunInput, RunOutcome, RunRequest, RunStatus};
use adv_core::verdict::{Expected, judge};
use adv_core::{PartRef, SolutionRef};
use adv_protocol::{Line, Message};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::watch;
use tokio::time::Instant;

/// Minimum spacing of coalesced `SessionChanged` events for run output.
pub(crate) const THROTTLE: Duration = Duration::from_millis(30);
/// Max runner events folded in under one lock.
const MAX_BATCH: usize = 4096;

pub(crate) struct RunItem {
    pub key: RunKey,
    pub text: String,
    /// `Some` for samples; `None` = real input (judged against the state at finish time).
    pub expected: Option<Expected>,
}

pub(crate) async fn batch(
    inner: Arc<Inner>,
    part: PartRef,
    sol: SolutionRef,
    items: Vec<RunItem>,
    generation: u64,
    mut cancel: watch::Receiver<bool>,
    verbosity: u8,
) {
    let keys: Vec<RunKey> = items.iter().map(|i| i.key.clone()).collect();
    let mut built = sol.manifest.build.is_none();
    let mut cancelled = false;
    for (n, item) in items.into_iter().enumerate() {
        if cancelled || *cancel.borrow() {
            cancelled = true;
            mark_cancelled(&inner, &part, &item.key, generation);
            continue;
        }
        let req = RunRequest {
            solution: sol.clone(),
            part: part.clone(),
            input: RunInput {
                kind: item.key.input.kind(),
                sample_index: match item.key.input {
                    InputKindKey::Sample(i) => Some(i),
                    InputKindKey::Real => None,
                },
                text: item.text,
            },
            verbosity,
            // Build once per batch: later inputs reuse the first build.
            skip_build: n > 0 && built,
            timeout: None,
        };
        let mut handle = inner.runner.start(req);
        let mut sink = Sink {
            inner: &inner,
            part: &part,
            key: &item.key,
            generation,
            expected: item.expected,
            dirty: false,
            last_emit: Instant::now() - THROTTLE,
            build_ok: false,
        };
        let mut kill_sent = false;
        loop {
            let deadline = sink.last_emit + THROTTLE;
            tokio::select! {
                biased;
                r = cancel.changed(), if !kill_sent => {
                    if r.is_err() || *cancel.borrow() {
                        handle.cancel();
                        kill_sent = true;
                        cancelled = true;
                    }
                }
                ev = handle.events.recv() => {
                    let Some(ev) = ev else { break };
                    let mut evs = vec![ev];
                    while evs.len() < MAX_BATCH {
                        match handle.events.try_recv() {
                            Ok(e) => evs.push(e),
                            Err(_) => break,
                        }
                    }
                    let finished = evs.iter().any(|e| matches!(e, RunEvent::Finished(_)));
                    sink.apply(evs);
                    if finished {
                        break;
                    }
                }
                _ = tokio::time::sleep_until(deadline), if sink.dirty => sink.flush(),
            }
        }
        sink.flush();
        built |= sink.build_ok;
    }
    inner.batch_done(&part, &keys, generation);
}

/// A queued input of a cancelled batch that never started.
fn mark_cancelled(inner: &Inner, part: &PartRef, key: &RunKey, generation: u64) {
    let Some(slot) = inner.shared.slot(&part.puzzle) else { return };
    let outcome = RunOutcome { status: RunStatus::Cancelled, answer: None, duration: Duration::ZERO };
    {
        let mut g = lock(&slot);
        let sk = (part.part, key.clone());
        if g.gens.get(&sk) != Some(&generation) {
            return;
        }
        let Some(rec) = g.session.runs.get_mut(&sk) else { return };
        rec.running = false;
        rec.outcome = Some(outcome.clone());
    }
    inner.shared.emit(Event::Run { part: part.clone(), key: key.clone(), event: RunEvent::Finished(outcome) });
}

struct Sink<'a> {
    inner: &'a Arc<Inner>,
    part: &'a PartRef,
    key: &'a RunKey,
    generation: u64,
    expected: Option<Expected>,
    dirty: bool,
    last_emit: Instant,
    build_ok: bool,
}

impl Sink<'_> {
    fn flush(&mut self) {
        if self.dirty {
            self.dirty = false;
            self.last_emit = Instant::now();
            self.inner.shared.emit(Event::SessionChanged(self.part.puzzle.clone()));
        }
    }

    fn apply(&mut self, evs: Vec<RunEvent>) {
        let Some(slot) = self.inner.shared.slot(&self.part.puzzle) else { return };
        // Real runs are judged against the state as it is when they finish. Computed before the
        // session lock is taken (lock order: engine state before session).
        let finished = evs.iter().any(|e| matches!(e, RunEvent::Finished(_)));
        let expected = match (&self.expected, finished) {
            (Some(e), _) => Some(e.clone()),
            (None, true) => Some(self.inner.real_expected(self.part)),
            (None, false) => None,
        };
        let mut notable = Vec::new();
        {
            let mut g = lock(&slot);
            let sk = (self.part.part, self.key.clone());
            if g.gens.get(&sk) != Some(&self.generation) {
                return; // superseded by a newer run in this slot
            }
            let Some(rec) = g.session.runs.get_mut(&sk) else { return };
            for ev in evs {
                let forward = match &ev {
                    RunEvent::Started => {
                        rec.running = true;
                        true
                    }
                    RunEvent::BuildOutput(s) => {
                        rec.build_log.push(s.clone());
                        false
                    }
                    RunEvent::BuildFinished { ok, .. } => {
                        if *ok {
                            self.build_ok = true;
                        } else {
                            rec.log.push(LogLine::Error("build failed (see the build log)".into()));
                        }
                        true
                    }
                    RunEvent::Spawned => true,
                    RunEvent::Line(Line::Message(m)) => {
                        match m {
                            Message::Log { level, msg } => {
                                rec.log.push(LogLine::Log { level: *level, msg: msg.clone() })
                            }
                            Message::Error { msg } => rec.log.push(LogLine::Error(msg.clone())),
                            _ => {}
                        }
                        rec.timeline.push(m);
                        false
                    }
                    RunEvent::Line(Line::Text(t)) => {
                        rec.log.push(LogLine::Stdout(t.clone()));
                        false
                    }
                    RunEvent::Line(Line::Invalid { line, .. }) => {
                        rec.log.push(LogLine::Stdout(line.clone()));
                        false
                    }
                    RunEvent::Stderr(s) => {
                        rec.log.push(LogLine::Stderr(s.clone()));
                        false
                    }
                    RunEvent::Truncated { reason } => {
                        rec.log.push(LogLine::Error(format!("output truncated: {reason}")));
                        true
                    }
                    RunEvent::Finished(o) => {
                        if let RunStatus::SpawnFailed(msg) = &o.status {
                            rec.log.push(LogLine::Error(format!("failed to start: {msg}")));
                        }
                        rec.running = false;
                        // Only a process that ran to exit has a meaningful answer.
                        rec.verdict = match (&o.status, &expected) {
                            (RunStatus::Exited { .. }, Some(e)) => Some(judge(o.answer.as_deref(), e)),
                            _ => None,
                        };
                        rec.outcome = Some(o.clone());
                        true
                    }
                };
                if forward {
                    notable.push(Event::Run { part: self.part.clone(), key: self.key.clone(), event: ev });
                } else {
                    self.dirty = true;
                }
            }
        }
        if !notable.is_empty() {
            // A lifecycle event tells the UI to redraw anyway.
            self.dirty = false;
            self.last_emit = Instant::now();
            self.inner.shared.emit_all(notable);
        } else if self.dirty && self.last_emit.elapsed() >= THROTTLE {
            self.flush();
        }
        if finished && matches!(self.key.input, InputKindKey::Sample(_)) {
            self.inner.sample_finished(self.part, &self.key.solution);
        }
    }
}
