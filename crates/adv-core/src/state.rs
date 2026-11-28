//! Persistent per-project state in `.adv/state.toml`. **Types contract; IO WP 1a.**

use crate::ids::{PartRef, PuzzleId, SolutionId};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// Last solution used per part (key = `PartRef` Display string, e.g. `aoc/2025/03#1`).
    pub last_solution: BTreeMap<String, SolutionId>,
    /// CLI cursor: the part the user last worked on.
    pub cursor: Option<PartRef>,
    /// Submission history per part (key as above).
    pub submissions: BTreeMap<String, Vec<Submission>>,
    /// Parts known to be accepted (from submissions or provider progress).
    pub solved: BTreeMap<String, String>,
    /// UI: open puzzle tabs, in order.
    pub open_tabs: Vec<PuzzleId>,
    /// Local date of the last automatic "check for new challenges" (done once per day at startup).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_new_challenge_check: Option<chrono::NaiveDate>,
    /// Solution directories the user created or added ("open folder"). They are discovered in
    /// addition to the configured `solution_roots`, wherever they are. Absolute.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub known_solutions: Vec<PathBuf>,
    /// New-solution dialog: the template used last (the next dialog's default).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_template: Option<String>,
    /// New-solution dialog: the parent folder used last (the next dialog's default location).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_solution_parent: Option<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Submission {
    pub answer: String,
    pub at: DateTime<Utc>,
    pub result: SubmissionResult,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SubmissionResult {
    Correct,
    Wrong,
    TooHigh,
    TooLow,
    RateLimited,
    WrongLevel,
}

#[derive(Debug, thiserror::Error)]
pub enum StateError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("parse: {0}")]
    Parse(String),
}

