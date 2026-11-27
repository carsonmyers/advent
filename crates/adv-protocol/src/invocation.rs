//! How a solution program is invoked.
//!
//! Flags (all accept `--flag value` or `--flag=value`):
//!
//! | flag          | env              | default  | meaning                                   |
//! |---------------|------------------|----------|-------------------------------------------|
//! | `--event`     | `ADV_EVENT`      | `aoc`    | event/provider id                         |
//! | `--year`      | `ADV_YEAR`       | `0`      | puzzle set (AoC: year)                    |
//! | `--day`       | `ADV_DAY`        | `0`      | puzzle within the set (AoC: day)          |
//! | `--part`      | `ADV_PART`       | `1`      | part number                               |
//! | `--verbosity` | `ADV_VERBOSITY`  | `0`      | 0 answer · 1 +logs · 2 +frame snapshots · 3 +all patches |
//! | `--format`    | `ADV_FORMAT`     | `plain`  | `plain` (answer only on stdout) or `ndjson` |
//! | `--input`     | `ADV_INPUT`      | `real`   | `sample` or `real` (informational)        |
//!
//! `0` for year/day means "unknown" (manual runs such as `prog < input.txt`); the companion
//! always passes them. Flags take precedence over env vars. Unknown flags are ignored (forward compatibility).
//! The puzzle input is always supplied on stdin.

use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Format {
    /// Only the answer is printed to stdout; SDKs may send logs to stderr.
    #[default]
    Plain,
    /// Protocol messages as NDJSON on stdout.
    Ndjson,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InputKind {
    Sample,
    #[default]
    Real,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Invocation {
    pub event: String,
    pub year: u32,
    pub day: u32,
    pub part: u8,
    pub verbosity: u8,
    pub format: Format,
    pub input: InputKind,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum InvocationError {
    #[error("missing required option --{0}")]
    Missing(&'static str),
    #[error("invalid value {value:?} for --{flag}")]
    Invalid { flag: &'static str, value: String },
}

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Format::Plain => "plain",
            Format::Ndjson => "ndjson",
        })
    }
}

impl fmt::Display for InputKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            InputKind::Sample => "sample",
            InputKind::Real => "real",
        })
    }
}

impl Invocation {
    pub fn new(event: impl Into<String>, year: u32, day: u32, part: u8) -> Self {
        Self { event: event.into(), year, day, part, verbosity: 0, format: Format::Plain, input: InputKind::Real }
    }

    /// Command-line arguments to append to the solution's run command.
    pub fn to_args(&self) -> Vec<String> {
        vec![
            "--event".into(),
            self.event.clone(),
            "--year".into(),
            self.year.to_string(),
            "--day".into(),
            self.day.to_string(),
            "--part".into(),
            self.part.to_string(),
            "--verbosity".into(),
            self.verbosity.to_string(),
            "--format".into(),
            self.format.to_string(),
            "--input".into(),
            self.input.to_string(),
        ]
    }

    /// Environment variables mirroring [`Self::to_args`].
    pub fn to_env(&self) -> Vec<(String, String)> {
        vec![
            ("ADV_EVENT".into(), self.event.clone()),
            ("ADV_YEAR".into(), self.year.to_string()),
            ("ADV_DAY".into(), self.day.to_string()),
            ("ADV_PART".into(), self.part.to_string()),
            ("ADV_VERBOSITY".into(), self.verbosity.to_string()),
            ("ADV_FORMAT".into(), self.format.to_string()),
            ("ADV_INPUT".into(), self.input.to_string()),
        ]
    }

    /// Parse from process args (excluding argv[0]) with env fallback. Used by the Rust SDK;
    /// other SDKs reimplement the same rules.
    pub fn parse<I, S>(args: I, env: impl Fn(&str) -> Option<String>) -> Result<Self, InvocationError>
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        let args: Vec<String> = args.into_iter().map(|s| s.as_ref().to_string()).collect();
        let get = |flag: &str| -> Option<String> {
            let long = format!("--{flag}");
            let eq = format!("--{flag}=");
            let mut i = 0;
            let mut found = None;
            while i < args.len() {
                if args[i] == long {
                    found = args.get(i + 1).cloned();
                    i += 1;
                } else if let Some(v) = args[i].strip_prefix(&eq) {
                    found = Some(v.to_string());
                }
                i += 1;
            }
            found.or_else(|| env(&format!("ADV_{}", flag.to_ascii_uppercase())))
        };
        fn num<T: std::str::FromStr>(flag: &'static str, v: String) -> Result<T, InvocationError> {
            v.trim().parse().map_err(|_| InvocationError::Invalid { flag, value: v })
        }
        let year = match get("year") {
            Some(v) => num("year", v)?,
            None => 0,
        };
        let day = match get("day") {
            Some(v) => num("day", v)?,
            None => 0,
        };
        let part = match get("part") {
            Some(v) => num("part", v)?,
            None => 1,
        };
        let verbosity = match get("verbosity") {
            Some(v) => num("verbosity", v)?,
            None => 0,
        };
        let format = match get("format").as_deref() {
            None | Some("plain") => Format::Plain,
            Some("ndjson") => Format::Ndjson,
            Some(v) => return Err(InvocationError::Invalid { flag: "format", value: v.into() }),
        };
        let input = match get("input").as_deref() {
            None | Some("real") => InputKind::Real,
            Some("sample") => InputKind::Sample,
            Some(v) => return Err(InvocationError::Invalid { flag: "input", value: v.into() }),
        };
        Ok(Self { event: get("event").unwrap_or_else(|| "aoc".into()), year, day, part, verbosity, format, input })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn args_roundtrip() {
        let mut inv = Invocation::new("aoc", 2025, 3, 2);
        inv.verbosity = 2;
        inv.format = Format::Ndjson;
        inv.input = InputKind::Sample;
        assert_eq!(Invocation::parse(inv.to_args(), |_| None).unwrap(), inv);
    }

    #[test]
    fn env_fallback_and_equals_syntax() {
        let env = |k: &str| match k {
            "ADV_YEAR" => Some("2024".to_string()),
            "ADV_PART" => Some("2".to_string()),
            _ => None,
        };
        let inv = Invocation::parse(["--day=7", "--unknown", "x"], env).unwrap();
        assert_eq!((inv.year, inv.day, inv.part, inv.verbosity), (2024, 7, 2, 0));
        assert_eq!(inv.format, Format::Plain);
        assert_eq!(inv.event, "aoc");
    }

    #[test]
    fn errors() {
        let manual = Invocation::parse(["--part", "2"], |_| None).unwrap();
        assert_eq!((manual.year, manual.day, manual.part), (0, 0, 2));
        assert!(matches!(
            Invocation::parse(["--year", "x", "--day", "1"], |_| None),
            Err(InvocationError::Invalid { flag: "year", .. })
        ));
    }
}
