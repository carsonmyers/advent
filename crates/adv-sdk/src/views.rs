//! View handles returned by `Ctx::grid`, `Ctx::array`, ….
//!
//! A handle is a cheap clone of the shared emitter plus a view slot. When views are disabled
//! (verbosity < 2 or plain format) the handle is inert: every method returns after one branch,
//! before converting or allocating its arguments.
//!
//! Each method maps to exactly one op of `adv_protocol::views` (see that module for the wire
//! shapes). Builder methods (`title`, `palette`, …) consume and return the handle so they chain
//! after creation: `ctx.grid("map", rows).title("Map").palette([("#", "#666666")])`.

use crate::emit::Emitter;
use crate::kit::Pos;
use crate::shadow::*;
use adv_protocol::views::*;
use serde_json::Value;
use std::fmt::Display;

#[derive(Clone)]
pub(crate) struct Handle(Option<(Emitter, usize)>);

impl Handle {
    pub(crate) fn new(em: &Emitter, id: &str, kind: &str, shadow: impl FnOnce() -> Shadow) -> Self {
        if !em.views_enabled() {
            return Handle(None);
        }
        Handle(em.declare(id, kind, shadow()).map(|s| (em.clone(), s)))
    }
    pub(crate) fn existing(em: &Emitter, slot: usize) -> Self {
        Handle(Some((em.clone(), slot)))
    }
    #[inline]
    fn on(&self) -> bool {
        self.0.is_some()
    }
    #[inline]
    fn op(&self, f: impl FnOnce() -> Op) {
        if let Some((em, slot)) = &self.0 {
            em.op(*slot, f());
        }
    }
    fn replace(&self, f: impl FnOnce() -> Shadow) {
        if let Some((em, slot)) = &self.0 {
            em.replace(*slot, f());
        }
    }
    fn title(&self, t: &str) {
        if let Some((em, slot)) = &self.0 {
            em.set_meta(*slot, |title, _| *title = Some(t.to_string()));
        }
    }
    /// Merge `key: value` into the props object.
    fn prop(&self, key: &str, value: impl FnOnce() -> Value) {
        if let Some((em, slot)) = &self.0 {
            em.set_meta(*slot, |_, props| {
                if !props.is_object() {
                    *props = Value::Object(Default::default());
                }
                props.as_object_mut().unwrap().insert(key.to_string(), value());
            });
        }
    }
    fn id(&self) -> Option<String> {
        self.0.as_ref().map(|(em, s)| em.slot_id(*s))
    }
}

macro_rules! common {
    ($t:ident) => {
        impl $t {
            /// Whether this view is live (views enabled). Use it to skip expensive preparation.
            pub fn enabled(&self) -> bool {
                self.h.on()
            }
            /// The view id, or `None` when disabled.
            pub fn id(&self) -> Option<String> {
                self.h.id()
            }
            /// Set the view title (re-declares the view).
            pub fn title(self, title: &str) -> Self {
                self.h.title(title);
                self
            }
            /// Set a raw prop (re-declares the view). Typed shortcuts exist for the common ones.
            pub fn prop(self, key: &str, value: impl Into<Value>) -> Self {
                self.h.prop(key, || value.into());
                self
            }
        }
    };
}

fn xy(p: impl Pos) -> (i64, i64) {
    p.xy()
}

// ---------------------------------------------------------------- grid

/// A `grid` view: char or short-string cells, palette, sticky highlights and markers.
#[derive(Clone)]
pub struct GridView {
    pub(crate) h: Handle,
}
common!(GridView);

