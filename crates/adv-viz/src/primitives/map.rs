use super::common::*;
use crate::{ViewState, VizError};
use adv_protocol::views::{MapData, MapOp, MapProps, kinds};
use indexmap::IndexMap;
use serde_json::{Value, json};

/// State of a `map` view (also used for register files): ordered string → JSON entries.
///
/// Order is insertion order, or key order when `props.sorted` (kept sorted on every insert).
/// Re-setting an existing key keeps its position. Highlights are keyed by key and are sticky
/// (deleting a key does not clear its highlight). A snapshot clears highlights.
#[derive(Debug, Clone, Default)]
pub struct MapState {
    props: MapProps,
    entries: IndexMap<String, Value>,
    highlights: Highlights<String>,
}

impl MapState {
    pub fn new(props: MapProps) -> Self {
        Self { props, ..Default::default() }
    }
    pub fn props(&self) -> &MapProps {
        &self.props
    }
    pub fn is_sorted(&self) -> bool {
        self.props.sorted
    }
    /// Entries in display order.
    pub fn entries(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v))
    }
    pub fn get(&self, key: &str) -> Option<&Value> {
        self.entries.get(key)
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn highlight_of(&self, key: &str) -> Option<&str> {
        self.highlights.style_of(key)
    }
    pub fn highlights(&self) -> &Highlights<String> {
        &self.highlights
    }
    pub fn to_json(&self) -> Value {
        json!({
            "entries": self.entries.iter().map(|(k, v)| json!([k, v])).collect::<Vec<_>>(),
            "highlights": self.highlights.to_json(),
        })
    }

    fn set(&mut self, k: String, v: Value) {
        if let Some(slot) = self.entries.get_mut(&k) {
            *slot = v;
        } else if self.props.sorted {
            self.entries.insert_sorted(k, v);
        } else {
            self.entries.insert(k, v);
        }
    }

    fn apply_op(&mut self, op: MapOp) -> Result<(), String> {
        match op {
            MapOp::Set { k, v } => self.set(k, v),
            MapOp::Del { k } => {
                self.entries.shift_remove(&k).ok_or_else(|| format!("del: no key {k:?}"))?;
            }
            MapOp::Clear => self.entries.clear(),
            MapOp::Highlight { keys, style } => self.highlights.add(&style, keys),
            MapOp::ClearHighlight { style } => self.highlights.clear(style.as_deref()),
        }
        Ok(())
    }
}

impl ViewState for MapState {
    state_boilerplate!(kinds::MAP);

    fn apply_snapshot(&mut self, data: &Value) -> Result<(), VizError> {
        let d: MapData = de(data).map_err(|m| bad(kinds::MAP, format!("snapshot: {m}")))?;
        self.entries.clear();
        for (k, v) in d.entries {
            self.set(k, v);
        }
        self.highlights.clear(None);
        Ok(())
    }

    fn apply_patch(&mut self, ops: &[Value]) -> Result<(), VizError> {
        patch_each(kinds::MAP, ops, |op| self.apply_op(de::<MapOp>(op)?))
    }

    fn approx_bytes(&self) -> usize {
        64 + self.entries.iter().map(|(k, v)| 48 + k.len() + value_bytes(v)).sum::<usize>()
            + self.highlights.approx_bytes(32)
    }
}
