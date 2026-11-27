//! Streaming a run to the terminal, verdict lines, and the compact `-vv` scene render.
//!
//! The formatting functions are pure (`color` passed explicitly) so they can be unit-tested;
//! [`stream_run`] is the thin async loop that prints events as they arrive.

use super::style::{Tone, paint, paint_with};
use adv_core::run::{RunEvent, RunHandle, RunOutcome, RunStatus};
use adv_core::verdict::Verdict;
use adv_protocol::{Line, LogLevel, Message};
use adv_viz::Scene;
use adv_viz::primitives::{ArrayState, GridState, MapState, TextState, display_value, state_to_json};
use std::time::Duration;

/// Format a duration compactly: `850 µs`, `12.3 ms`, `1.24 s`, `2m 05s`.
pub fn fmt_duration(d: Duration) -> String {
    let us = d.as_micros();
    if us < 1_000 {
        format!("{us} µs")
    } else if us < 1_000_000 {
        format!("{:.1} ms", us as f64 / 1_000.0)
    } else if d.as_secs() < 60 {
        format!("{:.2} s", d.as_secs_f64())
    } else {
        format!("{}m {:02}s", d.as_secs() / 60, d.as_secs() % 60)
    }
}

/// One event as a display line, or `None` for events not shown (frames, views, progress, ...).
/// `verbosity` gates plain-text logs only lightly: text lines are always shown since the
/// solution chose to print them.
pub fn event_line(ev: &RunEvent, color: bool) -> Option<String> {
    match ev {
        RunEvent::BuildOutput(s) => Some(paint_with(color, Tone::Dim, &format!("  build │ {s}"))),
        RunEvent::BuildFinished { ok: false, duration } => {
            Some(paint_with(color, Tone::Bad, &format!("  build failed after {}", fmt_duration(*duration))))
        }
        RunEvent::Line(Line::Text(t)) => Some(format!("  │ {t}")),
        RunEvent::Line(Line::Invalid { line, error }) => {
            Some(paint_with(color, Tone::Warn, &format!("  │ {line}  (invalid message: {error})")))
        }
        RunEvent::Line(Line::Message(Message::Log { level, msg })) => {
            let (tone, tag) = match level {
                LogLevel::Trace => (Tone::Dim, "trace"),
                LogLevel::Debug => (Tone::Dim, "debug"),
                LogLevel::Info => (Tone::Plain, "info"),
                LogLevel::Warn => (Tone::Warn, "warn"),
                LogLevel::Error => (Tone::Bad, "error"),
            };
            Some(format!(
                "  {} {}",
                paint_with(color, Tone::Dim, "│"),
                paint_with(color, tone, &format!("[{tag}] {msg}"))
            ))
        }
        RunEvent::Line(Line::Message(Message::Error { msg })) => {
            Some(paint_with(color, Tone::Bad, &format!("  │ error: {msg}")))
        }
        RunEvent::Stderr(s) => Some(paint_with(color, Tone::Bad, &format!("  │ {s}"))),
        RunEvent::Truncated { reason } => {
            Some(paint_with(color, Tone::Warn, &format!("  (output truncated: {reason}; further lines hidden)")))
        }
        _ => None,
    }
}

/// Why a run did not produce a judgeable answer, if it didn't exit cleanly.
pub fn status_problem(status: &RunStatus) -> Option<String> {
    match status {
        RunStatus::Exited { code: Some(0) } => None,
        RunStatus::Exited { code: Some(c) } => Some(format!("exited with code {c}")),
        RunStatus::Exited { code: None } => Some("killed by a signal".into()),
        RunStatus::BuildFailed => Some("build failed".into()),
        RunStatus::TimedOut => Some("timed out".into()),
        RunStatus::Cancelled => Some("cancelled".into()),
        RunStatus::SpawnFailed(e) => Some(format!("could not start: {e}")),
    }
}

