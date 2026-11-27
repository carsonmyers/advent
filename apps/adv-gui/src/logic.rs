//! Pure decision logic, kept free of egui and `AppCore` so it can be unit tested: verdict badges,
//! submit enablement, run selection, timeline follow/playback, tab syncing and message texts.

use adv_app::{InputKindKey, RunKey};
use adv_core::provider::{Hint, SubmitOutcome};
use adv_core::run::{RunOutcome, RunStatus};
use adv_core::verdict::Verdict;
use std::time::Duration;

// ------------------------------------------------------------------ badges

/// Semantic color of a badge; mapped to a `Color32` by the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Good,
    Bad,
    Warn,
    Neutral,
    Busy,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Badge {
    pub text: String,
    pub tone: Tone,
    /// Longer explanation for a tooltip.
    pub hint: Option<String>,
}

impl Badge {
    fn new(text: &str, tone: Tone, hint: Option<String>) -> Self {
        Self { text: text.into(), tone, hint }
    }
}

/// Badge for a verdict (`PASS`, `FAIL`, `WRONG`, `?`, `—`).
pub fn verdict_badge(v: &Verdict) -> Badge {
    match v {
        Verdict::Pass => Badge::new("PASS", Tone::Good, None),
        Verdict::Fail { expected } => Badge::new("FAIL", Tone::Bad, Some(format!("expected {expected}"))),
        Verdict::KnownWrong { reason } => Badge::new("WRONG", Tone::Bad, Some(reason.clone())),
        Verdict::Unknown => Badge::new("?", Tone::Neutral, Some("no known answer to compare with".into())),
        Verdict::NoAnswer => Badge::new("NO ANSWER", Tone::Warn, Some("the solution printed no answer".into())),
    }
}

/// The minimal view of a run record the status line and submit logic need.
#[derive(Debug, Clone, PartialEq)]
pub struct RunSummary {
    pub key: RunKey,
    pub running: bool,
    pub outcome: Option<RunOutcome>,
    pub verdict: Option<Verdict>,
    /// `RunRecord::started_at` in milliseconds since the epoch.
    pub started_at: i64,
}

impl RunSummary {
    pub fn answer(&self) -> Option<&str> {
        self.outcome.as_ref().and_then(|o| o.answer.as_deref())
    }
}

/// Badge for a run: running, a verdict, or the failure status when there is no verdict.
pub fn run_badge(r: &RunSummary) -> Badge {
    if r.running {
        return Badge::new("RUNNING", Tone::Busy, None);
    }
    if let Some(v) = &r.verdict {
        return verdict_badge(v);
    }
    match r.outcome.as_ref().map(|o| &o.status) {
        Some(RunStatus::BuildFailed) => Badge::new("BUILD FAILED", Tone::Bad, Some("see the build log".into())),
        Some(RunStatus::TimedOut) => Badge::new("TIMEOUT", Tone::Bad, None),
        Some(RunStatus::Cancelled) => Badge::new("CANCELLED", Tone::Neutral, None),
        Some(RunStatus::SpawnFailed(e)) => Badge::new("SPAWN FAILED", Tone::Bad, Some(e.clone())),
        Some(RunStatus::Exited { code }) => {
            Badge::new("EXITED", Tone::Warn, Some(format!("exit code {}", code.map_or("?".into(), |c| c.to_string()))))
        }
        None => Badge::new("—", Tone::Neutral, None),
    }
}

/// `1.234 s`, `56 ms`, `789 µs`.
pub fn format_duration(d: Duration) -> String {
    let us = d.as_micros();
    if us >= 1_000_000 {
        format!("{:.3} s", d.as_secs_f64())
    } else if us >= 1_000 {
        format!("{} ms", us / 1_000)
    } else {
        format!("{us} µs")
    }
}

/// Human label of a run key: `sample 1` / `real input`.
pub fn input_label(k: &InputKindKey) -> String {
    match k {
        InputKindKey::Sample(i) => format!("sample {}", i + 1),
        InputKindKey::Real => "real input".into(),
    }
}

