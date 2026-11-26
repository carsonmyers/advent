//! Shared building blocks for the primitive states: highlight sets, a fast hasher, op helpers.

use crate::VizError;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::borrow::Borrow;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hash, Hasher};

/// A small, fast, non-cryptographic hasher (the "Fx" hash used by rustc). Used for the
/// per-cell highlight maps and the grid symbol interner, where SipHash would dominate.
#[derive(Default, Clone, Copy)]
pub struct FxHasher {
    hash: u64,
}

const SEED: u64 = 0x51_7c_c1_b7_27_22_0a_95;

impl FxHasher {
    #[inline]
    fn add(&mut self, w: u64) {
        self.hash = (self.hash.rotate_left(5) ^ w).wrapping_mul(SEED);
    }
}

impl Hasher for FxHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        let (chunks, rest) = bytes.as_chunks::<8>();
        for c in chunks {
            self.add(u64::from_le_bytes(*c));
        }
        if !rest.is_empty() {
            let mut buf = [0u8; 8];
            buf[..rest.len()].copy_from_slice(rest);
            self.add(u64::from_le_bytes(buf));
        }
    }
    #[inline]
    fn write_u8(&mut self, i: u8) {
        self.add(i as u64);
    }
    #[inline]
    fn write_u32(&mut self, i: u32) {
        self.add(i as u64);
    }
    #[inline]
    fn write_u64(&mut self, i: u64) {
        self.add(i);
    }
    #[inline]
    fn write_i64(&mut self, i: i64) {
        self.add(i as u64);
    }
    #[inline]
    fn write_usize(&mut self, i: usize) {
        self.add(i as u64);
    }
    #[inline]
    fn finish(&self) -> u64 {
        self.hash
    }
}

/// `BuildHasher` for [`FxHasher`].
pub type FxBuild = BuildHasherDefault<FxHasher>;
/// `HashMap` with [`FxHasher`].
pub type FxHashMap<K, V> = HashMap<K, V, FxBuild>;

/// Sticky highlight sets: style name → set of keys (cells, indices, ids, ...).
///
/// Each `add` call gets a sequence number; a key may be in several styles at once and
/// [`Highlights::style_of`] returns the style whose `add` touched the key **most recently**.
/// Styles are kept in first-added order. Lookups cost one hash probe per style (styles are few).
#[derive(Debug, Clone)]
pub struct Highlights<K: Eq + Hash> {
    sets: Vec<(String, FxHashMap<K, u64>)>,
    seq: u64,
}

impl<K: Eq + Hash> Default for Highlights<K> {
    fn default() -> Self {
        Self { sets: Vec::new(), seq: 0 }
    }
}

impl<K: Eq + Hash + Clone> Highlights<K> {
    pub fn new() -> Self {
        Self::default()
    }

    /// Add `keys` to `style` (re-adding an existing key refreshes its recency).
    pub fn add<I: IntoIterator<Item = K>>(&mut self, style: &str, keys: I) {
        self.seq += 1;
        let seq = self.seq;
        let set = match self.sets.iter().position(|(s, _)| s == style) {
            Some(i) => &mut self.sets[i].1,
            None => {
                self.sets.push((style.to_string(), FxHashMap::default()));
                &mut self.sets.last_mut().unwrap().1
            }
        };
        for k in keys {
            set.insert(k, seq);
        }
    }

    /// Clear one style, or everything when `style` is `None`.
    pub fn clear(&mut self, style: Option<&str>) {
        match style {
            None => self.sets.clear(),
            Some(s) => self.sets.retain(|(n, _)| n != s),
        }
    }