/// Verdict line for one sample: `sample 1  PASS  42  (1.2 ms)`.
pub fn verdict_line(label: &str, outcome: &RunOutcome, verdict: &Verdict, color: bool) -> String {
    let dur = paint_with(color, Tone::Dim, &format!("({})", fmt_duration(outcome.duration)));
    let answer = outcome.answer.as_deref().unwrap_or("");
    let body = if let Some(problem) = status_problem(&outcome.status)
        && !matches!(verdict, Verdict::Pass)
    {
        format!("{}  {problem}", paint_with(color, Tone::Bad, "ERROR"))
    } else {
        match verdict {
            Verdict::Pass => format!("{}  {answer}", paint_with(color, Tone::Good, "PASS")),
            Verdict::Fail { expected } => {
                format!("{}  got {answer}, expected {expected}", paint_with(color, Tone::Bad, "FAIL"))
            }
            Verdict::KnownWrong { reason } => {
                format!("{}  {answer} ({reason})", paint_with(color, Tone::Bad, "WRONG"))
            }
            Verdict::Unknown => {
                format!("{}  {answer}  (no expected answer)", paint_with(color, Tone::Warn, "?"))
            }
            Verdict::NoAnswer => format!("{}  no answer produced", paint_with(color, Tone::Bad, "FAIL")),
        }
    };
    format!("{label}  {body}  {dur}")
}

/// Whether a sample verdict counts as a failure for the exit code.
pub fn is_failure(outcome: &RunOutcome, verdict: &Verdict) -> bool {
    match verdict {
        Verdict::Pass => false,
        Verdict::Unknown => status_problem(&outcome.status).is_some(),
        _ => true,
    }
}

/// Receive and print a run's events until `Finished`; returns the outcome and, when `collect`,
/// the scene messages pushed into a timeline (for `-vv`).
pub async fn stream_run(mut handle: RunHandle, collect: bool) -> (RunOutcome, Option<adv_viz::Timeline>) {
    let mut timeline = collect.then(adv_viz::Timeline::with_builtins);
    let color = super::style::enabled();
    while let Some(ev) = handle.events.recv().await {
        if let (Some(tl), RunEvent::Line(Line::Message(m))) = (timeline.as_mut(), &ev) {
            tl.push(m);
        }
        if let RunEvent::Finished(outcome) = ev {
            return (outcome, timeline);
        }
        if let Some(line) = event_line(&ev, color) {
            println!("{line}");
        }
    }
    (RunOutcome { status: RunStatus::Cancelled, answer: None, duration: Duration::ZERO }, timeline)
}

/// Limits for the compact scene render.
pub const SCENE_MAX_ROWS: usize = 40;
pub const SCENE_MAX_COLS: usize = 120;

fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut t: String = s.chars().take(max.saturating_sub(1)).collect();
        t.push('…');
        t
    }
}

/// Compact text render of the final scene: grids as rows of cells, arrays inline, maps as
/// `k = v`, text verbatim, other kinds as clipped JSON; then the watched values. Pure.
pub fn render_scene(scene: &Scene, max_rows: usize, max_cols: usize) -> Vec<String> {
    let mut out = Vec::new();
    for (id, view) in &scene.views {
        let title = view.meta.title.clone().unwrap_or_else(|| id.clone());
        out.push(format!("┌ {title} ({})", view.meta.kind));
        let Some(state) = view.state.as_deref() else {
            out.push(format!("│ {}", clip(&view.fallback.to_string(), max_cols)));
            continue;
        };
        let any = state.as_any();
        if let Some(g) = any.downcast_ref::<GridState>() {
            for y in 0..g.height().min(max_rows) {
                out.push(format!("│ {}", clip(&g.row_string(y), max_cols)));
            }
            if g.height() > max_rows {
                out.push(format!("│ … {} more rows ({}×{})", g.height() - max_rows, g.width(), g.height()));
            }
        } else if let Some(a) = any.downcast_ref::<ArrayState>() {
            let items: Vec<String> = (0..a.len()).filter_map(|i| a.item_text(i).map(|t| t.into_owned())).collect();
            let mut line = format!("[{}]", items.join(", "));
            let ptrs: Vec<String> = a.pointers().map(|(n, i)| format!("{n}={i}")).collect();
            if !ptrs.is_empty() {
                line.push_str(&format!("  ({})", ptrs.join(", ")));
            }
            out.push(format!("│ {}", clip(&line, max_cols)));
        } else if let Some(m) = any.downcast_ref::<MapState>() {
            for (k, v) in m.entries().take(max_rows) {
                out.push(format!("│ {}", clip(&format!("{k} = {}", display_value(v)), max_cols)));
            }
            if m.len() > max_rows {
                out.push(format!("│ … {} more entries", m.len() - max_rows));
            }
        } else if let Some(t) = any.downcast_ref::<TextState>() {
            for l in t.lines().take(max_rows) {
                out.push(format!("│ {}", clip(l, max_cols)));
            }
        } else {
            let json = state_to_json(state).map(|j| j.to_string()).unwrap_or_else(|| format!("{state:?}"));
            out.push(format!("│ {}", clip(&json, max_cols)));
        }
    }
    if !scene.values.is_empty() {
        let vals: Vec<String> = scene.values.iter().map(|(k, v)| format!("{k} = {}", display_value(v))).collect();
        out.push(clip(&format!("values: {}", vals.join(", ")), max_cols));
    }
    out
}

