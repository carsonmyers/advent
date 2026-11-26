//! Sample inputs and expected answers: extracted ones (from providers) merged with user
//! overrides in `.adv/puzzles/<event>/<set>/<puzzle>/samples.toml`. **Types contract; IO WP 1a.**
//!
//! ```toml
//! [[part1]]
//! input = """..."""
//! expected = "143"
//! source = "user"     # "extracted" | "user"
//! ```

use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sample {
    pub input: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<String>,
    #[serde(default)]
    pub source: SampleSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SampleSource {
    #[default]
    Extracted,
    User,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SampleSet {
    pub part1: Vec<Sample>,
    pub part2: Vec<Sample>,
}

impl SampleSet {
    pub fn for_part(&self, part: u8) -> &[Sample] {
        match part {
            1 => &self.part1,
            _ => &self.part2,
        }
    }
    pub fn for_part_mut(&mut self, part: u8) -> &mut Vec<Sample> {
        match part {
            1 => &mut self.part1,
            _ => &mut self.part2,
        }
    }

    /// Merge: if the user set has samples for a part, they replace the extracted ones for that
    /// part entirely. Part 2 with no samples falls back to part 1's inputs with `expected = None`
    /// unless a part-2 expected answer was extracted. **WP 1a.**
    pub fn merged(extracted: &SampleSet, user: &SampleSet) -> SampleSet {
        let _ = (extracted, user);
        todo!("WP 1a: SampleSet::merged")
    }

    /// Missing file = empty set. **WP 1a.**
    pub fn load(path: &Path) -> std::io::Result<Self> {
        let _ = path;
        todo!("WP 1a: SampleSet::load")
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let _ = path;
        todo!("WP 1a: SampleSet::save")
    }
}
