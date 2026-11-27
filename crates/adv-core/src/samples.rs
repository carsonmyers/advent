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
    ///
    /// Concretely: an (extracted) part-2 sample whose `input` is blank borrows the input of the
    /// part-1 sample at the same index (or the first one) and keeps its own `expected`. This is
    /// how a provider records "part 2 reuses the example, new answer is X".
    pub fn merged(extracted: &SampleSet, user: &SampleSet) -> SampleSet {
        let pick = |u: &Vec<Sample>, e: &Vec<Sample>| if u.is_empty() { e.clone() } else { u.clone() };
        let part1 = pick(&user.part1, &extracted.part1);
        let mut part2 = pick(&user.part2, &extracted.part2);
        if part2.is_empty() {
            part2 = part1.iter().map(|s| Sample { input: s.input.clone(), expected: None, source: s.source }).collect();
        } else {
            for (i, s) in part2.iter_mut().enumerate() {
                if s.input.trim().is_empty()
                    && let Some(p1) = part1.get(i).or(part1.first())
                {
                    s.input = p1.input.clone();
                }
            }
            part2.retain(|s| !s.input.trim().is_empty());
        }
        SampleSet { part1, part2 }
    }

    /// Missing file = empty set. **WP 1a.**
    pub fn load(path: &Path) -> std::io::Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => toml::from_str(&text)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, format!("{}: {e}", path.display()))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e),
        }
    }

    /// Write as TOML (atomically), creating parent directories.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let text = toml::to_string_pretty(self).map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        crate::util::atomic_write(path, text.as_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(input: &str, expected: Option<&str>, source: SampleSource) -> Sample {
        Sample { input: input.into(), expected: expected.map(Into::into), source }
    }

    #[test]
    fn user_replaces_extracted_per_part() {
        let ex = SampleSet {
            part1: vec![s("a", Some("1"), SampleSource::Extracted)],
            part2: vec![s("b", Some("2"), SampleSource::Extracted)],
        };
        let user = SampleSet { part1: vec![s("u", Some("9"), SampleSource::User)], part2: vec![] };
        let m = SampleSet::merged(&ex, &user);
        assert_eq!(m.part1, user.part1);
        assert_eq!(m.part2, ex.part2);
        assert_eq!(SampleSet::merged(&ex, &SampleSet::default()), ex);
        let u2 = SampleSet { part1: vec![], part2: vec![s("x", None, SampleSource::User)] };
        assert_eq!(SampleSet::merged(&ex, &u2).part2, u2.part2);
    }

    #[test]
    fn part2_fallbacks() {
        // No part-2 samples at all: reuse part-1 inputs without expectations.
        let ex = SampleSet {
            part1: vec![s("a", Some("1"), SampleSource::Extracted), s("b", Some("2"), SampleSource::Extracted)],
            part2: vec![],
        };
        let m = SampleSet::merged(&ex, &SampleSet::default());
        assert_eq!(m.part2, vec![s("a", None, SampleSource::Extracted), s("b", None, SampleSource::Extracted)]);
        // Extracted part-2 expected answer with blank input borrows the part-1 input.
        let ex2 = SampleSet { part2: vec![s("", Some("42"), SampleSource::Extracted)], ..ex.clone() };
        assert_eq!(
            SampleSet::merged(&ex2, &SampleSet::default()).part2,
            vec![s("a", Some("42"), SampleSource::Extracted)]
        );
        // ...and user part-1 overrides feed that fallback.
        let user = SampleSet { part1: vec![s("u", Some("7"), SampleSource::User)], part2: vec![] };
        assert_eq!(SampleSet::merged(&ex2, &user).part2, vec![s("u", Some("42"), SampleSource::Extracted)]);
        assert_eq!(SampleSet::merged(&SampleSet::default(), &SampleSet::default()), SampleSet::default());
    }

    #[test]
    fn load_save_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("p").join("samples.toml");
        assert_eq!(SampleSet::load(&path).unwrap(), SampleSet::default());
        let set = SampleSet {
            part1: vec![s("1 2\n3 \"4\"\n\n'x'\n", Some("143"), SampleSource::User)],
            part2: vec![s("line\r\nwith crlf", None, SampleSource::Extracted)],
        };
        set.save(&path).unwrap();
        assert_eq!(SampleSet::load(&path).unwrap(), set);
        std::fs::write(&path, "[[part1]]\ninput = \"x\"\nexpected = \"1\"\nsource = \"user\"\n").unwrap();
        let loaded = SampleSet::load(&path).unwrap();
        assert_eq!(loaded.part1[0].source, SampleSource::User);
        assert!(loaded.part2.is_empty());
        std::fs::write(&path, "part1 = 3").unwrap();
        assert_eq!(SampleSet::load(&path).unwrap_err().kind(), std::io::ErrorKind::InvalidData);
    }
}
