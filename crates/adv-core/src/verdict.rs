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
    Fail { expected: String },
    /// Known wrong (previously rejected, or outside learned bounds).
    KnownWrong { reason: String },
    /// Nothing contradicts it; submitting is allowed.
    Unknown,
    NoAnswer,
}

/// Compare trimmed strings exactly. Numeric bound checks only apply when the answer parses as
/// an integer. **WP 1a.**
pub fn judge(answer: Option<&str>, expected: &Expected) -> Verdict {
    let _ = (answer, expected);
    todo!("WP 1a: verdict::judge")
}