/// Short solution name: the last path component of a solution id.
pub fn short_solution(id: &str) -> &str {
    id.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(id)
}

// ------------------------------------------------------------------ submit

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubmitState {
    /// Submitting this answer is allowed (after the confirmation modal).
    Enabled { answer: String },
    /// Disabled, with the tooltip explaining why.
    Disabled { reason: String },
}

/// Whether the Submit button is enabled for the latest real run of the selected solution.
pub fn submit_state(real: Option<&RunSummary>, part_solved: bool) -> SubmitState {
    let dis = |s: &str| SubmitState::Disabled { reason: s.into() };
    let Some(r) = real else {
        return dis("run the real input first");
    };
    if r.running {
        return dis("the real run is still in progress");
    }
    let Some(answer) = r.answer().map(str::trim).filter(|a| !a.is_empty()) else {
        return dis("the real run produced no answer");
    };
    match &r.verdict {
        Some(Verdict::Pass) => dis("this answer was already accepted"),
        Some(Verdict::KnownWrong { reason }) => SubmitState::Disabled { reason: format!("known wrong: {reason}") },
        Some(Verdict::Fail { expected }) => {
            SubmitState::Disabled { reason: format!("differs from the accepted answer {expected}") }
        }
        Some(Verdict::NoAnswer) => dis("the real run produced no answer"),
        _ if part_solved => dis("this part is already solved"),
        _ => SubmitState::Enabled { answer: answer.to_string() },
    }
}

/// Toast text for a submit outcome.
pub fn submit_outcome_text(part: u8, answer: &str, o: &SubmitOutcome) -> (String, Tone) {
    match o {
        SubmitOutcome::Correct => (format!("Part {part}: {answer} is correct!"), Tone::Good),
        SubmitOutcome::Wrong { hint, wait } => {
            let h = match hint {
                Some(Hint::TooHigh) => " (too high)",
                Some(Hint::TooLow) => " (too low)",
                None => "",
            };
            let w = wait.map(|w| format!("; wait {}", format_wait(w))).unwrap_or_default();
            (format!("Part {part}: {answer} is wrong{h}{w}"), Tone::Bad)
        }
        SubmitOutcome::RateLimited { wait } => {
            let w = wait.map(|w| format!(" (wait {})", format_wait(w))).unwrap_or_default();
            (format!("Rate limited{w}; nothing was submitted"), Tone::Warn)
        }
        SubmitOutcome::WrongLevel => {
            (format!("Part {part} is not the current level (already solved or locked)"), Tone::Warn)
        }
    }
}

fn format_wait(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 60 { format!("{}m {}s", s / 60, s % 60) } else { format!("{s}s") }
}

// ------------------------------------------------------------------ run selection

/// Which run the output area shows. In `auto` mode it tracks the most recent run of the part,
/// preferring the selected solution; picking a run in the combo turns `auto` off until that run
/// disappears or the user triggers a new run.
pub fn choose_run(runs: &[RunSummary], selected: Option<&str>, current: Option<&RunKey>, auto: bool) -> Option<RunKey> {
    if !auto
        && let Some(c) = current
        && runs.iter().any(|r| &r.key == c)
    {
        return Some(c.clone());
    }
    let pool: Vec<&RunSummary> = match selected {
        Some(s) if runs.iter().any(|r| r.key.solution.0 == s) => {
            runs.iter().filter(|r| r.key.solution.0 == s).collect()
        }
        _ => runs.iter().collect(),
    };
    // Latest start wins; within one batch (same start) prefer the running one, then key order.
    let mut best: Option<&RunSummary> = None;
    for r in pool {
        best = match best {
            None => Some(r),
            Some(b) if r.started_at > b.started_at || (r.started_at == b.started_at && r.running && !b.running) => {
                Some(r)
            }
            Some(b) => Some(b),
        };
    }
    // A sample batch starts its records together; show the first sample unless one is running.
    if let Some(b) = best
        && !b.running
        && let InputKindKey::Sample(_) = b.key.input
    {
        let first = runs
            .iter()
            .filter(|r| r.key.solution == b.key.solution && r.started_at == b.started_at)
            .min_by(|x, y| x.key.cmp(&y.key));
        return first.map(|r| r.key.clone());
    }
    best.map(|r| r.key.clone())
}