impl GridView {
    /// `palette`: cell value → style or `#rrggbb`.
    pub fn palette<K: Display, V: Display>(self, palette: impl IntoIterator<Item = (K, V)>) -> Self {
        self.h.prop("palette", || {
            Value::Object(palette.into_iter().map(|(k, v)| (k.to_string(), Value::String(v.to_string()))).collect())
        });
        self
    }
    /// Display width per cell in characters (TUI).
    pub fn cell_width(self, w: u8) -> Self {
        self.h.prop("cell_width", || w.into());
        self
    }
    pub fn rulers(self, on: bool) -> Self {
        self.h.prop("rulers", || on.into());
        self
    }
    pub fn set(&self, p: impl Pos, v: impl Display) {
        self.h.op(|| {
            let (x, y) = xy(p);
            Op::Grid(GridOp::Set { x, y, v: v.to_string() })
        })
    }
    pub fn set_many<P: Pos, V: Display>(&self, cells: impl IntoIterator<Item = (P, V)>) {
        self.h.op(|| {
            Op::Grid(GridOp::SetMany {
                cells: cells
                    .into_iter()
                    .map(|(p, v)| {
                        let (x, y) = xy(p);
                        (x, y, v.to_string())
                    })
                    .collect(),
            })
        })
    }
    pub fn fill(&self, v: impl Display) {
        self.h.op(|| Op::Grid(GridOp::Fill { v: v.to_string() }))
    }
    pub fn resize(&self, width: usize, height: usize, fill: Option<&str>) {
        self.h.op(|| Op::Grid(GridOp::Resize { width, height, fill: fill.map(Into::into) }))
    }
    /// Highlight cells with a style (`frontier`, `visited`, `path`, … or `#rrggbb`).
    pub fn highlight<P: Pos>(&self, cells: impl IntoIterator<Item = P>, style: &str) {
        self.h.op(|| Op::Grid(GridOp::Highlight { cells: cells.into_iter().map(xy).collect(), style: style.into() }))
    }
    /// Remove the highlights of one style.
    pub fn clear_highlight(&self, style: &str) {
        self.h.op(|| Op::Grid(GridOp::ClearHighlight { style: Some(style.into()) }))
    }
    /// Remove all highlights.
    pub fn clear_highlights(&self) {
        self.h.op(|| Op::Grid(GridOp::ClearHighlight { style: None }))
    }
    pub fn marker(&self, p: impl Pos, label: impl Display, style: Option<&str>) {
        self.h.op(|| {
            let (x, y) = xy(p);
            Op::Grid(GridOp::Marker { x, y, label: label.to_string(), style: style.map(Into::into) })
        })
    }
    pub fn clear_markers(&self) {
        self.h.op(|| Op::Grid(GridOp::ClearMarkers))
    }
    /// Replace the whole grid with char rows.
    pub fn snapshot_rows<S: AsRef<str>>(&self, rows: impl IntoIterator<Item = S>) {
        self.h.replace(|| Shadow::Grid(GridSh::from_cells(rows_to_cells(rows))))
    }
    /// Replace the whole grid with string cells (row-major).
    pub fn snapshot_cells<R: IntoIterator<Item = V>, V: Display>(&self, cells: impl IntoIterator<Item = R>) {
        self.h.replace(|| Shadow::Grid(GridSh::from_cells(cells_to_strings(cells))))
    }
}

pub(crate) fn rows_to_cells<S: AsRef<str>>(rows: impl IntoIterator<Item = S>) -> Vec<Vec<String>> {
    rows.into_iter().map(|r| r.as_ref().chars().map(String::from).collect()).collect()
}
pub(crate) fn cells_to_strings<R: IntoIterator<Item = V>, V: Display>(
    cells: impl IntoIterator<Item = R>,
) -> Vec<Vec<String>> {
    cells.into_iter().map(|r| r.into_iter().map(|v| v.to_string()).collect()).collect()
}

// ---------------------------------------------------------------- array

/// An `array` view: a list of JSON values with index pointers and highlights.
#[derive(Clone)]
pub struct ArrayView {
    pub(crate) h: Handle,
}
common!(ArrayView);

impl ArrayView {
    pub fn set(&self, i: usize, v: impl Into<Value>) {
        self.h.op(|| Op::Array(ArrayOp::Set { i, v: v.into() }))
    }
    pub fn push(&self, v: impl Into<Value>) {
        self.h.op(|| Op::Array(ArrayOp::Push { v: v.into() }))
    }
    pub fn pop(&self) {
        self.h.op(|| Op::Array(ArrayOp::Pop))
    }
    pub fn insert(&self, i: usize, v: impl Into<Value>) {
        self.h.op(|| Op::Array(ArrayOp::Insert { i, v: v.into() }))
    }
    pub fn remove(&self, i: usize) {
        self.h.op(|| Op::Array(ArrayOp::Remove { i }))
    }
    pub fn swap(&self, i: usize, j: usize) {
        self.h.op(|| Op::Array(ArrayOp::Swap { i, j }))
    }
    /// Named index pointer (e.g. `lo`); `None` removes it.
    pub fn pointer(&self, name: &str, i: Option<usize>) {
        self.h.op(|| Op::Array(ArrayOp::Pointer { name: name.into(), i }))
    }
    pub fn highlight(&self, indices: impl IntoIterator<Item = usize>, style: &str) {
        self.h.op(|| Op::Array(ArrayOp::Highlight { indices: indices.into_iter().collect(), style: style.into() }))
    }
    pub fn clear_highlight(&self, style: &str) {
        self.h.op(|| Op::Array(ArrayOp::ClearHighlight { style: Some(style.into()) }))
    }
    pub fn clear_highlights(&self) {
        self.h.op(|| Op::Array(ArrayOp::ClearHighlight { style: None }))
    }
    pub fn snapshot<V: Into<Value>>(&self, items: impl IntoIterator<Item = V>) {
        self.h.replace(|| {
            Shadow::Array(ArraySh { items: items.into_iter().map(Into::into).collect(), ..Default::default() })
        })
    }
}