/// Print the final scene of a timeline (if it has any views or values), dimmed frame lines.
pub fn print_scene(timeline: &adv_viz::Timeline) {
    let scene = timeline.live();
    if scene.views.is_empty() && scene.values.is_empty() {
        return;
    }
    let frames = timeline.len();
    if frames > 0 {
        println!("{}", paint(Tone::Dim, &format!("  final scene after {frames} frame(s):")));
    }
    for l in render_scene(scene, SCENE_MAX_ROWS, SCENE_MAX_COLS) {
        println!("  {l}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn outcome(answer: Option<&str>, status: RunStatus) -> RunOutcome {
        RunOutcome { status, answer: answer.map(Into::into), duration: Duration::from_micros(1500) }
    }

    #[test]
    fn durations() {
        assert_eq!(fmt_duration(Duration::from_micros(850)), "850 µs");
        assert_eq!(fmt_duration(Duration::from_micros(12_340)), "12.3 ms");
        assert_eq!(fmt_duration(Duration::from_millis(1240)), "1.24 s");
        assert_eq!(fmt_duration(Duration::from_secs(125)), "2m 05s");
    }

    #[test]
    fn verdict_lines() {
        let ok = RunStatus::Exited { code: Some(0) };
        let o = outcome(Some("42"), ok.clone());
        assert_eq!(verdict_line("sample 1", &o, &Verdict::Pass, false), "sample 1  PASS  42  (1.5 ms)");
        assert_eq!(
            verdict_line("sample 1", &o, &Verdict::Fail { expected: "41".into() }, false),
            "sample 1  FAIL  got 42, expected 41  (1.5 ms)"
        );
        assert!(verdict_line("s", &o, &Verdict::Unknown, false).contains("no expected answer"));
        let bad = outcome(None, RunStatus::Exited { code: Some(3) });
        assert!(verdict_line("s", &bad, &Verdict::NoAnswer, false).contains("ERROR  exited with code 3"));
        assert!(is_failure(&bad, &Verdict::Unknown));
        assert!(!is_failure(&o, &Verdict::Unknown));
        assert!(is_failure(&o, &Verdict::NoAnswer));
        assert!(!is_failure(&o, &Verdict::Pass));
    }

    #[test]
    fn event_lines() {
        assert_eq!(event_line(&RunEvent::Line(Line::Text("hi".into())), false).unwrap(), "  │ hi");
        let log = RunEvent::Line(Line::Message(Message::Log { level: LogLevel::Warn, msg: "careful".into() }));
        assert_eq!(event_line(&log, false).unwrap(), "  │ [warn] careful");
        assert_eq!(event_line(&RunEvent::Stderr("oops".into()), false).unwrap(), "  │ oops");
        assert!(event_line(&RunEvent::BuildOutput("Compiling".into()), false).unwrap().contains("build │ Compiling"));
        assert!(event_line(&RunEvent::Spawned, false).is_none());
        assert!(event_line(&RunEvent::Line(Line::Message(Message::Frame { label: None })), false).is_none());
    }

    #[test]
    fn scene_render() {
        let mut tl = adv_viz::Timeline::with_builtins();
        let msgs = [
            json!({"$adv":"view","id":"g","kind":"grid","title":"Map"}),
            json!({"$adv":"snapshot","id":"g","data":{"rows":["#..","..#"]}}),
            json!({"$adv":"view","id":"a","kind":"array"}),
            json!({"$adv":"snapshot","id":"a","data":{"items":[1,2,3]}}),
            json!({"$adv":"value","name":"total","value":6}),
            json!({"$adv":"frame"}),
        ];
        for m in msgs {
            tl.push(&serde_json::from_value::<Message>(m).unwrap());
        }
        let lines = render_scene(tl.live(), 40, 120);
        assert_eq!(lines[0], "┌ Map (grid)");
        assert_eq!(lines[1], "│ #..");
        assert_eq!(lines[2], "│ ..#");
        assert_eq!(lines[3], "┌ a (array)");
        assert!(lines[4].starts_with("│ [1, 2, 3]"), "{lines:?}");
        assert_eq!(lines[5], "values: total = 6");
        // Row cap.
        let capped = render_scene(tl.live(), 1, 120);
        assert!(capped.iter().any(|l| l.contains("1 more rows")));
    }
}
