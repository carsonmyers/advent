//! Data schemas for the built-in view primitives.
//!
//! Every primitive has three JSON shapes:
//! * **props** — sent once in `view {props}` (display options),
//! * **snapshot data** — `snapshot {data}` (full state),
//! * **patch ops** — `patch {ops:[...]}`, each op tagged with `"op"`.
//!
//! These types are the single source of truth: SDKs emit exactly these shapes and `adv-viz`
//! deserializes them. Coordinates are `x` = column, `y` = row, origin top-left, zero-based.
//!
//! **Styles** (`style` fields) are free strings. Renderers must understand the named styles in
//! [`styles`] and `#rrggbb` hex colors; unknown names fall back to a deterministic hashed color.
//! Highlights are *sticky* until cleared with the kind's `clear_highlight` op (or a snapshot).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

/// Built-in view kind names.
pub mod kinds {
    pub const TEXT: &str = "text";
    pub const GRID: &str = "grid";
    pub const ARRAY: &str = "array";
    pub const MAP: &str = "map";
    pub const TREE: &str = "tree";
    pub const GRAPH: &str = "graph";
    pub const CODE: &str = "code";
    pub const MEMORY: &str = "memory";
    pub const SERIES: &str = "series";
    pub const ALL: &[&str] = &[TEXT, GRID, ARRAY, MAP, TREE, GRAPH, CODE, MEMORY, SERIES];
}

/// Named highlight styles every renderer supports.
pub mod styles {
    pub const CURRENT: &str = "current";
    pub const FRONTIER: &str = "frontier";
    pub const VISITED: &str = "visited";
    pub const PATH: &str = "path";
    pub const GOOD: &str = "good";
    pub const BAD: &str = "bad";
    pub const DIM: &str = "dim";
    pub const ALL: &[&str] = &[CURRENT, FRONTIER, VISITED, PATH, GOOD, BAD, DIM];
}

pub type Style = String;

// ---------------------------------------------------------------- text

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct TextData {
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum TextOp {
    Set { text: String },
    Append { text: String },
}

// ---------------------------------------------------------------- grid

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct GridProps {
    /// Cell value → style/color, e.g. `{"#": "#555555", "O": "good"}`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub palette: BTreeMap<String, Style>,
    /// Display width per cell in characters (TUI). Default 1.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cell_width: Option<u8>,
    /// Show row/column rulers.
    #[serde(default)]
    pub rulers: bool,
}

/// Either `rows` (each string is one row, one char per cell) or `cells`
/// (row-major, each cell an arbitrary short string such as a number). Exactly one must be set.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct GridData {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rows: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cells: Option<Vec<Vec<String>>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum GridOp {
    Set {
        x: i64,
        y: i64,
        v: String,
    },
    /// `[x, y, v]` triples.
    SetMany {
        cells: Vec<(i64, i64, String)>,
    },
    Fill {
        v: String,
    },
    Resize {
        width: usize,
        height: usize,
        #[serde(default)]
        fill: Option<String>,
    },
    /// `[x, y]` pairs.
    Highlight {
        cells: Vec<(i64, i64)>,
        style: Style,
    },
    /// Clear one style, or all highlights if `style` is absent.
    ClearHighlight {
        #[serde(default)]
        style: Option<Style>,
    },
    /// Text label drawn at a cell (e.g. a guard `^` or an id).
    Marker {
        x: i64,
        y: i64,
        label: String,
        #[serde(default)]
        style: Option<Style>,
    },
    ClearMarkers,
}