// ---------------------------------------------------------------- map

/// A `map` view: ordered key/value table (also good for registers).
#[derive(Clone)]
pub struct MapView {
    pub(crate) h: Handle,
}
common!(MapView);

impl MapView {
    /// Keep keys sorted in the viewer (otherwise insertion order).
    pub fn sorted(self, on: bool) -> Self {
        self.h.prop("sorted", || on.into());
        self
    }
    pub fn set(&self, k: impl Display, v: impl Into<Value>) {
        self.h.op(|| Op::Map(MapOp::Set { k: k.to_string(), v: v.into() }))
    }
    pub fn del(&self, k: impl Display) {
        self.h.op(|| Op::Map(MapOp::Del { k: k.to_string() }))
    }
    pub fn clear(&self) {
        self.h.op(|| Op::Map(MapOp::Clear))
    }
    pub fn highlight<K: Display>(&self, keys: impl IntoIterator<Item = K>, style: &str) {
        self.h.op(|| {
            Op::Map(MapOp::Highlight { keys: keys.into_iter().map(|k| k.to_string()).collect(), style: style.into() })
        })
    }
    pub fn clear_highlight(&self, style: &str) {
        self.h.op(|| Op::Map(MapOp::ClearHighlight { style: Some(style.into()) }))
    }
    pub fn clear_highlights(&self) {
        self.h.op(|| Op::Map(MapOp::ClearHighlight { style: None }))
    }
    pub fn snapshot<K: Display, V: Into<Value>>(&self, entries: impl IntoIterator<Item = (K, V)>) {
        self.h.replace(|| {
            Shadow::Map(MapSh::from_entries(entries.into_iter().map(|(k, v)| (k.to_string(), v.into())).collect()))
        })
    }
}

// ---------------------------------------------------------------- tree

/// A `tree` view: nodes with optional parents (roots have none).
#[derive(Clone)]
pub struct TreeView {
    pub(crate) h: Handle,
}
common!(TreeView);

impl TreeView {
    pub fn add_node(&self, id: impl Display, label: impl Display, parent: Option<&str>) {
        self.h.op(|| {
            Op::Tree(TreeOp::AddNode { id: id.to_string(), label: label.to_string(), parent: parent.map(Into::into) })
        })
    }
    pub fn set_label(&self, id: impl Display, label: impl Display) {
        self.h.op(|| Op::Tree(TreeOp::SetLabel { id: id.to_string(), label: label.to_string() }))
    }
    /// Remove a node and its subtree.
    pub fn remove(&self, id: impl Display) {
        self.h.op(|| Op::Tree(TreeOp::Remove { id: id.to_string() }))
    }
    pub fn highlight<K: Display>(&self, ids: impl IntoIterator<Item = K>, style: &str) {
        self.h.op(|| {
            Op::Tree(TreeOp::Highlight { ids: ids.into_iter().map(|k| k.to_string()).collect(), style: style.into() })
        })
    }
    pub fn clear_highlight(&self, style: &str) {
        self.h.op(|| Op::Tree(TreeOp::ClearHighlight { style: Some(style.into()) }))
    }
    pub fn clear_highlights(&self) {
        self.h.op(|| Op::Tree(TreeOp::ClearHighlight { style: None }))
    }
    pub fn snapshot(&self, nodes: Vec<TreeNode>) {
        self.h.replace(|| Shadow::Tree(TreeSh { nodes, ..Default::default() }))
    }
}

// ---------------------------------------------------------------- graph

