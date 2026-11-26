use super::common::*;
use crate::{VizError, ViewState};
use adv_protocol::views::{GraphData, GraphEdge, GraphNode, GraphOp, GraphProps, kinds};
use indexmap::{IndexMap, IndexSet};
use serde_json::{Value, json};

/// A node of a [`GraphState`].
#[derive(Debug, Clone, PartialEq)]
pub struct GraphNodeInfo {
    pub id: String,
    pub label: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
}

impl GraphNodeInfo {
    /// The label, or the id when there is none.
    pub fn display_label(&self) -> &str {
        self.label.as_deref().unwrap_or(&self.id)
    }
}

/// An edge of a [`GraphState`].
#[derive(Debug, Clone, PartialEq)]
pub struct GraphEdgeInfo {
    pub from: String,
    pub to: String,
    pub label: Option<String>,
}

/// State of a `graph` view.
///
/// Nodes and edges are kept in insertion order; at most one edge per `(from, to)` pair (for an
/// undirected graph `(a, b)` and `(b, a)` are the same edge, stored in its first orientation).
/// Out/in adjacency sets are maintained incrementally, so [`successors`](Self::successors),
/// [`predecessors`](Self::predecessors) and [`neighbors`](Self::neighbors) are O(degree).
///
/// `add_node` on an existing id updates it; `add_edge` creates missing endpoints and updates an
/// existing edge's label. Removing a missing node/edge or relabelling a missing node is an error.
/// Highlights are sticky and keyed by node id / `(from, to)`; a snapshot clears them.
#[derive(Debug, Clone, Default)]
pub struct GraphState {
    props: GraphProps,
    nodes: IndexMap<String, GraphNodeInfo>,
    edges: IndexMap<(String, String), GraphEdgeInfo>,
    out_adj: IndexMap<String, IndexSet<String>>,
    in_adj: IndexMap<String, IndexSet<String>>,
    node_highlights: Highlights<String>,
    edge_highlights: Highlights<(String, String)>,
}

