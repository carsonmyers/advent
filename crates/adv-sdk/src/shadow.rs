//! Shadow copies of view state.
//!
//! Every declared view keeps a mirror of what the viewer should currently show. Patch calls
//! update the mirror; at verbosity 2 the emitter turns a changed mirror into one `snapshot` (plus
//! one `patch` re-applying highlights, which a snapshot resets) at the next `frame()`. At verbosity
//! 3 the mirror is still maintained so a view can be re-declared (e.g. after `.title(..)`) without
//! losing state.
//!
//! **Highlight model:** the mirror keeps the *latest* style per cell/index/key (a later highlight
//! replaces an earlier one on the same target; `clear_highlight(style)` removes the targets whose
//! current style is `style`). That is what a viewer applying the ops in order and drawing one style
//! per target shows, so verbosity 2 and 3 look the same.

use crate::kit::hash::FastMap;
use adv_protocol::views::*;
use serde_json::Value;
use std::collections::BTreeMap;
use std::hash::Hash;
use std::io::Write;

/// A typed patch op for one of the built-in kinds, or a raw op for custom kinds.
#[derive(Debug, Clone)]
pub(crate) enum Op {
    Text(TextOp),
    Grid(GridOp),
    Array(ArrayOp),
    Map(MapOp),
    Tree(TreeOp),
    Graph(GraphOp),
    Code(CodeOp),
    Memory(MemoryOp),
    Series(SeriesOp),
    Raw(Value),
}

impl Op {
    pub(crate) fn write<W: Write>(&self, w: W) -> serde_json::Result<()> {
        match self {
            Op::Text(o) => serde_json::to_writer(w, o),
            Op::Grid(o) => serde_json::to_writer(w, o),
            Op::Array(o) => serde_json::to_writer(w, o),
            Op::Map(o) => serde_json::to_writer(w, o),
            Op::Tree(o) => serde_json::to_writer(w, o),
            Op::Graph(o) => serde_json::to_writer(w, o),
            Op::Code(o) => serde_json::to_writer(w, o),
            Op::Memory(o) => serde_json::to_writer(w, o),
            Op::Series(o) => serde_json::to_writer(w, o),
            Op::Raw(o) => serde_json::to_writer(w, o),
        }
    }
}

/// What an op changed: the data (needs a snapshot at v2) or only decorations (highlights/markers).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Change {
    Data,
    Deco,
}

/// Latest highlight style per target, with interned style names.
#[derive(Debug, Clone, Default)]
pub(crate) struct Marks<K: Hash + Eq> {
    styles: Vec<String>,
    map: FastMap<K, u16>,
}

impl<K: Hash + Eq + Ord + Clone> Marks<K> {
    fn style_id(&mut self, style: &str) -> u16 {
        match self.styles.iter().position(|s| s == style) {
            Some(i) => i as u16,
            None => {
                self.styles.push(style.to_string());
                (self.styles.len() - 1) as u16
            }
        }
    }
    pub(crate) fn add(&mut self, keys: impl IntoIterator<Item = K>, style: &str) {
        let id = self.style_id(style);
        for k in keys {
            self.map.insert(k, id);
        }
    }
    pub(crate) fn clear(&mut self, style: Option<&str>) {
        match style {
            None => self.map.clear(),
            Some(s) => {
                if let Some(id) = self.styles.iter().position(|x| x == s) {
                    let id = id as u16;
                    self.map.retain(|_, v| *v != id);
                }
            }
        }
    }
    /// `(style, sorted targets)`, sorted by style name.
    pub(crate) fn groups(&self) -> Vec<(String, Vec<K>)> {
        let mut by: BTreeMap<&str, Vec<K>> = BTreeMap::new();
        for (k, &id) in &self.map {
            by.entry(self.styles[id as usize].as_str()).or_default().push(k.clone());
        }
        by.into_iter()
            .map(|(s, mut ks)| {
                ks.sort();
                (s.to_string(), ks)
            })
            .collect()
    }
}

// ---------------------------------------------------------------- per-kind mirrors

#[derive(Debug, Clone, Default)]
pub(crate) struct GridSh {
    pub w: usize,
    pub h: usize,
    pub cells: Vec<String>,
    pub marks: Marks<(i64, i64)>,
    pub markers: BTreeMap<(i64, i64), (String, Option<String>)>,
}