/// A `graph` view: nodes (optionally positioned) and edges.
#[derive(Clone)]
pub struct GraphView {
    pub(crate) h: Handle,
}
common!(GraphView);

impl GraphView {
    pub fn directed(self, on: bool) -> Self {
        self.h.prop("directed", || on.into());
        self
    }
    pub fn add_node(&self, id: impl Display, label: Option<&str>) {
        self.h.op(|| {
            Op::Graph(GraphOp::AddNode {
                node: GraphNode { id: id.to_string(), label: label.map(Into::into), x: None, y: None },
            })
        })
    }
    pub fn add_node_at(&self, id: impl Display, label: Option<&str>, x: f64, y: f64) {
        self.h.op(|| {
            Op::Graph(GraphOp::AddNode {
                node: GraphNode { id: id.to_string(), label: label.map(Into::into), x: Some(x), y: Some(y) },
            })
        })
    }
    pub fn add_edge(&self, from: impl Display, to: impl Display, label: Option<&str>) {
        self.h.op(|| {
            Op::Graph(GraphOp::AddEdge {
                edge: GraphEdge { from: from.to_string(), to: to.to_string(), label: label.map(Into::into) },
            })
        })
    }
    /// Also removes incident edges.
    pub fn remove_node(&self, id: impl Display) {
        self.h.op(|| Op::Graph(GraphOp::RemoveNode { id: id.to_string() }))
    }
    pub fn remove_edge(&self, from: impl Display, to: impl Display) {
        self.h.op(|| Op::Graph(GraphOp::RemoveEdge { from: from.to_string(), to: to.to_string() }))
    }
    pub fn set_label(&self, id: impl Display, label: impl Display) {
        self.h.op(|| Op::Graph(GraphOp::SetLabel { id: id.to_string(), label: label.to_string() }))
    }
    pub fn highlight_nodes<K: Display>(&self, nodes: impl IntoIterator<Item = K>, style: &str) {
        self.h.op(|| {
            Op::Graph(GraphOp::Highlight {
                nodes: nodes.into_iter().map(|k| k.to_string()).collect(),
                edges: vec![],
                style: style.into(),
            })
        })
    }
    pub fn highlight_edges<A: Display, B: Display>(&self, edges: impl IntoIterator<Item = (A, B)>, style: &str) {
        self.h.op(|| {
            Op::Graph(GraphOp::Highlight {
                nodes: vec![],
                edges: edges.into_iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
                style: style.into(),
            })
        })
    }
    pub fn clear_highlight(&self, style: &str) {
        self.h.op(|| Op::Graph(GraphOp::ClearHighlight { style: Some(style.into()) }))
    }
    pub fn clear_highlights(&self) {
        self.h.op(|| Op::Graph(GraphOp::ClearHighlight { style: None }))
    }
    pub fn snapshot(&self, data: GraphData) {
        self.h.replace(|| Shadow::Graph(GraphSh { data, ..Default::default() }))
    }
}

// ---------------------------------------------------------------- code

/// A `code` view: a listing with a program counter, annotations and line highlights.
#[derive(Clone)]
pub struct CodeView {
    pub(crate) h: Handle,
}
common!(CodeView);

impl CodeView {
    pub fn pc(&self, line: Option<usize>) {
        self.h.op(|| Op::Code(CodeOp::Pc { line }))
    }
    pub fn edit_line(&self, line: usize, text: impl Display) {
        self.h.op(|| Op::Code(CodeOp::EditLine { line, text: text.to_string() }))
    }
    pub fn insert_line(&self, line: usize, text: impl Display) {
        self.h.op(|| Op::Code(CodeOp::InsertLine { line, text: text.to_string() }))
    }
    pub fn delete_line(&self, line: usize) {
        self.h.op(|| Op::Code(CodeOp::DeleteLine { line }))
    }
    /// Gutter annotation; an empty text removes it.
    pub fn annotate(&self, line: usize, text: impl Display) {
        self.h.op(|| Op::Code(CodeOp::Annotate { line, text: text.to_string() }))
    }
    pub fn highlight(&self, lines: impl IntoIterator<Item = usize>, style: &str) {
        self.h.op(|| Op::Code(CodeOp::Highlight { lines: lines.into_iter().collect(), style: style.into() }))
    }
    pub fn clear_highlight(&self, style: &str) {
        self.h.op(|| Op::Code(CodeOp::ClearHighlight { style: Some(style.into()) }))
    }
    pub fn clear_highlights(&self) {
        self.h.op(|| Op::Code(CodeOp::ClearHighlight { style: None }))
    }
    pub fn snapshot<S: Display>(&self, lines: impl IntoIterator<Item = S>, pc: Option<usize>) {
        self.h.replace(|| {
            Shadow::Code(CodeSh {
                data: CodeData { lines: lines.into_iter().map(|l| l.to_string()).collect(), pc },
                ..Default::default()
            })
        })
    }
}