// ---------------------------------------------------------------- array

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ArrayData {
    pub items: Vec<Value>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum ArrayOp {
    Set {
        i: usize,
        v: Value,
    },
    Push {
        v: Value,
    },
    Pop,
    Insert {
        i: usize,
        v: Value,
    },
    Remove {
        i: usize,
    },
    Swap {
        i: usize,
        j: usize,
    },
    /// Named index pointer (e.g. `lo`, `hi`); `i: null` removes it.
    Pointer {
        name: String,
        i: Option<usize>,
    },
    Highlight {
        indices: Vec<usize>,
        style: Style,
    },
    ClearHighlight {
        #[serde(default)]
        style: Option<Style>,
    },
}

// ---------------------------------------------------------------- map (also registers)

/// Ordered key/value pairs; keys are strings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct MapData {
    pub entries: Vec<(String, Value)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct MapProps {
    /// Keep keys sorted (otherwise insertion order).
    #[serde(default)]
    pub sorted: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum MapOp {
    Set {
        k: String,
        v: Value,
    },
    Del {
        k: String,
    },
    Clear,
    Highlight {
        keys: Vec<String>,
        style: Style,
    },
    ClearHighlight {
        #[serde(default)]
        style: Option<Style>,
    },
}

// ---------------------------------------------------------------- tree

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TreeNode {
    pub id: String,
    pub label: String,
    /// `None` for roots. Children are ordered by insertion.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct TreeData {
    pub nodes: Vec<TreeNode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum TreeOp {
    AddNode {
        id: String,
        label: String,
        #[serde(default)]
        parent: Option<String>,
    },
    SetLabel {
        id: String,
        label: String,
    },
    /// Removes the node and its subtree.
    Remove {
        id: String,
    },
    Highlight {
        ids: Vec<String>,
        style: Style,
    },
    ClearHighlight {
        #[serde(default)]
        style: Option<Style>,
    },
}

// ---------------------------------------------------------------- graph

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct GraphProps {
    #[serde(default)]
    pub directed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphNode {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// Optional fixed position (arbitrary units); renderers lay out unpositioned nodes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GraphEdge {
    pub from: String,
    pub to: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct GraphData {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<GraphEdge>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum GraphOp {
    AddNode {
        node: GraphNode,
    },
    AddEdge {
        edge: GraphEdge,
    },
    /// Also removes incident edges.
    RemoveNode {
        id: String,
    },
    RemoveEdge {
        from: String,
        to: String,
    },
    SetLabel {
        id: String,
        label: String,
    },
    /// `edges` are `[from, to]` pairs.
    Highlight {
        #[serde(default)]
        nodes: Vec<String>,
        #[serde(default)]
        edges: Vec<(String, String)>,
        style: Style,
    },
    ClearHighlight {
        #[serde(default)]
        style: Option<Style>,
    },
}

// ---------------------------------------------------------------- code (assembly listings)

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct CodeData {
    pub lines: Vec<String>,
    /// Current instruction (zero-based line index).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pc: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum CodeOp {
    Pc {
        line: Option<usize>,
    },
    EditLine {
        line: usize,
        text: String,
    },
    InsertLine {
        line: usize,
        text: String,
    },
    DeleteLine {
        line: usize,
    },
    /// Gutter/side annotation; empty text removes it.
    Annotate {
        line: usize,
        text: String,
    },
    Highlight {
        lines: Vec<usize>,
        style: Style,
    },
    ClearHighlight {
        #[serde(default)]
        style: Option<Style>,
    },
}

// ---------------------------------------------------------------- memory

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct MemoryProps {
    /// Display radix: 10 (default) or 16.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radix: Option<u32>,
    /// Cells per display row. Default 16.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct MemoryData {
    pub cells: Vec<i64>,
    /// Address of `cells[0]`.
    #[serde(default)]
    pub base: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum MemoryOp {
    Set {
        addr: i64,
        v: i64,
    },
    /// Named address pointer (e.g. `ip`, `sp`); `addr: null` removes it.
    Pointer {
        name: String,
        addr: Option<i64>,
    },
    Highlight {
        addrs: Vec<i64>,
        style: Style,
    },
    ClearHighlight {
        #[serde(default)]
        style: Option<Style>,
    },
}

// ---------------------------------------------------------------- series

/// Named numeric series plotted against their index.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct SeriesData {
    pub series: BTreeMap<String, Vec<f64>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum SeriesOp {
    Push {
        name: String,
        v: f64,
    },
    Clear {
        #[serde(default)]
        name: Option<String>,
    },
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn op_wire_shapes() {
        let op: GridOp = serde_json::from_value(json!({"op":"set_many","cells":[[1,2,"#"]]})).unwrap();
        assert_eq!(op, GridOp::SetMany { cells: vec![(1, 2, "#".into())] });
        let op: GridOp = serde_json::from_value(json!({"op":"clear_highlight"})).unwrap();
        assert_eq!(op, GridOp::ClearHighlight { style: None });
        let op: ArrayOp = serde_json::from_value(json!({"op":"pointer","name":"lo","i":null})).unwrap();
        assert_eq!(op, ArrayOp::Pointer { name: "lo".into(), i: None });
        let op: GraphOp = serde_json::from_value(json!({"op":"highlight","edges":[["a","b"]],"style":"path"})).unwrap();
        assert_eq!(
            op,
            GraphOp::Highlight { nodes: vec![], edges: vec![("a".into(), "b".into())], style: "path".into() }
        );
        assert_eq!(serde_json::to_value(CodeOp::Pc { line: Some(3) }).unwrap(), json!({"op":"pc","line":3}));
        let d: MapData = serde_json::from_value(json!({"entries":[["a",1],["b","x"]]})).unwrap();
        assert_eq!(d.entries.len(), 2);
    }
}
