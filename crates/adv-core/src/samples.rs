//! Sample inputs and expected answers.
//!
//! Two files share one shape: the provider's cache (`<cache>/<event>/<set>/<puzzle>/samples.toml`,
//! the **fetched** samples) and the user's file (`.adv/puzzles/<event>/<set>/<puzzle>/samples.toml`,
//! **your changes on top**). A sample is not tied to one part: its `expected` map says which parts
//! it applies to (key present) and the answer for each (`""` = applies, answer unknown). Any
//! number of parts is allowed.
//!
//! ```toml
//! [[sample]]
//! input = "2x3x4"
//! source = "extracted"          # "extracted" | "user" | "ai"
//! expected = { "1" = "58", "2" = "34" }
//!
//! # user file only:
//! [[sample]]
//! input = "1x1x10"
//! source = "user"
//! replaces = "<input hash>"     # an edited copy of this fetched sample (keeps its position)
//! expected = { "1" = "43" }
//!
//! [[hidden]]                    # fetched sample removed from part 2 only
//! of = "<input hash>"
//! part = 2
//! ```
//!
//! **Merging** ([`SampleSet::merge`]): the fetched samples in order (fetched samples with the same
//! input are combined), each minus the parts the user hid, each followed by the user's samples
//! that `replace` it; then every other user sample. Adding a sample never touches the fetched
//! ones, so a re-fetch with a better extractor updates them and keeps your additions.
//!
//! **Editing** goes through [`SampleSet::set_sample`], [`SampleSet::remove_sample`] and
//! [`SampleSet::reset`] on the *user* set, addressed by the index in the merged list. Editing a
//! fetched sample hides it and adds the edited copy with `replaces`. Each edit returns a
//! [`Remap`] so callers can carry per-sample state (run results) over with [`Merged::index_map`].
//!
//! **Old files** (`[[part1]]` / `[[part2]]` lists) still load: identical inputs become one sample
//! with both parts, and a blank part-2 input reuses part 1's input at the same index (or the
//! first). The new format is written on the next save.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sample {
    pub input: String,
    #[serde(default)]
    pub source: SampleSource,
    /// User file only: input hash of the fetched sample this one is an edited copy of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaces: Option<String>,
    /// Part → expected answer. Key present = the sample applies to that part; `""` = unknown.
    #[serde(default, with = "part_keys")]
    pub expected: BTreeMap<u8, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SampleSource {
    #[default]
    Extracted,
    User,
    Ai,
}

/// A fetched sample (by [`input_hash`]) removed from one part.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hidden {
    pub of: String,
    pub part: u8,
}

/// A list of samples plus (user file only) the hidden fetched (sample, part) pairs. A merged set
/// ([`SampleSet::merge`]) has no `hidden` entries.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "RawSet")]
pub struct SampleSet {
    #[serde(rename = "sample", skip_serializing_if = "Vec::is_empty")]
    pub samples: Vec<Sample>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hidden: Vec<Hidden>,
}

/// One sample as seen from one part ([`SampleSet::for_part`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartSample {
    /// Index in the (merged) list: the `InputKindKey::Sample` index and the edit address.
    pub index: usize,
    pub input: String,
    /// `None` = unknown answer.
    pub expected: Option<String>,
    pub source: SampleSource,
}

/// Where an entry of a merged list comes from: a fetched sample (by input hash) or the user
/// sample at this index of the user file.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum EntryId {
    Fetched(String),
    User(usize),
}

/// A merged list with the origin of each entry (`ids[i]` belongs to `set.samples[i]`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Merged {
    pub set: SampleSet,
    pub ids: Vec<EntryId>,
}

/// How an edit renamed merged entries: `(old, new)` pairs; `new = None` means the entry is gone.
/// Entries not listed keep their id.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Remap(pub Vec<(EntryId, Option<EntryId>)>);

impl Remap {
    pub fn apply(&self, id: &EntryId) -> Option<EntryId> {
        match self.0.iter().find(|(o, _)| o == id) {
            Some((_, n)) => n.clone(),
            None => Some(id.clone()),
        }
    }
}