// ---------------------------------------------------------------- memory

/// A `memory` view: a strip of integer cells with address pointers.
#[derive(Clone)]
pub struct MemoryView {
    pub(crate) h: Handle,
}
common!(MemoryView);

impl MemoryView {
    /// Display radix (10 or 16).
    pub fn radix(self, radix: u32) -> Self {
        self.h.prop("radix", || radix.into());
        self
    }
    /// Cells per display row.
    pub fn width(self, width: usize) -> Self {
        self.h.prop("width", || width.into());
        self
    }
    pub fn set(&self, addr: i64, v: i64) {
        self.h.op(|| Op::Memory(MemoryOp::Set { addr, v }))
    }
    pub fn pointer(&self, name: &str, addr: Option<i64>) {
        self.h.op(|| Op::Memory(MemoryOp::Pointer { name: name.into(), addr }))
    }
    pub fn highlight(&self, addrs: impl IntoIterator<Item = i64>, style: &str) {
        self.h.op(|| Op::Memory(MemoryOp::Highlight { addrs: addrs.into_iter().collect(), style: style.into() }))
    }
    pub fn clear_highlight(&self, style: &str) {
        self.h.op(|| Op::Memory(MemoryOp::ClearHighlight { style: Some(style.into()) }))
    }
    pub fn clear_highlights(&self) {
        self.h.op(|| Op::Memory(MemoryOp::ClearHighlight { style: None }))
    }
    pub fn snapshot(&self, cells: impl IntoIterator<Item = i64>, base: i64) {
        self.h.replace(|| {
            Shadow::Memory(MemorySh {
                data: MemoryData { cells: cells.into_iter().collect(), base },
                ..Default::default()
            })
        })
    }
}

// ---------------------------------------------------------------- series

/// A `series` view: named numeric series plotted against their index.
#[derive(Clone)]
pub struct SeriesView {
    pub(crate) h: Handle,
}
common!(SeriesView);

impl SeriesView {
    pub fn push(&self, name: &str, v: f64) {
        self.h.op(|| Op::Series(SeriesOp::Push { name: name.into(), v }))
    }
    /// Clear one series.
    pub fn clear(&self, name: &str) {
        self.h.op(|| Op::Series(SeriesOp::Clear { name: Some(name.into()) }))
    }
    pub fn clear_all(&self) {
        self.h.op(|| Op::Series(SeriesOp::Clear { name: None }))
    }
}

// ---------------------------------------------------------------- text

/// A `text` view.
#[derive(Clone)]
pub struct TextView {
    pub(crate) h: Handle,
}
common!(TextView);

impl TextView {
    pub fn set(&self, text: impl Display) {
        self.h.op(|| Op::Text(TextOp::Set { text: text.to_string() }))
    }
    pub fn append(&self, text: impl Display) {
        self.h.op(|| Op::Text(TextOp::Append { text: text.to_string() }))
    }
}

// ---------------------------------------------------------------- custom

/// A view of a custom (plugin) kind. Data and ops are opaque JSON.
///
/// At verbosity 2 the SDK cannot apply opaque ops to a mirror, so ops sent since the last frame
/// are re-sent as one `patch` at the next `frame()` (after the snapshot, if one was set).
#[derive(Clone)]
pub struct CustomView {
    pub(crate) h: Handle,
}
common!(CustomView);

impl CustomView {
    pub fn snapshot(&self, data: impl Into<Value>) {
        self.h.replace(|| Shadow::Custom(CustomSh { data: data.into(), has_data: true, pending: vec![] }))
    }
    /// Send one op (an object with an `"op"` field).
    pub fn op(&self, op: impl Into<Value>) {
        self.h.op(|| Op::Raw(op.into()))
    }
    /// Lazily built op: the closure only runs when views are enabled.
    pub fn op_with(&self, op: impl FnOnce() -> Value) {
        self.h.op(|| Op::Raw(op()))
    }
}