impl GraphState {
    pub fn new(props: GraphProps) -> Self {
        Self { props, ..Default::default() }
    }
    pub fn props(&self) -> &GraphProps {
        &self.props
    }
    pub fn is_directed(&self) -> bool {
        self.props.directed
    }
    pub fn nodes(&self) -> impl Iterator<Item = &GraphNodeInfo> {
        self.nodes.values()
    }
    pub fn node(&self, id: &str) -> Option<&GraphNodeInfo> {
        self.nodes.get(id)
    }
    /// Index of a node in insertion order (handy for layout arrays).
    pub fn node_index(&self, id: &str) -> Option<usize> {
        self.nodes.get_index_of(id)
    }
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
    pub fn edges(&self) -> impl Iterator<Item = &GraphEdgeInfo> {
        self.edges.values()
    }
    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }
    /// Look up an edge (either orientation when undirected).
    pub fn edge(&self, from: &str, to: &str) -> Option<&GraphEdgeInfo> {
        self.edge_key(from, to).and_then(|k| self.edges.get(&k))
    }
    /// Targets of edges leaving `id`.
    pub fn successors(&self, id: &str) -> impl Iterator<Item = &str> {
        self.out_adj.get(id).into_iter().flat_map(|s| s.iter().map(|x| x.as_str()))
    }
    /// Sources of edges entering `id`.
    pub fn predecessors(&self, id: &str) -> impl Iterator<Item = &str> {
        self.in_adj.get(id).into_iter().flat_map(|s| s.iter().map(|x| x.as_str()))
    }
    /// Successors if directed; successors ∪ predecessors (deduplicated) if undirected.
    pub fn neighbors(&self, id: &str) -> Vec<&str> {
        let mut v: Vec<&str> = self.successors(id).collect();
        if !self.props.directed {
            for p in self.predecessors(id) {
                if !v.contains(&p) {
                    v.push(p);
                }
            }
        }
        v
    }
    pub fn node_highlight_of(&self, id: &str) -> Option<&str> {
        self.node_highlights.style_of(id)
    }
    /// Edge highlight (either orientation when undirected).
    pub fn edge_highlight_of(&self, from: &str, to: &str) -> Option<&str> {
        let k = (from.to_string(), to.to_string());
        let a = self.edge_highlights.style_of(&k);
        if a.is_some() || self.props.directed {
            return a;
        }
        self.edge_highlights.style_of(&(k.1, k.0))
    }
    pub fn node_highlights(&self) -> &Highlights<String> {
        &self.node_highlights
    }
    pub fn edge_highlights(&self) -> &Highlights<(String, String)> {
        &self.edge_highlights
    }
    pub fn to_json(&self) -> Value {
        json!({
            "directed": self.props.directed,
            "nodes": self.nodes.values().map(|n| json!([n.id, n.label, n.x, n.y])).collect::<Vec<_>>(),
            "edges": self.edges.values().map(|e| json!([e.from, e.to, e.label])).collect::<Vec<_>>(),
            "adj": self.out_adj,
            "node_highlights": self.node_highlights.to_json(),
            "edge_highlights": self.edge_highlights.to_json(),
        })
    }

    fn edge_key(&self, from: &str, to: &str) -> Option<(String, String)> {
        let k = (from.to_string(), to.to_string());
        if self.edges.contains_key(&k) {
            return Some(k);
        }
        if !self.props.directed {
            let r = (k.1, k.0);
            if self.edges.contains_key(&r) {
                return Some(r);
            }
        }
        None
    }

    fn ensure_node(&mut self, id: &str) {
        if !self.nodes.contains_key(id) {
            self.nodes.insert(id.to_string(), GraphNodeInfo { id: id.to_string(), label: None, x: None, y: None });
            self.out_adj.insert(id.to_string(), IndexSet::new());
            self.in_adj.insert(id.to_string(), IndexSet::new());
        }
    }

    fn add_node(&mut self, n: GraphNode) {
        self.ensure_node(&n.id);
        let slot = self.nodes.get_mut(&n.id).unwrap();
        slot.label = n.label;
        slot.x = n.x;
        slot.y = n.y;
    }

    fn add_edge(&mut self, e: GraphEdge) {
        if let Some(k) = self.edge_key(&e.from, &e.to) {
            self.edges.get_mut(&k).unwrap().label = e.label;
            return;
        }
        self.ensure_node(&e.from);
        self.ensure_node(&e.to);
        self.out_adj.get_mut(&e.from).unwrap().insert(e.to.clone());
        self.in_adj.get_mut(&e.to).unwrap().insert(e.from.clone());
        self.edges.insert((e.from.clone(), e.to.clone()), GraphEdgeInfo { from: e.from, to: e.to, label: e.label });
    }

    fn remove_edge_key(&mut self, k: &(String, String)) {
        self.edges.shift_remove(k);
        if let Some(s) = self.out_adj.get_mut(&k.0) {
            s.shift_remove(&k.1);
        }
        if let Some(s) = self.in_adj.get_mut(&k.1) {
            s.shift_remove(&k.0);
        }
    }

    fn apply_op(&mut self, op: GraphOp) -> Result<(), String> {
        match op {
            GraphOp::AddNode { node } => self.add_node(node),
            GraphOp::AddEdge { edge } => self.add_edge(edge),
            GraphOp::RemoveNode { id } => {
                if !self.nodes.contains_key(&id) {
                    return Err(format!("remove_node: unknown id {id:?}"));
                }
                let outs: Vec<String> = self.successors(&id).map(str::to_string).collect();
                let ins: Vec<String> = self.predecessors(&id).map(str::to_string).collect();
                for t in outs {
                    self.remove_edge_key(&(id.clone(), t));
                }
                for f in ins {
                    self.remove_edge_key(&(f, id.clone()));
                }
                self.nodes.shift_remove(&id);
                self.out_adj.shift_remove(&id);
                self.in_adj.shift_remove(&id);
            }
            GraphOp::RemoveEdge { from, to } => {
                let k = self.edge_key(&from, &to).ok_or_else(|| format!("remove_edge: no edge {from:?}->{to:?}"))?;
                self.remove_edge_key(&k);
            }
            GraphOp::SetLabel { id, label } => {
                self.nodes.get_mut(&id).ok_or_else(|| format!("set_label: unknown id {id:?}"))?.label = Some(label)
            }
            GraphOp::Highlight { nodes, edges, style } => {
                if !nodes.is_empty() {
                    self.node_highlights.add(&style, nodes);
                }
                if !edges.is_empty() {
                    let keys: Vec<_> =
                        edges.into_iter().map(|(f, t)| self.edge_key(&f, &t).unwrap_or((f, t))).collect();
                    self.edge_highlights.add(&style, keys);
                }
            }
            GraphOp::ClearHighlight { style } => {
                self.node_highlights.clear(style.as_deref());
                self.edge_highlights.clear(style.as_deref());
            }
        }
        Ok(())
    }
}

impl ViewState for GraphState {
    state_boilerplate!(kinds::GRAPH);

    fn apply_snapshot(&mut self, data: &Value) -> Result<(), VizError> {
        let d: GraphData = de(data).map_err(|m| bad(kinds::GRAPH, format!("snapshot: {m}")))?;
        let mut g = GraphState::new(self.props.clone());
        for n in d.nodes {
            g.add_node(n);
        }
        for e in d.edges {
            g.add_edge(e);
        }
        *self = g;
        Ok(())
    }

    fn apply_patch(&mut self, ops: &[Value]) -> Result<(), VizError> {
        patch_each(kinds::GRAPH, ops, |op| self.apply_op(de::<GraphOp>(op)?))
    }

    fn approx_bytes(&self) -> usize {
        64 + self.nodes.values().map(|n| 160 + n.id.len() * 3 + n.label.as_ref().map_or(0, |l| l.len())).sum::<usize>()
            + self.edges.values().map(|e| 160 + (e.from.len() + e.to.len()) * 3).sum::<usize>()
            + self.node_highlights.approx_bytes(32)
            + self.edge_highlights.approx_bytes(56)
    }
}