// ------------------------------------------------------------------ playback

/// Timeline position for one tab: follows the live frame while a run is going unless the user
/// scrubs; plays at a fixed fps by accumulating elapsed time.
#[derive(Debug, Clone, PartialEq)]
pub struct Playback {
    pub current: usize,
    pub playing: bool,
    /// Show the live (latest) scene. Cleared when the user scrubs, set again by a new run.
    pub follow: bool,
    pub fps: f32,
    accum: f32,
    /// Identity of the run being shown (`(key, started_at)`), to detect a new run.
    run: Option<(RunKey, i64)>,
}

impl Default for Playback {
    fn default() -> Self {
        Self { current: 0, playing: false, follow: true, fps: 10.0, accum: 0.0, run: None }
    }
}

/// What to draw: the live scene or a fixed frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramePick {
    Live,
    Frame(usize),
}

impl Playback {
    /// Call once per frame with the shown run's identity; a different run resets to following.
    pub fn track_run(&mut self, run: Option<(RunKey, i64)>) {
        if self.run != run {
            self.run = run;
            self.follow = true;
            self.playing = false;
            self.accum = 0.0;
        }
    }

    /// Advance playback by `dt` seconds over `len` frames. Returns whether a repaint is needed
    /// (still playing). Playing turns `follow` off; reaching the end stops playback.
    pub fn advance(&mut self, len: usize, dt: f32) -> bool {
        if !self.playing || len == 0 {
            self.accum = 0.0;
            if len == 0 {
                self.playing = false;
            }
            return false;
        }
        self.follow = false;
        self.accum += dt.max(0.0) * self.fps.max(0.1);
        let steps = self.accum.floor();
        self.accum -= steps;
        self.current = (self.current + steps as usize).min(len - 1);
        if self.current + 1 >= len {
            self.playing = false;
            return false;
        }
        true
    }

    /// Before drawing the timeline bar: while following, pin `current` to the last frame.
    pub fn before_bar(&mut self, len: usize) {
        if self.follow && len > 0 {
            self.current = len - 1;
        }
        if len > 0 {
            self.current = self.current.min(len - 1);
        }
    }

    /// After the timeline bar: a user change (scrub/step) stops following; jumping to the last
    /// frame while not playing resumes following.
    pub fn after_bar(&mut self, len: usize, user_changed: bool, play_toggled: bool) {
        if play_toggled {
            self.follow = false;
            self.accum = 0.0;
        }
        if user_changed && !self.playing {
            self.follow = len > 0 && self.current + 1 == len;
        }
    }

    /// Which scene to draw.
    pub fn pick(&self, len: usize) -> FramePick {
        if self.follow || len == 0 { FramePick::Live } else { FramePick::Frame(self.current.min(len - 1)) }
    }
}

// ------------------------------------------------------------------ tabs

/// Diff the dock's tabs against the engine's open sessions: `(to_add, to_remove)`.
pub fn sync_tabs<T: PartialEq + Clone>(dock: &[T], open: &[T]) -> (Vec<T>, Vec<T>) {
    let add = open.iter().filter(|t| !dock.contains(t)).cloned().collect();
    let remove = dock.iter().filter(|t| !open.contains(t)).cloned().collect();
    (add, remove)
}

/// Parts the part selector offers: those visible in the description, at least 1, at most `max`.
pub fn selectable_parts(visible: u8, max: u8) -> Vec<u8> {
    (1..=visible.clamp(1, max.max(1))).collect()
}