impl State {
    /// Missing file = default state. **WP 1a.**
    pub fn load(path: &Path) -> Result<Self, StateError> {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text).map_err(|e| StateError::Parse(format!("{}: {e}", path.display()))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.into()),
        }
    }
    /// Atomic write (temp file + rename). **WP 1a.**
    pub fn save(&self, path: &Path) -> Result<(), StateError> {
        let text = toml::to_string_pretty(self).map_err(|e| StateError::Parse(e.to_string()))?;
        crate::util::atomic_write(path, text.as_bytes())?;
        Ok(())
    }
    /// Remember a solution directory (see `known_solutions`). Returns whether it was new.
    pub fn remember_solution(&mut self, dir: &Path) -> bool {
        let dir = crate::util::absolute(dir);
        if self.known_solutions.iter().any(|k| crate::util::same_path(k, &dir)) {
            return false;
        }
        self.known_solutions.push(dir);
        true
    }

    /// Forget a remembered solution directory. Returns whether it was there.
    pub fn forget_solution(&mut self, dir: &Path) -> bool {
        let dir = crate::util::absolute(dir);
        let before = self.known_solutions.len();
        self.known_solutions.retain(|k| !crate::util::same_path(k, &dir));
        self.known_solutions.len() != before
    }

    /// Record a created solution: remembered, and its template and parent folder become the
    /// next new-solution defaults.
    pub fn record_scaffold(&mut self, template: &str, dir: &Path) {
        self.remember_solution(dir);
        self.last_template = Some(template.to_string());
        self.last_solution_parent = crate::util::absolute(dir).parent().map(Path::to_path_buf);
    }

    /// Record a submission; also updates `solved` on Correct. **WP 1a.**
    pub fn record_submission(&mut self, part: &PartRef, sub: Submission) {
        let key = part.to_string();
        if sub.result == SubmissionResult::Correct {
            self.solved.insert(key.clone(), sub.answer.trim().to_string());
        }
        self.submissions.entry(key).or_default().push(sub);
    }
    /// Derive verdict knowledge for the real input of `part` from history. **WP 1a.**
    ///
    /// `correct` comes from a `Correct` submission or, failing that, from `solved` (e.g. learned
    /// from provider progress). Wrong/TooHigh/TooLow answers are collected in `wrong`; numeric
    /// TooHigh/TooLow answers tighten the exclusive bounds. RateLimited/WrongLevel say nothing.
    pub fn expected_real(&self, part: &PartRef) -> crate::verdict::Expected {
        let key = part.to_string();
        let mut e = crate::verdict::Expected::default();
        for s in self.submissions.get(&key).into_iter().flatten() {
            let answer = s.answer.trim().to_string();
            match s.result {
                SubmissionResult::Correct => e.correct = Some(answer),
                SubmissionResult::Wrong | SubmissionResult::TooHigh | SubmissionResult::TooLow => {
                    if let Ok(n) = answer.parse::<i128>() {
                        if s.result == SubmissionResult::TooHigh {
                            e.upper_exclusive = Some(e.upper_exclusive.map_or(n, |u| u.min(n)));
                        } else if s.result == SubmissionResult::TooLow {
                            e.lower_exclusive = Some(e.lower_exclusive.map_or(n, |l| l.max(n)));
                        }
                    }
                    if !e.wrong.contains(&answer) {
                        e.wrong.push(answer);
                    }
                }
                SubmissionResult::RateLimited | SubmissionResult::WrongLevel => {}
            }
        }
        if e.correct.is_none() {
            e.correct = self.solved.get(&key).map(|a| a.trim().to_string()).filter(|a| !a.is_empty());
        }
        e
    }

    /// Remember `solution` as the last one used for `part`.
    pub fn set_last_solution(&mut self, part: &PartRef, solution: SolutionId) {
        self.last_solution.insert(part.to_string(), solution);
    }

    /// The last solution used for `part`, if any.
    pub fn last_solution_for(&self, part: &PartRef) -> Option<&SolutionId> {
        self.last_solution.get(&part.to_string())
    }
    pub fn is_solved(&self, part: &PartRef) -> bool {
        self.solved.contains_key(&part.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verdict::{Verdict, judge};

    fn sub(answer: &str, result: SubmissionResult) -> Submission {
        Submission { answer: answer.into(), at: "2025-12-03T05:00:00Z".parse().unwrap(), result }
    }

    #[test]
    fn roundtrip_and_missing_file() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(".adv").join("state.toml");
        assert_eq!(State::load(&path).unwrap(), State::default());
        let p = PuzzleId::aoc(2025, 3).part(1);
        let mut s = State { cursor: Some(p.clone()), ..Default::default() };
        s.set_last_solution(&p, SolutionId("solutions/2025/03/fast".into()));
        s.record_submission(&p, sub("10", SubmissionResult::TooLow));
        s.record_submission(&p, sub("99", SubmissionResult::Correct));
        s.open_tabs = vec![PuzzleId::aoc(2025, 3), PuzzleId::aoc(2024, 25)];
        s.save(&path).unwrap();
        let back = State::load(&path).unwrap();
        assert_eq!(back, s);
        assert!(back.is_solved(&p));
        assert_eq!(back.last_solution_for(&p).unwrap().0, "solutions/2025/03/fast");
        // Saving again replaces the file.
        State::default().save(&path).unwrap();
        assert_eq!(State::load(&path).unwrap(), State::default());
        std::fs::write(&path, "cursor = 5").unwrap();
        assert!(matches!(State::load(&path), Err(StateError::Parse(_))));
    }

    #[test]
    fn expected_from_history() {
        let p = PuzzleId::aoc(2025, 3).part(2);
        let mut s = State::default();
        s.record_submission(&p, sub("500", SubmissionResult::TooHigh));
        s.record_submission(&p, sub("300", SubmissionResult::TooHigh));
        s.record_submission(&p, sub("100", SubmissionResult::TooLow));
        s.record_submission(&p, sub("150", SubmissionResult::TooLow));
        s.record_submission(&p, sub("200", SubmissionResult::Wrong));
        s.record_submission(&p, sub("200", SubmissionResult::Wrong));
        s.record_submission(&p, sub("250", SubmissionResult::RateLimited));
        let e = s.expected_real(&p);
        assert_eq!(e.correct, None);
        assert_eq!(e.upper_exclusive, Some(300));
        assert_eq!(e.lower_exclusive, Some(150));
        assert_eq!(e.wrong, vec!["500", "300", "100", "150", "200"]);
        assert!(!s.is_solved(&p));
        assert_eq!(judge(Some("250"), &e), Verdict::Unknown);
        assert!(matches!(judge(Some("301"), &e), Verdict::KnownWrong { .. }));
        assert!(matches!(judge(Some("200"), &e), Verdict::KnownWrong { .. }));

        s.record_submission(&p, sub("251", SubmissionResult::Correct));
        assert!(s.is_solved(&p));
        assert_eq!(s.expected_real(&p).correct.as_deref(), Some("251"));

        // `solved` alone (provider progress) also provides the correct answer.
        let mut t = State::default();
        t.solved.insert(p.to_string(), "77".into());
        assert_eq!(t.expected_real(&p).correct.as_deref(), Some("77"));
        assert_eq!(t.expected_real(&PuzzleId::aoc(2025, 4).part(1)), crate::verdict::Expected::default());
    }
}