/// Stable identity of a sample input: FNV-1a 64 of the input with CRLF → LF and trailing
/// newlines removed, as 16 hex digits. Stable across runs and platforms.
pub fn input_hash(input: &str) -> String {
    let norm = input.replace("\r\n", "\n");
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in norm.trim_end_matches('\n').bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

impl Sample {
    pub fn new(input: impl Into<String>, source: SampleSource) -> Self {
        Self { input: input.into(), source, ..Default::default() }
    }

    /// Builder: apply to `part` with this expected answer (`""` = unknown).
    pub fn with(mut self, part: u8, expected: impl Into<String>) -> Self {
        self.expected.insert(part, expected.into());
        self
    }

    pub fn applies(&self, part: u8) -> bool {
        self.expected.contains_key(&part)
    }

    /// The known answer for `part` (`None` if unknown or the sample does not apply).
    pub fn expected_for(&self, part: u8) -> Option<&str> {
        self.expected.get(&part).map(String::as_str).filter(|e| !e.trim().is_empty())
    }

    /// [`input_hash`] of the input.
    pub fn hash(&self) -> String {
        input_hash(&self.input)
    }
}

impl SampleSet {
    /// The samples that apply to `part`, with their merged-list index. Call on a merged set.
    pub fn for_part(&self, part: u8) -> Vec<PartSample> {
        self.samples
            .iter()
            .enumerate()
            .filter(|(_, s)| s.applies(part))
            .map(|(index, s)| PartSample {
                index,
                input: s.input.clone(),
                expected: s.expected_for(part).map(str::to_string),
                source: s.source,
            })
            .collect()
    }

    /// Position (0-based) of merged index `index` among `part`'s samples ("sample N" labels).
    pub fn position_in_part(&self, part: u8, index: usize) -> Option<usize> {
        if !self.samples.get(index)?.applies(part) {
            return None;
        }
        Some(self.samples[..index].iter().filter(|s| s.applies(part)).count())
    }

    /// Whether no sample applies to `part`.
    pub fn part_is_empty(&self, part: u8) -> bool {
        !self.samples.iter().any(|s| s.applies(part))
    }

    fn is_hidden(&self, hash: &str, part: u8) -> bool {
        self.hidden.iter().any(|h| h.of == hash && h.part == part)
    }

    fn hide(&mut self, hash: &str, part: u8) {
        if !self.is_hidden(hash, part) {
            self.hidden.push(Hidden { of: hash.to_string(), part });
        }
    }

    /// The merged list ([`merge`](Self::merge)) without the origins.
    pub fn merged(extracted: &SampleSet, user: &SampleSet) -> SampleSet {
        Self::merge(extracted, user).set
    }

    /// Fetched samples (combined by input) minus hidden parts, each followed by the user samples
    /// replacing it, then the other user samples. User-file entries marked `extracted` that
    /// duplicate a fetched input (copies an old version seeded the file with) are skipped, and so
    /// are user samples that only repeat a fetched one (same input; each of their parts fetched
    /// with the same answer, or no answer given); entries that apply to no part are skipped.
    pub fn merge(extracted: &SampleSet, user: &SampleSet) -> Merged {
        let mut fetched: Vec<(String, Sample)> = Vec::new();
        for s in &extracted.samples {
            let h = s.hash();
            match fetched.iter_mut().find(|(fh, _)| *fh == h) {
                Some((_, f)) => {
                    for (p, e) in &s.expected {
                        let slot = f.expected.entry(*p).or_default();
                        if slot.trim().is_empty() {
                            *slot = e.clone();
                        }
                    }
                }
                None => fetched.push((h, Sample { replaces: None, ..s.clone() })),
            }
        }
        let hashes: HashSet<&str> = fetched.iter().map(|(h, _)| h.as_str()).collect();
        let mut out = Merged::default();
        let mut push = |s: Sample, id: EntryId| {
            if !s.expected.is_empty() {
                out.set.samples.push(s);
                out.ids.push(id);
            }
        };
        let user_copy = |u: &Sample| Sample {
            source: if u.source == SampleSource::Extracted { SampleSource::User } else { u.source },
            ..u.clone()
        };
        for (h, f) in &fetched {
            let mut v = f.clone();
            v.expected.retain(|p, _| !user.is_hidden(h, *p));
            push(v, EntryId::Fetched(h.clone()));
            for (j, u) in user.samples.iter().enumerate().filter(|(_, u)| u.replaces.as_deref() == Some(h)) {
                push(user_copy(u), EntryId::User(j));
            }
        }
        // A user sample that says nothing the fetched sample with the same input doesn't already
        // say (same parts, same answers or none) is a duplicate: typed in by hand before
        // extraction found it, or suggested again. Compared with the fetched sample as fetched,
        // so removing that one from a part doesn't bring the duplicate back.
        let duplicate = |u: &Sample| {
            let h = u.hash();
            fetched.iter().find(|(fh, _)| *fh == h).is_some_and(|(_, f)| {
                u.expected
                    .iter()
                    .all(|(p, a)| f.expected.get(p).is_some_and(|fa| a.trim().is_empty() || a.trim() == fa.trim()))
            })
        };
        for (j, u) in user.samples.iter().enumerate() {
            if u.replaces.as_deref().is_some_and(|r| hashes.contains(r))
                || (u.source == SampleSource::Extracted && hashes.contains(u.hash().as_str()))
                || (u.replaces.is_none() && duplicate(u))
            {
                continue;
            }
            push(user_copy(u), EntryId::User(j));
        }
        out
    }

    /// Edit the **user** set: replace merged entry `index`, or add (`None`). Replacing a fetched
    /// sample hides it (for the parts it showed) and adds the edited copy with `replaces`, so it
    /// keeps its position. The sample must apply to at least one part; its `source` becomes
    /// `user` (unless `ai`).
    pub fn set_sample(&mut self, extracted: &SampleSet, index: Option<usize>, sample: Sample) -> Result<Remap, String> {
        if sample.expected.is_empty() {
            return Err("a sample must apply to at least one part".into());
        }
        let source = if sample.source == SampleSource::Ai { SampleSource::Ai } else { SampleSource::User };
        let mut sample = Sample { source, replaces: None, ..sample };
        let Some(i) = index else {
            self.samples.push(sample);
            return Ok(Remap::default());
        };
        let merged = Self::merge(extracted, self);
        match merged.ids.get(i) {
            None => Err(format!("no sample #{i}")),
            Some(EntryId::User(j)) => {
                sample.replaces = self.samples[*j].replaces.clone();
                self.samples[*j] = sample;
                Ok(Remap::default())
            }
            Some(EntryId::Fetched(h)) => {
                for p in merged.set.samples[i].expected.keys() {
                    self.hide(h, *p);
                }
                sample.replaces = Some(h.clone());
                self.samples.push(sample);
                Ok(Remap(vec![(EntryId::Fetched(h.clone()), Some(EntryId::User(self.samples.len() - 1)))]))
            }
        }
    }

    /// Edit the **user** set: take merged entry `index` away from `part`. A user sample left with
    /// no part is deleted; a fetched sample is hidden for that part.
    pub fn remove_sample(&mut self, extracted: &SampleSet, index: usize, part: u8) -> Result<Remap, String> {
        let merged = Self::merge(extracted, self);
        let Some(id) = merged.ids.get(index) else { return Err(format!("no sample #{index}")) };
        if !merged.set.samples[index].applies(part) {
            return Err(format!("sample #{index} is not a part {part} sample"));
        }
        match id {
            EntryId::Fetched(h) => {
                self.hide(h, part);
                Ok(Remap::default())
            }
            EntryId::User(j) => {
                let j = *j;
                self.samples[j].expected.remove(&part);
                if !self.samples[j].expected.is_empty() {
                    return Ok(Remap::default());
                }
                self.samples.remove(j);
                Ok(shift_after_removal(&[j], self.samples.len() + 1, |_| None))
            }
        }
    }

    /// Edit the **user** set: "reset to fetched samples". Clears the hidden list and drops the
    /// edited copies of fetched samples; samples you added are kept.
    pub fn reset(&mut self, extracted: &SampleSet) -> Remap {
        let hashes: HashSet<String> = extracted.samples.iter().map(Sample::hash).collect();
        let old_len = self.samples.len();
        let removed: Vec<usize> = (0..old_len).filter(|j| self.samples[*j].replaces.is_some()).collect();
        let targets: Vec<Option<String>> = self.samples.iter().map(|s| s.replaces.clone()).collect();
        self.hidden.clear();
        self.samples.retain(|s| s.replaces.is_none());
        shift_after_removal(&removed, old_len, |j| {
            targets[j].clone().filter(|h| hashes.contains(h)).map(EntryId::Fetched)
        })
    }

    /// Missing file = empty set. Old `[[part1]]`/`[[part2]]` files are converted.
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

impl Merged {
    /// For each entry of `self` (the list before an edit), its index in `new` (after it), given
    /// the edit's [`Remap`]. `None` = the entry is gone.
    pub fn index_map(&self, new: &Merged, remap: &Remap) -> Vec<Option<usize>> {
        self.ids.iter().map(|id| remap.apply(id).and_then(|n| new.ids.iter().position(|x| *x == n))).collect()
    }
}

/// Remap for deleting the user samples at `removed` (sorted) out of `old_len`: each removed one
/// maps to `gone(j)`, later ones shift down.
fn shift_after_removal(removed: &[usize], old_len: usize, gone: impl Fn(usize) -> Option<EntryId>) -> Remap {
    let mut out = Vec::new();
    let mut shift = 0;
    for j in 0..old_len {
        if removed.contains(&j) {
            shift += 1;
            out.push((EntryId::User(j), gone(j)));
        } else if shift > 0 {
            out.push((EntryId::User(j), Some(EntryId::User(j - shift))));
        }
    }
    Remap(out)
}

/// The file shape on disk, current and old.
#[derive(Deserialize, Default)]
#[serde(default)]
struct RawSet {
    sample: Vec<Sample>,
    hidden: Vec<Hidden>,
    part1: Vec<OldSample>,
    part2: Vec<OldSample>,
}

#[derive(Deserialize)]
struct OldSample {
    input: String,
    #[serde(default)]
    expected: Option<String>,
    #[serde(default)]
    source: SampleSource,
}

impl From<RawSet> for SampleSet {
    fn from(raw: RawSet) -> Self {
        let mut set = SampleSet { samples: raw.sample, hidden: raw.hidden };
        let add = |set: &mut SampleSet, part: u8, input: String, o: &OldSample| {
            let expected = o.expected.clone().unwrap_or_default();
            let h = input_hash(&input);
            match set.samples.iter_mut().find(|s| s.hash() == h) {
                Some(s) => {
                    s.expected.entry(part).or_insert(expected);
                }
                None => set.samples.push(Sample::new(input, o.source).with(part, expected)),
            }
        };
        for o in &raw.part1 {
            add(&mut set, 1, o.input.clone(), o);
        }
        for (i, o) in raw.part2.iter().enumerate() {
            let input = if o.input.trim().is_empty() {
                match raw.part1.get(i).or(raw.part1.first()) {
                    Some(p1) => p1.input.clone(),
                    None => continue,
                }
            } else {
                o.input.clone()
            };
            add(&mut set, 2, input, o);
        }
        set
    }
}

/// TOML keys are strings: (de)serialize the part map as `{ "1" = "...", ... }`.
mod part_keys {
    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use std::collections::BTreeMap;

    pub fn serialize<S: Serializer>(map: &BTreeMap<u8, String>, s: S) -> Result<S::Ok, S::Error> {
        map.iter().map(|(k, v)| (k.to_string(), v)).collect::<BTreeMap<_, _>>().serialize(s)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<BTreeMap<u8, String>, D::Error> {
        let raw = BTreeMap::<String, String>::deserialize(d)?;
        raw.into_iter()
            .map(|(k, v)| {
                k.trim().parse::<u8>().map(|k| (k, v)).map_err(|_| serde::de::Error::custom(format!("bad part {k:?}")))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ex(input: &str, parts: &[(u8, &str)]) -> Sample {
        parts.iter().fold(Sample::new(input, SampleSource::Extracted), |s, (p, e)| s.with(*p, *e))
    }
    fn us(input: &str, parts: &[(u8, &str)]) -> Sample {
        Sample { source: SampleSource::User, ..ex(input, parts) }
    }
    fn set(samples: Vec<Sample>) -> SampleSet {
        SampleSet { samples, hidden: vec![] }
    }
    fn inputs(s: &SampleSet, part: u8) -> Vec<String> {
        s.for_part(part).into_iter().map(|p| p.input).collect()
    }

    #[test]
    fn hash_is_stable_and_normalized() {
        assert_eq!(input_hash("a\r\nb\r\n"), input_hash("a\nb"));
        assert_ne!(input_hash("a\nb"), input_hash("a\nc"));
        assert_eq!(input_hash(""), "cbf29ce484222325");
        assert_eq!(input_hash("a"), "af63dc4c8601ec8c");
    }

    #[test]
    fn for_part_and_positions() {
        let s = set(vec![ex("a", &[(1, "1")]), ex("b", &[(2, "")]), ex("c", &[(1, "3"), (2, "4")])]);
        let p1 = s.for_part(1);
        assert_eq!(p1.iter().map(|p| p.index).collect::<Vec<_>>(), vec![0, 2]);
        assert_eq!(p1[1].expected.as_deref(), Some("3"));
        let p2 = s.for_part(2);
        assert_eq!(p2[0].expected, None, "\"\" = unknown");
        assert_eq!(s.position_in_part(2, 2), Some(1));
        assert_eq!(s.position_in_part(1, 1), None);
        assert!(s.part_is_empty(3));
    }

    #[test]
    fn user_duplicates_of_fetched_samples_are_not_shown_twice() {
        let fetched = set(vec![ex("(())", &[(1, "0")]), ex(")", &[(2, "1")]), ex("((", &[(1, "2")])]);
        let mut user = set(vec![
            us("(())\n", &[(1, "0")]), // typed in before extraction found it
            us(")", &[(2, "")]),       // no answer: nothing new
            us("((", &[(1, "9")]),     // different answer: kept
            us("()", &[(1, "0")]),     // not fetched: kept
            Sample { source: SampleSource::Ai, ..us(")", &[(1, "1"), (2, "1")]) }, // adds part 1: kept
        ]);
        let m = SampleSet::merged(&fetched, &user);
        assert_eq!(inputs(&m, 1), vec!["(())", "((", "((", "()", ")"]);
        assert_eq!(inputs(&m, 2), vec![")", ")"]);
        // Removing the fetched sample does not bring the duplicate back.
        let i = m.samples.iter().position(|s| s.input == "(())").unwrap();
        user.remove_sample(&fetched, i, 1).unwrap();
        assert!(!inputs(&SampleSet::merged(&fetched, &user), 1).contains(&"(())".to_string()));
    }

    #[test]
    fn merge_appends_user_samples_and_keeps_fetched() {
        let fetched = set(vec![ex("a", &[(1, "1")]), ex("b", &[(2, "2")])]);
        let user = set(vec![us("u", &[(1, "9")])]);
        let m = SampleSet::merge(&fetched, &user);
        assert_eq!(inputs(&m.set, 1), vec!["a", "u"]);
        assert_eq!(inputs(&m.set, 2), vec!["b"]);
        assert_eq!(m.ids[2], EntryId::User(0));
        assert!(m.set.hidden.is_empty());
        // A re-fetch with more samples keeps the addition.
        let refetched = set(vec![ex("a", &[(1, "1")]), ex("a2", &[(1, "5")]), ex("b", &[(2, "2")])]);
        assert_eq!(inputs(&SampleSet::merged(&refetched, &user), 1), vec!["a", "a2", "u"]);
    }

    #[test]
    fn merge_combines_same_input_and_never_copies_part1_into_part2() {
        let fetched = set(vec![ex("a\n", &[(1, "1")]), ex("a", &[(2, "2")]), ex("b", &[(1, "")])]);
        let m = SampleSet::merged(&fetched, &SampleSet::default());
        assert_eq!(m.samples.len(), 2);
        assert_eq!(m.samples[0].expected, BTreeMap::from([(1, "1".into()), (2, "2".into())]));
        assert_eq!(inputs(&m, 2), vec!["a\n"]);
    }

    #[test]
    fn hidden_parts_are_removed() {
        let fetched = set(vec![ex("a", &[(1, "1"), (2, "2")]), ex("b", &[(1, "3")])]);
        let user = SampleSet {
            samples: vec![],
            hidden: vec![Hidden { of: input_hash("a"), part: 2 }, Hidden { of: input_hash("b"), part: 1 }],
        };
        let m = SampleSet::merged(&fetched, &user);
        assert_eq!(m.samples, vec![ex("a", &[(1, "1")])]);
    }

    #[test]
    fn editing_a_fetched_sample_keeps_its_position() {
        let fetched = set(vec![ex("a", &[(1, "1")]), ex("b", &[(1, "2"), (2, "3")])]);
        let mut user = set(vec![us("u", &[(1, "9")])]);
        let before = SampleSet::merge(&fetched, &user);
        let remap = user.set_sample(&fetched, Some(1), ex("b2", &[(1, "2"), (2, "4")])).unwrap();
        assert_eq!(user.samples[1].replaces.as_deref(), Some(input_hash("b").as_str()));
        assert_eq!(user.samples[1].source, SampleSource::User);
        assert_eq!(user.hidden.len(), 2);
        let after = SampleSet::merge(&fetched, &user);
        assert_eq!(inputs(&after.set, 1), vec!["a", "b2", "u"]);
        assert_eq!(before.index_map(&after, &remap), vec![Some(0), Some(1), Some(2)]);
        // Editing the copy again edits it in place.
        user.set_sample(&fetched, Some(1), us("b3", &[(2, "4")])).unwrap();
        assert_eq!(user.samples.len(), 2);
        assert_eq!(inputs(&SampleSet::merged(&fetched, &user), 2), vec!["b3"]);
        // Adding appends; errors.
        user.set_sample(&fetched, None, us("n", &[(1, "")])).unwrap();
        assert_eq!(inputs(&SampleSet::merged(&fetched, &user), 1), vec!["a", "u", "n"]);
        assert!(user.set_sample(&fetched, Some(9), us("x", &[(1, "")])).is_err());
        assert!(user.set_sample(&fetched, None, us("x", &[])).is_err());
    }

    #[test]
    fn removing_per_part() {
        let fetched = set(vec![ex("a", &[(1, "1"), (2, "2")])]);
        let mut user = set(vec![us("u", &[(1, "9"), (2, "8")]), us("v", &[(1, "7")])]);
        // Fetched: hidden for that part only.
        user.remove_sample(&fetched, 0, 2).unwrap();
        assert_eq!(user.hidden, vec![Hidden { of: input_hash("a"), part: 2 }]);
        let m = SampleSet::merged(&fetched, &user);
        assert_eq!(inputs(&m, 1), vec!["a", "u", "v"]);
        assert_eq!(inputs(&m, 2), vec!["u"]);
        assert!(user.remove_sample(&fetched, 0, 2).is_err(), "no longer a part 2 sample");
        // User: part removed from the map, deleted when empty (later ones shift down).
        user.remove_sample(&fetched, 1, 1).unwrap();
        assert_eq!(user.samples[0].expected.keys().copied().collect::<Vec<_>>(), vec![2]);
        let before = SampleSet::merge(&fetched, &user);
        let remap = user.remove_sample(&fetched, 1, 2).unwrap();
        assert_eq!(user.samples.len(), 1);
        let after = SampleSet::merge(&fetched, &user);
        assert_eq!(before.index_map(&after, &remap), vec![Some(0), None, Some(1)]);
    }

    #[test]
    fn reset_restores_fetched_and_keeps_additions() {
        let fetched = set(vec![ex("a", &[(1, "1")]), ex("b", &[(1, "2")])]);
        let mut user = set(vec![us("added", &[(1, "")])]);
        user.set_sample(&fetched, Some(0), us("a2", &[(1, "1")])).unwrap();
        user.remove_sample(&fetched, 1, 1).unwrap(); // hide "b" ([a2, b, added])
        let before = SampleSet::merge(&fetched, &user);
        assert_eq!(inputs(&before.set, 1), vec!["a2", "added"]);
        let remap = user.reset(&fetched);
        assert!(user.hidden.is_empty());
        let after = SampleSet::merge(&fetched, &user);
        assert_eq!(inputs(&after.set, 1), vec!["a", "b", "added"]);
        assert_eq!(before.index_map(&after, &remap), vec![Some(0), Some(2)]);
    }

    #[test]
    fn old_format_converts() {
        let old = "[[part1]]\ninput = \"x\"\nexpected = \"1\"\nsource = \"user\"\n\
                   [[part1]]\ninput = \"y\"\n\
                   [[part2]]\ninput = \"\"\nexpected = \"2\"\n\
                   [[part2]]\ninput = \"y\"\nexpected = \"3\"\n\
                   [[part2]]\ninput = \"z\"\n";
        let s: SampleSet = toml::from_str(old).unwrap();
        assert_eq!(s.samples.len(), 3);
        assert_eq!(s.samples[0].source, SampleSource::User);
        assert_eq!(s.samples[0].expected, BTreeMap::from([(1, "1".into()), (2, "2".into())]));
        assert_eq!(s.samples[1].expected, BTreeMap::from([(1, "".into()), (2, "3".into())]));
        assert_eq!(s.samples[2].expected, BTreeMap::from([(2, "".into())]));
        // Blank part-2 input without any part 1: dropped.
        let s: SampleSet = toml::from_str("[[part2]]\ninput = \"\"\nexpected = \"2\"\n").unwrap();
        assert!(s.samples.is_empty());
        // Old user files seeded with extracted copies: the copies don't duplicate fetched ones.
        let fetched = set(vec![ex("x", &[(1, "1")])]);
        let user: SampleSet = toml::from_str("[[part1]]\ninput = \"x\"\nexpected = \"1\"\n").unwrap();
        assert_eq!(SampleSet::merged(&fetched, &user).samples.len(), 1);
    }

    #[test]
    fn load_save_roundtrip() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("p").join("samples.toml");
        assert_eq!(SampleSet::load(&path).unwrap(), SampleSet::default());
        let mut s = SampleSet {
            samples: vec![us("1 2\n3 \"4\"\n\n'x'\n", &[(1, "143"), (2, "")]), ex("line\r\nwith crlf", &[(2, "7")])],
            hidden: vec![Hidden { of: input_hash("q"), part: 2 }],
        };
        s.samples[0].replaces = Some(input_hash("q"));
        s.save(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("[[sample]]") && !text.contains("part1"), "{text}");
        assert_eq!(SampleSet::load(&path).unwrap(), s);
        std::fs::write(&path, "[[sample]]\ninput = \"x\"\nexpected = { \"1\" = \"5\" }\nsource = \"ai\"\n").unwrap();
        let loaded = SampleSet::load(&path).unwrap();
        assert_eq!(loaded.samples[0].source, SampleSource::Ai);
        assert_eq!(loaded.samples[0].expected_for(1), Some("5"));
        std::fs::write(&path, "[[sample]]\ninput = \"x\"\nexpected = { \"one\" = \"5\" }\n").unwrap();
        assert_eq!(SampleSet::load(&path).unwrap_err().kind(), std::io::ErrorKind::InvalidData);
        std::fs::write(&path, "part1 = 3").unwrap();
        assert_eq!(SampleSet::load(&path).unwrap_err().kind(), std::io::ErrorKind::InvalidData);
    }
}
