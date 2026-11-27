use super::common::*;
use crate::{ViewState, VizError};
use adv_protocol::views::{ArrayData, ArrayOp, kinds};
use indexmap::IndexMap;
use serde_json::{Value, json};

/// State of an `array` view: a list of JSON values with named index pointers and sticky
/// per-index highlights.
///
/// Pointers and highlights are *positions*: they are not shifted by `insert`/`remove`, and may
/// point past the end (renderers draw them after the last item or ignore them).
/// A snapshot clears pointers and highlights.
#[derive(Debug, Clone, Default)]
pub struct ArrayState {
    props: Value,
    items: Vec<Value>,
    pointers: IndexMap<String, usize>,
    highlights: Highlights<usize>,
}

impl ArrayState {
    pub fn new(props: Value) -> Self {
        Self { props, ..Default::default() }
    }
    pub fn props(&self) -> &Value {
        &self.props
    }
    pub fn items(&self) -> &[Value] {
        &self.items
    }
    pub fn len(&self) -> usize {
        self.items.len()
    }
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
    pub fn get(&self, i: usize) -> Option<&Value> {
        self.items.get(i)
    }
    /// Item `i` as display text (strings unquoted).
    pub fn item_text(&self, i: usize) -> Option<std::borrow::Cow<'_, str>> {
        self.items.get(i).map(display_value)
    }
    /// Named pointers in first-set order.
    pub fn pointers(&self) -> impl Iterator<Item = (&str, usize)> {
        self.pointers.iter().map(|(k, &v)| (k.as_str(), v))
    }
    pub fn pointer(&self, name: &str) -> Option<usize> {
        self.pointers.get(name).copied()
    }
    /// Names of the pointers at index `i`.
    pub fn pointers_at(&self, i: usize) -> Vec<&str> {
        self.pointers.iter().filter(|(_, v)| **v == i).map(|(k, _)| k.as_str()).collect()
    }
    pub fn highlight_of(&self, i: usize) -> Option<&str> {
        self.highlights.style_of(&i)
    }
    pub fn highlights(&self) -> &Highlights<usize> {
        &self.highlights
    }
    pub fn to_json(&self) -> Value {
        json!({ "items": self.items, "pointers": self.pointers, "highlights": self.highlights.to_json() })
    }

    fn apply_op(&mut self, op: ArrayOp) -> Result<(), String> {
        let n = self.items.len();
        match op {
            ArrayOp::Set { i, v } => {
                *self.items.get_mut(i).ok_or_else(|| format!("set {i} out of bounds (len {n})"))? = v
            }
            ArrayOp::Push { v } => self.items.push(v),
            ArrayOp::Pop => {
                self.items.pop().ok_or("pop on empty array")?;
            }
            ArrayOp::Insert { i, v } => {
                if i > n {
                    return Err(format!("insert {i} out of bounds (len {n})"));
                }
                self.items.insert(i, v)
            }
            ArrayOp::Remove { i } => {
                if i >= n {
                    return Err(format!("remove {i} out of bounds (len {n})"));
                }
                self.items.remove(i);
            }
            ArrayOp::Swap { i, j } => {
                if i >= n || j >= n {
                    return Err(format!("swap {i},{j} out of bounds (len {n})"));
                }
                self.items.swap(i, j)
            }
            ArrayOp::Pointer { name, i: Some(i) } => {
                self.pointers.insert(name, i);
            }
            ArrayOp::Pointer { name, i: None } => {
                self.pointers.shift_remove(&name);
            }
            ArrayOp::Highlight { indices, style } => self.highlights.add(&style, indices),
            ArrayOp::ClearHighlight { style } => self.highlights.clear(style.as_deref()),
        }
        Ok(())
    }
}

impl ViewState for ArrayState {
    state_boilerplate!(kinds::ARRAY);

    fn apply_snapshot(&mut self, data: &Value) -> Result<(), VizError> {
        let d: ArrayData = de(data).map_err(|m| bad(kinds::ARRAY, format!("snapshot: {m}")))?;
        self.items = d.items;
        self.pointers.clear();
        self.highlights.clear(None);
        Ok(())
    }

    fn apply_patch(&mut self, ops: &[Value]) -> Result<(), VizError> {
        patch_each(kinds::ARRAY, ops, |op| self.apply_op(de::<ArrayOp>(op)?))
    }

    fn approx_bytes(&self) -> usize {
        64 + self.items.iter().map(value_bytes).sum::<usize>()
            + self.pointers.keys().map(|k| 48 + k.len()).sum::<usize>()
            + self.highlights.approx_bytes(8)
    }
}
