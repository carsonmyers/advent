//! Heuristic input-shape sniffing. **Contract; implementation WP 1a.**

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "shape", rename_all = "snake_case")]
pub enum InputShape {
    /// One line of text (possibly long).
    SingleLine { len: usize },
    /// Rectangular grid of digits.
    DigitGrid { width: usize, height: usize },
    /// Rectangular grid of characters.
    CharGrid { width: usize, height: usize },
    /// Every line is whitespace/comma separated integers; `per_line` if constant.
    NumberRows { rows: usize, per_line: Option<usize> },
    /// Blank-line separated sections, each with its own shape.
    Sections { parts: Vec<InputShape> },
    /// Lines share a common pattern, e.g. `"{} -> {}"` (numbers and words replaced by `{}`).
    Pattern { rows: usize, pattern: String },
    /// Anything else.
    Lines { rows: usize },
}

impl InputShape {
    /// One-line human description, e.g. `"140×140 char grid"`. **WP 1a.**
    pub fn describe(&self) -> String {
        todo!("WP 1a: InputShape::describe")
    }
    /// Language-neutral kit hint id used by templates: `grid`, `digit_grid`, `int_rows`,
    /// `ints`, `sections`, `parse_lines`, `lines`. **WP 1a.**
    pub fn hint(&self) -> &'static str {
        todo!("WP 1a: InputShape::hint")
    }
}

/// Sniff an input. Must be fast on 1 MB inputs. **WP 1a.**
pub fn sniff(input: &str) -> InputShape {
    let _ = input;
    todo!("WP 1a: shape::sniff")
}