/// The part a newly opened tab shows, mirroring the engine's eager run: the highest visible part
/// that has a selected solution and is not solved, else part 1.
pub fn default_part(visible: u8, has_selection: impl Fn(u8) -> bool, solved: impl Fn(u8) -> bool) -> u8 {
    (1..=visible.max(1)).rev().find(|&p| has_selection(p) && !solved(p)).unwrap_or(1)
}

// ------------------------------------------------------------------ log

/// How a log row is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    Build,
    Stdout,
    Stderr,
    Trace,
    Info,
    Warn,
    Error,
}

/// Row `i` of the combined log (build log first, then run output): `(prefix, text, kind)`.
pub fn log_row<'a>(
    build: &'a [String],
    log: &'a [adv_app::LogLine],
    i: usize,
) -> Option<(&'static str, &'a str, LineKind)> {
    use adv_app::LogLine;
    use adv_protocol::LogLevel;
    if let Some(b) = build.get(i) {
        return Some(("build ", b, LineKind::Build));
    }
    Some(match log.get(i - build.len())? {
        LogLine::Stdout(s) => ("", s.as_str(), LineKind::Stdout),
        LogLine::Stderr(s) => ("stderr ", s.as_str(), LineKind::Stderr),
        LogLine::Log { level, msg } => match level {
            LogLevel::Trace => ("trace ", msg.as_str(), LineKind::Trace),
            LogLevel::Debug => ("debug ", msg.as_str(), LineKind::Trace),
            LogLevel::Info => ("info ", msg.as_str(), LineKind::Info),
            LogLevel::Warn => ("warn ", msg.as_str(), LineKind::Warn),
            LogLevel::Error => ("error ", msg.as_str(), LineKind::Error),
        },
        LogLine::Error(s) => ("error ", s.as_str(), LineKind::Error),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use adv_core::SolutionId;

    fn key(sol: &str, input: InputKindKey) -> RunKey {
        RunKey { solution: SolutionId(sol.into()), input }
    }

    fn run(
        sol: &str,
        input: InputKindKey,
        running: bool,
        verdict: Option<Verdict>,
        answer: Option<&str>,
        t: i64,
    ) -> RunSummary {
        RunSummary {
            key: key(sol, input),
            running,
            outcome: (!running).then(|| RunOutcome {
                status: RunStatus::Exited { code: Some(0) },
                answer: answer.map(String::from),
                duration: Duration::from_millis(5),
            }),
            verdict,
            started_at: t,
        }
    }

    #[test]
    fn badges() {
        assert_eq!(verdict_badge(&Verdict::Pass).text, "PASS");
        assert_eq!(verdict_badge(&Verdict::Fail { expected: "6".into() }).hint.as_deref(), Some("expected 6"));
        assert_eq!(verdict_badge(&Verdict::KnownWrong { reason: "too low".into() }).tone, Tone::Bad);
        let r = run("a", InputKindKey::Real, true, None, None, 0);
        assert_eq!(run_badge(&r).text, "RUNNING");
        let mut r = run("a", InputKindKey::Real, false, None, None, 0);
        r.outcome.as_mut().unwrap().status = RunStatus::BuildFailed;
        assert_eq!(run_badge(&r).text, "BUILD FAILED");
        r.outcome = None;
        assert_eq!(run_badge(&r).text, "—");
    }

    #[test]
    fn durations_and_labels() {
        assert_eq!(format_duration(Duration::from_micros(789)), "789 µs");
        assert_eq!(format_duration(Duration::from_millis(56)), "56 ms");
        assert_eq!(format_duration(Duration::from_millis(1234)), "1.234 s");
        assert_eq!(input_label(&InputKindKey::Sample(0)), "sample 1");
        assert_eq!(input_label(&InputKindKey::Real), "real input");
        assert_eq!(short_solution("solutions/2025/day01/rust"), "rust");
        assert_eq!(short_solution("x\\y\\"), "y");
        assert_eq!(short_solution("plain"), "plain");
    }

    #[test]
    fn submit_enablement() {
        use SubmitState::*;
        assert!(matches!(submit_state(None, false), Disabled { .. }));
        let running = run("a", InputKindKey::Real, true, None, None, 0);
        assert!(matches!(submit_state(Some(&running), false), Disabled { .. }));
        let unknown = run("a", InputKindKey::Real, false, Some(Verdict::Unknown), Some(" 42 "), 0);
        assert_eq!(submit_state(Some(&unknown), false), Enabled { answer: "42".into() });
        assert!(matches!(submit_state(Some(&unknown), true), Disabled { .. }));
        let wrong =
            run("a", InputKindKey::Real, false, Some(Verdict::KnownWrong { reason: "too low".into() }), Some("1"), 0);
        assert_eq!(submit_state(Some(&wrong), false), Disabled { reason: "known wrong: too low".into() });
        let pass = run("a", InputKindKey::Real, false, Some(Verdict::Pass), Some("60"), 0);
        assert_eq!(submit_state(Some(&pass), false), Disabled { reason: "this answer was already accepted".into() });
        let fail = run("a", InputKindKey::Real, false, Some(Verdict::Fail { expected: "60".into() }), Some("1"), 0);
        assert!(matches!(submit_state(Some(&fail), false), Disabled { .. }));
        let none = run("a", InputKindKey::Real, false, Some(Verdict::NoAnswer), None, 0);
        assert!(matches!(submit_state(Some(&none), false), Disabled { .. }));
        // An exited run without verdict (unjudged) but with an answer is submittable.
        let unjudged = run("a", InputKindKey::Real, false, None, Some("7"), 0);
        assert_eq!(submit_state(Some(&unjudged), false), Enabled { answer: "7".into() });
    }

    #[test]
    fn outcome_texts() {
        let (t, tone) = submit_outcome_text(1, "5", &SubmitOutcome::Correct);
        assert!(t.contains("correct") && tone == Tone::Good);
        let (t, _) = submit_outcome_text(
            2,
            "5",
            &SubmitOutcome::Wrong { hint: Some(Hint::TooLow), wait: Some(Duration::from_secs(65)) },
        );
        assert_eq!(t, "Part 2: 5 is wrong (too low); wait 1m 5s");
        let (t, tone) =
            submit_outcome_text(1, "5", &SubmitOutcome::RateLimited { wait: Some(Duration::from_secs(30)) });
        assert!(t.contains("30s") && tone == Tone::Warn);
    }

    #[test]
    fn run_choice() {
        let s0 = run("a", InputKindKey::Sample(0), false, Some(Verdict::Pass), Some("6"), 10);
        let s1 = run("a", InputKindKey::Sample(1), false, Some(Verdict::Pass), Some("6"), 10);
        let real = run("a", InputKindKey::Real, false, Some(Verdict::Unknown), Some("60"), 20);
        let other = run("b", InputKindKey::Sample(0), false, None, None, 30);
        let all = vec![s0.clone(), s1.clone(), real.clone(), other.clone()];
        // Auto: latest of the selected solution.
        assert_eq!(choose_run(&all, Some("a"), None, true), Some(real.key.clone()));
        // Auto without selection: latest overall.
        assert_eq!(choose_run(&all, None, None, true), Some(other.key.clone()));
        // Sample batch: first sample unless one is running.
        let samples = vec![s1.clone(), s0.clone()];
        assert_eq!(choose_run(&samples, Some("a"), None, true), Some(s0.key.clone()));
        let mut s1r = s1.clone();
        s1r.running = true;
        assert_eq!(choose_run(&[s0.clone(), s1r.clone()], Some("a"), None, true), Some(s1r.key.clone()));
        // Manual pick sticks while it exists.
        assert_eq!(choose_run(&all, Some("a"), Some(&s1.key), false), Some(s1.key.clone()));
        let gone = key("zzz", InputKindKey::Real);
        assert_eq!(choose_run(&all, Some("a"), Some(&gone), false), Some(real.key.clone()));
        assert_eq!(choose_run(&[], Some("a"), None, true), None);
    }

    #[test]
    fn playback_follow_and_scrub() {
        let mut p = Playback::default();
        let k = Some((key("a", InputKindKey::Sample(0)), 1));
        p.track_run(k.clone());
        p.before_bar(5);
        assert_eq!(p.current, 4);
        assert_eq!(p.pick(5), FramePick::Live);
        // User scrubs back: stop following.
        p.current = 1;
        p.after_bar(5, true, false);
        assert!(!p.follow);
        p.before_bar(8);
        assert_eq!(p.current, 1);
        assert_eq!(p.pick(8), FramePick::Frame(1));
        // Scrubbing to the end resumes following.
        p.current = 7;
        p.after_bar(8, true, false);
        assert!(p.follow);
        // Same run keeps state; a new run resets to following.
        p.follow = false;
        p.track_run(k);
        assert!(!p.follow);
        p.track_run(Some((key("a", InputKindKey::Sample(0)), 2)));
        assert!(p.follow);
        assert_eq!(p.pick(0), FramePick::Live);
    }

    #[test]
    fn playback_fps() {
        let mut p = Playback { fps: 10.0, current: 0, playing: true, ..Default::default() };
        assert!(p.advance(100, 0.05)); // half a frame
        assert_eq!(p.current, 0);
        assert!(p.advance(100, 0.05));
        assert_eq!(p.current, 1);
        assert!(!p.follow);
        assert!(p.advance(100, 0.35));
        assert_eq!(p.current, 4);
        // Reaching the end stops.
        assert!(!p.advance(100, 100.0));
        assert_eq!(p.current, 99);
        assert!(!p.playing);
        // Not playing: nothing moves.
        assert!(!p.advance(100, 1.0));
        assert_eq!(p.current, 99);
        // Play toggled by the user stops following.
        p.follow = true;
        p.playing = true;
        p.after_bar(100, false, true);
        assert!(!p.follow);
    }

    #[test]
    fn tabs_and_parts() {
        let (add, remove) = sync_tabs(&[1, 2, 3], &[2, 3, 4]);
        assert_eq!(add, vec![4]);
        assert_eq!(remove, vec![1]);
        assert_eq!(selectable_parts(0, 2), vec![1]);
        assert_eq!(selectable_parts(2, 2), vec![1, 2]);
        assert_eq!(selectable_parts(5, 2), vec![1, 2]);
        assert_eq!(default_part(2, |_| true, |p| p == 1), 2);
        assert_eq!(default_part(2, |p| p == 1, |_| false), 1);
        assert_eq!(default_part(2, |_| true, |_| true), 1);
        assert_eq!(default_part(0, |_| false, |_| false), 1);
    }

    #[test]
    fn log_rows() {
        use adv_app::LogLine;
        use adv_protocol::LogLevel;
        let build = vec!["Compiling".to_string()];
        let log = vec![
            LogLine::Stdout("out".into()),
            LogLine::Stderr("err".into()),
            LogLine::Log { level: LogLevel::Warn, msg: "w".into() },
            LogLine::Error("boom".into()),
        ];
        assert_eq!(log_row(&build, &log, 0), Some(("build ", "Compiling", LineKind::Build)));
        assert_eq!(log_row(&build, &log, 1), Some(("", "out", LineKind::Stdout)));
        assert_eq!(log_row(&build, &log, 2).unwrap().2, LineKind::Stderr);
        assert_eq!(log_row(&build, &log, 3).unwrap().2, LineKind::Warn);
        assert_eq!(log_row(&build, &log, 4).unwrap().2, LineKind::Error);
        assert_eq!(log_row(&build, &log, 5), None);
    }
}