impl GridSh {
    pub(crate) fn from_cells(rows: Vec<Vec<String>>) -> Self {
        let h = rows.len();
        let w = rows.iter().map(|r| r.len()).max().unwrap_or(0);
        let mut cells = Vec::with_capacity(w * h);
        for mut r in rows {
            r.resize(w, " ".to_string());
            cells.extend(r);
        }
        GridSh { w, h, cells, ..Default::default() }
    }
    fn idx(&self, x: i64, y: i64) -> Option<usize> {
        (x >= 0 && y >= 0 && (x as usize) < self.w && (y as usize) < self.h).then(|| y as usize * self.w + x as usize)
    }
    fn data(&self) -> GridData {
        let w = self.w.max(1);
        if self.cells.iter().all(|c| c.chars().count() == 1) {
            let rows = if self.w == 0 {
                vec![String::new(); self.h]
            } else {
                self.cells.chunks(w).map(|r| r.concat()).collect()
            };
            GridData { rows: Some(rows), cells: None }
        } else {
            let cells =
                if self.w == 0 { vec![vec![]; self.h] } else { self.cells.chunks(w).map(|r| r.to_vec()).collect() };
            GridData { rows: None, cells: Some(cells) }
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct ArraySh {
    pub items: Vec<Value>,
    pub pointers: BTreeMap<String, usize>,
    pub marks: Marks<usize>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct MapSh {
    pub entries: Vec<(String, Value)>,
    pub index: FastMap<String, usize>,
    pub marks: Marks<String>,
}

impl MapSh {
    pub(crate) fn from_entries(entries: Vec<(String, Value)>) -> Self {
        let mut m = MapSh::default();
        for (k, v) in entries {
            m.set(k, v);
        }
        m
    }
    fn set(&mut self, k: String, v: Value) {
        match self.index.get(&k) {
            Some(&i) => self.entries[i].1 = v,
            None => {
                self.index.insert(k.clone(), self.entries.len());
                self.entries.push((k, v));
            }
        }
    }
}

#[derive(Debug, Clone, Default)]
pub(crate) struct TreeSh {
    pub nodes: Vec<TreeNode>,
    pub marks: Marks<String>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct GraphSh {
    pub data: GraphData,
    pub node_marks: Marks<String>,
    pub edge_marks: Marks<(String, String)>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct CodeSh {
    pub data: CodeData,
    pub annotations: BTreeMap<usize, String>,
    pub marks: Marks<usize>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct MemorySh {
    pub data: MemoryData,
    pub pointers: BTreeMap<String, i64>,
    pub marks: Marks<i64>,
}

/// Custom kinds are opaque: the mirror is the last snapshot plus the ops sent since (v2 only).
#[derive(Debug, Clone, Default)]
pub(crate) struct CustomSh {
    pub data: Value,
    pub has_data: bool,
    pub pending: Vec<Value>,
}

#[derive(Debug, Clone)]
pub(crate) enum Shadow {
    Text(String),
    Grid(GridSh),
    Array(ArraySh),
    Map(MapSh),
    Tree(TreeSh),
    Graph(GraphSh),
    Code(CodeSh),
    Memory(MemorySh),
    Series(BTreeMap<String, Vec<f64>>),
    Custom(CustomSh),
}

impl Shadow {
    /// Apply an op to the mirror. Ops of the wrong kind are ignored.
    pub(crate) fn apply(&mut self, op: Op) -> Change {
        match (self, op) {
            (Shadow::Text(t), Op::Text(o)) => {
                match o {
                    TextOp::Set { text } => *t = text,
                    TextOp::Append { text } => t.push_str(&text),
                }
                Change::Data
            }
            (Shadow::Grid(g), Op::Grid(o)) => match o {
                GridOp::Set { x, y, v } => {
                    if let Some(i) = g.idx(x, y) {
                        g.cells[i] = v;
                    }
                    Change::Data
                }
                GridOp::SetMany { cells } => {
                    for (x, y, v) in cells {
                        if let Some(i) = g.idx(x, y) {
                            g.cells[i] = v;
                        }
                    }
                    Change::Data
                }
                GridOp::Fill { v } => {
                    g.cells.iter_mut().for_each(|c| c.clone_from(&v));
                    Change::Data
                }
                GridOp::Resize { width, height, fill } => {
                    let fill = fill.unwrap_or_else(|| " ".to_string());
                    let mut cells = vec![fill; width * height];
                    for y in 0..height.min(g.h) {
                        for x in 0..width.min(g.w) {
                            cells[y * width + x] = std::mem::take(&mut g.cells[y * g.w + x]);
                        }
                    }
                    g.w = width;
                    g.h = height;
                    g.cells = cells;
                    Change::Data
                }
                GridOp::Highlight { cells, style } => {
                    g.marks.add(cells, &style);
                    Change::Deco
                }
                GridOp::ClearHighlight { style } => {
                    g.marks.clear(style.as_deref());
                    Change::Deco
                }
                GridOp::Marker { x, y, label, style } => {
                    g.markers.insert((x, y), (label, style));
                    Change::Deco
                }
                GridOp::ClearMarkers => {
                    g.markers.clear();
                    Change::Deco
                }
            },
            (Shadow::Array(a), Op::Array(o)) => match o {
                ArrayOp::Set { i, v } => {
                    if let Some(slot) = a.items.get_mut(i) {
                        *slot = v;
                    }
                    Change::Data
                }
                ArrayOp::Push { v } => {
                    a.items.push(v);
                    Change::Data
                }
                ArrayOp::Pop => {
                    a.items.pop();
                    Change::Data
                }
                ArrayOp::Insert { i, v } => {
                    a.items.insert(i.min(a.items.len()), v);
                    Change::Data
                }
                ArrayOp::Remove { i } => {
                    if i < a.items.len() {
                        a.items.remove(i);
                    }
                    Change::Data
                }
                ArrayOp::Swap { i, j } => {
                    if i < a.items.len() && j < a.items.len() {
                        a.items.swap(i, j);
                    }
                    Change::Data
                }
                ArrayOp::Pointer { name, i } => {
                    match i {
                        Some(i) => a.pointers.insert(name, i),
                        None => a.pointers.remove(&name),
                    };
                    Change::Data
                }
                ArrayOp::Highlight { indices, style } => {
                    a.marks.add(indices, &style);
                    Change::Deco
                }
                ArrayOp::ClearHighlight { style } => {
                    a.marks.clear(style.as_deref());
                    Change::Deco
                }
            },
            (Shadow::Map(m), Op::Map(o)) => match o {
                MapOp::Set { k, v } => {
                    m.set(k, v);
                    Change::Data
                }
                MapOp::Del { k } => {
                    if let Some(i) = m.index.remove(&k) {
                        m.entries.remove(i);
                        for (j, (key, _)) in m.entries.iter().enumerate().skip(i) {
                            m.index.insert(key.clone(), j);
                        }
                    }
                    Change::Data
                }
                MapOp::Clear => {
                    m.entries.clear();
                    m.index.clear();
                    Change::Data
                }
                MapOp::Highlight { keys, style } => {
                    m.marks.add(keys, &style);
                    Change::Deco
                }
                MapOp::ClearHighlight { style } => {
                    m.marks.clear(style.as_deref());
                    Change::Deco
                }
            },
            (Shadow::Tree(t), Op::Tree(o)) => match o {
                TreeOp::AddNode { id, label, parent } => {
                    match t.nodes.iter_mut().find(|n| n.id == id) {
                        Some(n) => {
                            n.label = label;
                            n.parent = parent;
                        }
                        None => t.nodes.push(TreeNode { id, label, parent }),
                    }
                    Change::Data
                }
                TreeOp::SetLabel { id, label } => {
                    if let Some(n) = t.nodes.iter_mut().find(|n| n.id == id) {
                        n.label = label;
                    }
                    Change::Data
                }
                TreeOp::Remove { id } => {
                    let mut gone: std::collections::HashSet<String> = [id].into_iter().collect();
                    loop {
                        let before = gone.len();
                        for n in &t.nodes {
                            if n.parent.as_ref().is_some_and(|p| gone.contains(p)) {
                                gone.insert(n.id.clone());
                            }
                        }
                        if gone.len() == before {
                            break;
                        }
                    }
                    t.nodes.retain(|n| !gone.contains(&n.id));
                    Change::Data
                }
                TreeOp::Highlight { ids, style } => {
                    t.marks.add(ids, &style);
                    Change::Deco
                }
                TreeOp::ClearHighlight { style } => {
                    t.marks.clear(style.as_deref());
                    Change::Deco
                }
            },
            (Shadow::Graph(g), Op::Graph(o)) => match o {
                GraphOp::AddNode { node } => {
                    match g.data.nodes.iter_mut().find(|n| n.id == node.id) {
                        Some(n) => *n = node,
                        None => g.data.nodes.push(node),
                    }
                    Change::Data
                }
                GraphOp::AddEdge { edge } => {
                    g.data.edges.push(edge);
                    Change::Data
                }
                GraphOp::RemoveNode { id } => {
                    g.data.nodes.retain(|n| n.id != id);
                    g.data.edges.retain(|e| e.from != id && e.to != id);
                    Change::Data
                }
                GraphOp::RemoveEdge { from, to } => {
                    g.data.edges.retain(|e| !(e.from == from && e.to == to));
                    Change::Data
                }
                GraphOp::SetLabel { id, label } => {
                    if let Some(n) = g.data.nodes.iter_mut().find(|n| n.id == id) {
                        n.label = Some(label);
                    }
                    Change::Data
                }
                GraphOp::Highlight { nodes, edges, style } => {
                    g.node_marks.add(nodes, &style);
                    g.edge_marks.add(edges, &style);
                    Change::Deco
                }
                GraphOp::ClearHighlight { style } => {
                    g.node_marks.clear(style.as_deref());
                    g.edge_marks.clear(style.as_deref());
                    Change::Deco
                }
            },
            (Shadow::Code(c), Op::Code(o)) => match o {
                CodeOp::Pc { line } => {
                    c.data.pc = line;
                    Change::Data
                }
                CodeOp::EditLine { line, text } => {
                    if let Some(l) = c.data.lines.get_mut(line) {
                        *l = text;
                    }
                    Change::Data
                }
                CodeOp::InsertLine { line, text } => {
                    c.data.lines.insert(line.min(c.data.lines.len()), text);
                    Change::Data
                }
                CodeOp::DeleteLine { line } => {
                    if line < c.data.lines.len() {
                        c.data.lines.remove(line);
                    }
                    Change::Data
                }
                CodeOp::Annotate { line, text } => {
                    if text.is_empty() {
                        c.annotations.remove(&line);
                    } else {
                        c.annotations.insert(line, text);
                    }
                    Change::Data
                }
                CodeOp::Highlight { lines, style } => {
                    c.marks.add(lines, &style);
                    Change::Deco
                }
                CodeOp::ClearHighlight { style } => {
                    c.marks.clear(style.as_deref());
                    Change::Deco
                }
            },
            (Shadow::Memory(m), Op::Memory(o)) => match o {
                MemoryOp::Set { addr, v } => {
                    let d = &mut m.data;
                    if d.cells.is_empty() {
                        d.base = addr;
                    }
                    if addr < d.base {
                        let grow = (d.base - addr) as usize;
                        d.cells.splice(0..0, std::iter::repeat_n(0, grow));
                        d.base = addr;
                    }
                    let i = (addr - d.base) as usize;
                    if i >= d.cells.len() {
                        d.cells.resize(i + 1, 0);
                    }
                    d.cells[i] = v;
                    Change::Data
                }
                MemoryOp::Pointer { name, addr } => {
                    match addr {
                        Some(a) => m.pointers.insert(name, a),
                        None => m.pointers.remove(&name),
                    };
                    Change::Data
                }
                MemoryOp::Highlight { addrs, style } => {
                    m.marks.add(addrs, &style);
                    Change::Deco
                }
                MemoryOp::ClearHighlight { style } => {
                    m.marks.clear(style.as_deref());
                    Change::Deco
                }
            },
            (Shadow::Series(s), Op::Series(o)) => {
                match o {
                    SeriesOp::Push { name, v } => s.entry(name).or_default().push(v),
                    SeriesOp::Clear { name: Some(n) } => {
                        s.remove(&n);
                    }
                    SeriesOp::Clear { name: None } => s.clear(),
                }
                Change::Data
            }
            // Opaque ops are queued and re-sent as one patch at the next frame (v2).
            (Shadow::Custom(c), Op::Raw(v)) => {
                c.pending.push(v);
                Change::Deco
            }
            _ => Change::Data,
        }
    }

    /// Write the snapshot `data` JSON for this mirror.
    pub(crate) fn write_snapshot<W: Write>(&self, w: W) -> serde_json::Result<()> {
        match self {
            Shadow::Text(t) => serde_json::to_writer(w, &TextData { text: t.clone() }),
            Shadow::Grid(g) => serde_json::to_writer(w, &g.data()),
            Shadow::Array(a) => serde_json::to_writer(w, &ArrayData { items: a.items.clone() }),
            Shadow::Map(m) => serde_json::to_writer(w, &MapData { entries: m.entries.clone() }),
            Shadow::Tree(t) => serde_json::to_writer(w, &TreeData { nodes: t.nodes.clone() }),
            Shadow::Graph(g) => serde_json::to_writer(w, &g.data),
            Shadow::Code(c) => serde_json::to_writer(w, &c.data),
            Shadow::Memory(m) => serde_json::to_writer(w, &m.data),
            Shadow::Series(s) => serde_json::to_writer(w, &SeriesData { series: s.clone() }),
            Shadow::Custom(c) => serde_json::to_writer(w, &c.data),
        }
    }

    /// Whether a snapshot should be sent when declaring the view.
    pub(crate) fn has_snapshot(&self) -> bool {
        !matches!(self, Shadow::Custom(c) if !c.has_data)
    }

    /// Ops that re-create the decorations. `after_snapshot`: the viewer just received a snapshot
    /// (which resets everything), so pointers/annotations/markers are included and nothing needs
    /// clearing. Otherwise only highlights (and grid markers) are reset and re-sent.
    pub(crate) fn decorations(&self, after_snapshot: bool) -> Vec<Op> {
        let mut ops = vec![];
        let clear = !after_snapshot;
        match self {
            Shadow::Grid(g) => {
                if clear {
                    ops.push(Op::Grid(GridOp::ClearHighlight { style: None }));
                    ops.push(Op::Grid(GridOp::ClearMarkers));
                }
                for (style, cells) in g.marks.groups() {
                    ops.push(Op::Grid(GridOp::Highlight { cells, style }));
                }
                for (&(x, y), (label, style)) in &g.markers {
                    ops.push(Op::Grid(GridOp::Marker { x, y, label: label.clone(), style: style.clone() }));
                }
            }
            Shadow::Array(a) => {
                if clear {
                    ops.push(Op::Array(ArrayOp::ClearHighlight { style: None }));
                } else {
                    for (name, &i) in &a.pointers {
                        ops.push(Op::Array(ArrayOp::Pointer { name: name.clone(), i: Some(i) }));
                    }
                }
                for (style, indices) in a.marks.groups() {
                    ops.push(Op::Array(ArrayOp::Highlight { indices, style }));
                }
            }
            Shadow::Map(m) => {
                if clear {
                    ops.push(Op::Map(MapOp::ClearHighlight { style: None }));
                }
                for (style, keys) in m.marks.groups() {
                    ops.push(Op::Map(MapOp::Highlight { keys, style }));
                }
            }
            Shadow::Tree(t) => {
                if clear {
                    ops.push(Op::Tree(TreeOp::ClearHighlight { style: None }));
                }
                for (style, ids) in t.marks.groups() {
                    ops.push(Op::Tree(TreeOp::Highlight { ids, style }));
                }
            }
            Shadow::Graph(g) => {
                if clear {
                    ops.push(Op::Graph(GraphOp::ClearHighlight { style: None }));
                }
                type NodesEdges = (Vec<String>, Vec<(String, String)>);
                let mut by: BTreeMap<String, NodesEdges> = BTreeMap::new();
                for (s, n) in g.node_marks.groups() {
                    by.entry(s).or_default().0 = n;
                }
                for (s, e) in g.edge_marks.groups() {
                    by.entry(s).or_default().1 = e;
                }
                for (style, (nodes, edges)) in by {
                    ops.push(Op::Graph(GraphOp::Highlight { nodes, edges, style }));
                }
            }
            Shadow::Code(c) => {
                if clear {
                    ops.push(Op::Code(CodeOp::ClearHighlight { style: None }));
                } else {
                    for (&line, text) in &c.annotations {
                        ops.push(Op::Code(CodeOp::Annotate { line, text: text.clone() }));
                    }
                }
                for (style, lines) in c.marks.groups() {
                    ops.push(Op::Code(CodeOp::Highlight { lines, style }));
                }
            }
            Shadow::Memory(m) => {
                if clear {
                    ops.push(Op::Memory(MemoryOp::ClearHighlight { style: None }));
                } else {
                    for (name, &a) in &m.pointers {
                        ops.push(Op::Memory(MemoryOp::Pointer { name: name.clone(), addr: Some(a) }));
                    }
                }
                for (style, addrs) in m.marks.groups() {
                    ops.push(Op::Memory(MemoryOp::Highlight { addrs, style }));
                }
            }
            Shadow::Text(_) | Shadow::Series(_) | Shadow::Custom(_) => {}
        }
        // A pure "clear" with nothing to re-add is still needed (highlights may have been removed).
        ops
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marks_latest_wins() {
        let mut m: Marks<(i64, i64)> = Marks::default();
        m.add([(0, 0), (1, 0)], "frontier");
        m.add([(0, 0)], "visited");
        assert_eq!(m.groups(), vec![("frontier".into(), vec![(1, 0)]), ("visited".into(), vec![(0, 0)])]);
        m.clear(Some("frontier"));
        assert_eq!(m.groups(), vec![("visited".into(), vec![(0, 0)])]);
    }

    #[test]
    fn grid_mirror() {
        let mut g = Shadow::Grid(GridSh::from_cells(vec![vec!["a".into(), "b".into()], vec!["c".into()]]));
        g.apply(Op::Grid(GridOp::Set { x: 1, y: 1, v: "#".into() }));
        g.apply(Op::Grid(GridOp::Set { x: 9, y: 9, v: "?".into() }));
        let mut out = vec![];
        g.write_snapshot(&mut out).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), r##"{"rows":["ab","c#"]}"##);
        g.apply(Op::Grid(GridOp::Set { x: 0, y: 0, v: "10".into() }));
        let mut out = vec![];
        g.write_snapshot(&mut out).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), r##"{"cells":[["10","b"],["c","#"]]}"##);
        g.apply(Op::Grid(GridOp::Resize { width: 3, height: 1, fill: Some(".".into()) }));
        let mut out = vec![];
        g.write_snapshot(&mut out).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), r##"{"cells":[["10","b","."]]}"##);
    }

    #[test]
    fn map_del_reindexes() {
        let mut m = Shadow::Map(MapSh::from_entries(vec![
            ("a".into(), 1.into()),
            ("b".into(), 2.into()),
            ("c".into(), 3.into()),
        ]));
        m.apply(Op::Map(MapOp::Del { k: "a".into() }));
        m.apply(Op::Map(MapOp::Set { k: "c".into(), v: 9.into() }));
        let mut out = vec![];
        m.write_snapshot(&mut out).unwrap();
        assert_eq!(String::from_utf8(out).unwrap(), r#"{"entries":[["b",2],["c",9]]}"#);
    }

    #[test]
    fn tree_remove_subtree_and_memory_grow() {
        let mut t = Shadow::Tree(TreeSh::default());
        for (id, p) in [("r", None), ("a", Some("r")), ("b", Some("a")), ("c", Some("r"))] {
            t.apply(Op::Tree(TreeOp::AddNode { id: id.into(), label: id.into(), parent: p.map(Into::into) }));
        }
        t.apply(Op::Tree(TreeOp::Remove { id: "a".into() }));
        let Shadow::Tree(ts) = &t else { unreachable!() };
        assert_eq!(ts.nodes.iter().map(|n| n.id.as_str()).collect::<Vec<_>>(), ["r", "c"]);

        let mut m = Shadow::Memory(MemorySh { data: MemoryData { cells: vec![1, 2], base: 10 }, ..Default::default() });
        m.apply(Op::Memory(MemoryOp::Set { addr: 8, v: 7 }));
        m.apply(Op::Memory(MemoryOp::Set { addr: 13, v: 5 }));
        let Shadow::Memory(ms) = &m else { unreachable!() };
        assert_eq!((ms.data.base, ms.data.cells.clone()), (8, vec![7, 0, 1, 2, 0, 5]));
    }
}