    /// The most recently applied style covering `key`.
    #[inline]
    pub fn style_of<Q>(&self, key: &Q) -> Option<&str>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        match self.sets.len() {
            0 => None,
            1 => self.sets[0].1.get(key).map(|_| self.sets[0].0.as_str()),
            _ => {
                let mut best: Option<(u64, &str)> = None;
                for (s, m) in &self.sets {
                    if let Some(&q) = m.get(key)
                        && best.is_none_or(|(b, _)| q > b)
                    {
                        best = Some((q, s.as_str()));
                    }
                }
                best.map(|(_, s)| s)
            }
        }
    }

    /// All styles covering `key`, most recent first.
    pub fn styles_of<Q>(&self, key: &Q) -> Vec<&str>
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        let mut v: Vec<(u64, &str)> =
            self.sets.iter().filter_map(|(s, m)| m.get(key).map(|&q| (q, s.as_str()))).collect();
        v.sort_by_key(|e| std::cmp::Reverse(e.0));
        v.into_iter().map(|(_, s)| s).collect()
    }

    pub fn contains<Q>(&self, style: &str, key: &Q) -> bool
    where
        K: Borrow<Q>,
        Q: Hash + Eq + ?Sized,
    {
        self.sets.iter().any(|(s, m)| s == style && m.contains_key(key))
    }

    /// Style names in first-added order.
    pub fn styles(&self) -> impl Iterator<Item = &str> {
        self.sets.iter().map(|(s, _)| s.as_str())
    }

    /// Keys of one style (unordered).
    pub fn keys<'a>(&'a self, style: &str) -> impl Iterator<Item = &'a K> + 'a {
        self.sets.iter().find(|(s, _)| s == style).into_iter().flat_map(|(_, m)| m.keys())
    }

    /// Every `(style, key)` pair (a key may appear under several styles).
    pub fn iter(&self) -> impl Iterator<Item = (&str, &K)> {
        self.sets.iter().flat_map(|(s, m)| m.keys().map(move |k| (s.as_str(), k)))
    }

    /// Number of `(style, key)` pairs.
    pub fn len(&self) -> usize {
        self.sets.iter().map(|(_, m)| m.len()).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.sets.iter().all(|(_, m)| m.is_empty())
    }

    /// Rewrite keys (dropping those mapped to `None`), keeping recency.
    pub(crate) fn remap(&mut self, f: impl Fn(&K) -> Option<K>) {
        for (_, m) in &mut self.sets {
            let old = std::mem::take(m);
            for (k, q) in old {
                if let Some(nk) = f(&k) {
                    m.insert(nk, q);
                }
            }
        }
    }

    pub(crate) fn approx_bytes(&self, key_bytes: usize) -> usize {
        self.sets.iter().map(|(s, m)| 48 + s.len() + m.capacity() * (key_bytes + 16)).sum()
    }

    /// Canonical JSON: `{style: [keys in order of addition]}`, styles sorted by name.
    pub fn to_json(&self) -> Value
    where
        K: Serialize + Ord,
    {
        let mut styles: Vec<&(String, FxHashMap<K, u64>)> = self.sets.iter().collect();
        styles.sort_by(|a, b| a.0.cmp(&b.0));
        let mut out = serde_json::Map::new();
        for (s, m) in styles {
            let mut keys: Vec<(&u64, &K)> = m.iter().map(|(k, q)| (q, k)).collect();
            keys.sort();
            out.insert(s.clone(), Value::Array(keys.into_iter().map(|(_, k)| to_value(k)).collect()));
        }
        Value::Object(out)
    }
}

pub(crate) fn to_value<T: Serialize>(v: &T) -> Value {
    serde_json::to_value(v).unwrap_or(Value::Null)
}

pub(crate) fn bad(kind: &str, message: impl Into<String>) -> VizError {
    VizError::BadData { kind: kind.to_string(), message: message.into() }
}

/// Deserialize a schema type from a borrowed JSON value.
pub(crate) fn de<T: DeserializeOwned>(v: &Value) -> Result<T, String> {
    T::deserialize(v).map_err(|e| e.to_string())
}

/// Parse props: `null` means defaults.
pub(crate) fn de_props<T: DeserializeOwned + Default>(kind: &str, v: &Value) -> Result<T, VizError> {
    if v.is_null() {
        return Ok(T::default());
    }
    de(v).map_err(|m| bad(kind, format!("props: {m}")))
}

/// Apply each op; a failing op is skipped (state unchanged for it), the rest still apply, and the
/// first error is returned.
pub(crate) fn patch_each(
    kind: &str,
    ops: &[Value],
    mut f: impl FnMut(&Value) -> Result<(), String>,
) -> Result<(), VizError> {
    let mut first = None;
    for (i, op) in ops.iter().enumerate() {
        if let Err(m) = f(op)
            && first.is_none()
        {
            first = Some(bad(kind, format!("op #{i}: {m}")));
        }
    }
    first.map_or(Ok(()), Err)
}

/// Rough heap + inline size of a JSON value.
pub fn value_bytes(v: &Value) -> usize {
    match v {
        Value::Null | Value::Bool(_) | Value::Number(_) => 16,
        Value::String(s) => 24 + s.len(),
        Value::Array(a) => 24 + a.iter().map(value_bytes).sum::<usize>(),
        Value::Object(o) => 48 + o.iter().map(|(k, v)| 32 + k.len() + value_bytes(v)).sum::<usize>(),
    }
}

/// Text for a JSON value as shown in a cell: strings unquoted, everything else compact JSON.
pub fn display_value(v: &Value) -> std::borrow::Cow<'_, str> {
    match v {
        Value::String(s) => std::borrow::Cow::Borrowed(s.as_str()),
        Value::Null => std::borrow::Cow::Borrowed("null"),
        other => std::borrow::Cow::Owned(other.to_string()),
    }
}

/// Implements the boilerplate `ViewState` methods (`kind`, `as_any`) inside an impl block.
macro_rules! state_boilerplate {
    ($kind:expr) => {
        fn kind(&self) -> &str {
            $kind
        }
        fn as_any(&self) -> &dyn std::any::Any {
            self
        }
    };
}
pub(crate) use state_boilerplate;
