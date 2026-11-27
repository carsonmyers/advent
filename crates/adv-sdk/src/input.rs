//! [`Input`]: the puzzle input text with the kit's shaping methods attached.

use crate::kit::{self, Grid, Parsed};

/// The raw stdin text plus shortcuts to the kit's input-shaping functions.
///
/// Derefs to `str`, so `inp.trim()`, `inp.split(',')` etc. work too.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Input {
    text: String,
}

impl Input {
    pub fn new(text: impl Into<String>) -> Self {
        Input { text: text.into() }
    }
    /// The raw text exactly as read.
    pub fn text(&self) -> &str {
        &self.text
    }
    /// See [`kit::lines`].
    pub fn lines(&self) -> Vec<&str> {
        kit::lines(&self.text)
    }
    /// See [`kit::blocks`].
    pub fn blocks(&self) -> Vec<String> {
        kit::blocks(&self.text)
    }
    /// Alias of [`Input::blocks`].
    pub fn sections(&self) -> Vec<String> {
        kit::blocks(&self.text)
    }
    pub fn words(&self) -> Vec<&str> {
        kit::words(&self.text)
    }
    pub fn chars(&self) -> Vec<char> {
        kit::chars(&self.text)
    }
    pub fn ints(&self) -> Vec<i64> {
        kit::ints(&self.text)
    }
    pub fn uints(&self) -> Vec<i64> {
        kit::uints(&self.text)
    }
    pub fn floats(&self) -> Vec<f64> {
        kit::floats(&self.text)
    }
    pub fn int_rows(&self) -> Vec<Vec<i64>> {
        kit::int_rows(&self.text)
    }
    pub fn grid(&self) -> Grid<char> {
        kit::grid(&self.text)
    }
    pub fn digit_grid(&self) -> Grid<i64> {
        kit::digit_grid(&self.text)
    }
    /// Parse the whole input (minus trailing newlines) with a pattern. Panics on a bad pattern.
    pub fn parse(&self, pattern: &str) -> Option<Parsed> {
        kit::parse(pattern, self.text.trim_end_matches(['\r', '\n']))
    }
    /// See [`kit::parse_lines`].
    pub fn parse_lines(&self, pattern: &str) -> Vec<Option<Parsed>> {
        kit::parse_lines(pattern, &self.text)
    }
}

impl std::ops::Deref for Input {
    type Target = str;
    fn deref(&self) -> &str {
        &self.text
    }
}

impl From<&str> for Input {
    fn from(s: &str) -> Self {
        Input::new(s)
    }
}

impl From<String> for Input {
    fn from(s: String) -> Self {
        Input::new(s)
    }
}
