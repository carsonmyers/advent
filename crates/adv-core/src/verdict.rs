//! Judging an answer against what is known. **Types contract; `judge` WP 1a.**

use serde::{Deserialize, Serialize};

/// What is known about the correct answer of one (part, input) pair.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Expected {
    /// Known-correct answer (sample expected output, or accepted real answer).
    pub correct: Option<String>,
    /// Answers already rejected by the provider.
    #[serde(default)]
    pub wrong: Vec<String>,
    /// Numeric bounds learned from "too high"/"too low" responses (exclusive).
    pub lower_exclusive: Option<i128>,
    pub upper_exclusive: Option<i128>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Verdict {
    Pass,
    Fail {
        expected: String,
    },
    /// Known wrong (previously rejected, or outside learned bounds).
    KnownWrong {
        reason: String,
    },
    /// Nothing contradicts it; submitting is allowed.
    Unknown,
    NoAnswer,
}

/// Compare trimmed strings exactly. Numeric bound checks only apply when the answer parses as
/// an integer. **WP 1a.**
///
/// Order: no/blank answer → `NoAnswer`; a known correct answer → `Pass`/`Fail`; previously
/// rejected → `KnownWrong`; outside the learned bounds → `KnownWrong`; else `Unknown`.
pub fn judge(answer: Option<&str>, expected: &Expected) -> Verdict {
    let Some(answer) = answer.map(str::trim).filter(|a| !a.is_empty()) else {
        return Verdict::NoAnswer;
    };
    if let Some(correct) = &expected.correct {
        let correct = correct.trim();
        return if answer == correct { Verdict::Pass } else { Verdict::Fail { expected: correct.to_string() } };
    }
    if expected.wrong.iter().any(|w| w.trim() == answer) {
        return Verdict::KnownWrong { reason: format!("{answer} was already rejected") };
    }
    if let Ok(n) = answer.parse::<i128>() {
        if let Some(lo) = expected.lower_exclusive
            && n <= lo
        {
            return Verdict::KnownWrong { reason: format!("too low: the answer is greater than {lo}") };
        }
        if let Some(hi) = expected.upper_exclusive
            && n >= hi
        {
            return Verdict::KnownWrong { reason: format!("too high: the answer is less than {hi}") };
        }
    }
    Verdict::Unknown
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn correct_and_missing() {
        let e = Expected { correct: Some(" 42\n".into()), ..Default::default() };
        assert_eq!(judge(Some("42 "), &e), Verdict::Pass);
        assert_eq!(judge(Some("43"), &e), Verdict::Fail { expected: "42".into() });
        assert_eq!(judge(None, &e), Verdict::NoAnswer);
        assert_eq!(judge(Some("  "), &e), Verdict::NoAnswer);
        assert_eq!(judge(Some("x"), &Expected::default()), Verdict::Unknown);
    }

    #[test]
    fn wrong_answers_and_bounds() {
        let e = Expected {
            correct: None,
            wrong: vec!["17".into(), "abc".into()],
            lower_exclusive: Some(10),
            upper_exclusive: Some(100),
        };
        assert!(matches!(judge(Some("abc"), &e), Verdict::KnownWrong { .. }));
        assert!(matches!(judge(Some("17"), &e), Verdict::KnownWrong { .. }));
        match judge(Some("10"), &e) {
            Verdict::KnownWrong { reason } => assert!(reason.contains("too low")),
            v => panic!("{v:?}"),
        }
        match judge(Some("100"), &e) {
            Verdict::KnownWrong { reason } => assert!(reason.contains("too high")),
            v => panic!("{v:?}"),
        }
        assert!(matches!(judge(Some("-5"), &e), Verdict::KnownWrong { .. }));
        assert_eq!(judge(Some("11"), &e), Verdict::Unknown);
        assert_eq!(judge(Some("99"), &e), Verdict::Unknown);
        // Non-numeric answers skip the bound checks.
        assert_eq!(judge(Some("ABCD"), &e), Verdict::Unknown);
        // A known correct answer overrides everything else.
        let e2 = Expected { correct: Some("17".into()), ..e };
        assert_eq!(judge(Some("17"), &e2), Verdict::Pass);
    }
}
