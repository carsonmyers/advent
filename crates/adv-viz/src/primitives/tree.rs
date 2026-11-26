use super::common::*;
use crate::{VizError, ViewState};
use adv_protocol::views::{TreeData, TreeOp, kinds};
use indexmap::IndexMap;
use serde_json::{Value, json};

/// One node of a [`TreeState`].
#[derive(Debug, Clone, PartialEq)]
pub struct TreeNodeInfo {
    pub id: String,
    pub label: String,
    pub parent: Option<String>,
    /// Child ids in insertion order.
    pub children: Vec<String>,
}

/// State of a `tree` view: a forest of labelled nodes.
///
/// Nodes live in an id-keyed map (insertion order); each node stores its parent and ordered
/// children, and the roots are kept in insertion order. `add_node` with an existing id or an
/// unknown parent is an error. `remove` drops the whole subtree (and nothing else; highlights on
/// removed ids are kept but match no node). A snapshot may list nodes in any order as long as
/// every parent exists and there are no cycles; it clears highlights.
#[derive(Debug, Clone, Default)]
pub struct TreeState {
    props: Value,
    nodes: IndexMap<String, TreeNodeInfo>,
    roots: Vec<String>,
    highlights: Highlights<String>,
}

impl TreeState {
    pub fn new(props: Value) -> Self {
        Self { props, ..Default::default() }
    }
    pub fn props(&self) -> &Value {
        &self.props
    }
    pub fn roots(&self) -> &[String] {
        &self.roots
    }
    /// Children of `id` (empty when unknown or a leaf).
    pub fn children(&self, id: &str) -> &[String] {
        self.nodes.get(id).map_or(&[], |n| n.children.as_slice())
    }
    pub fn node(&self, id: &str) -> Option<&TreeNodeInfo> {
        self.nodes.get(id)
    }
    pub fn label(&self, id: &str) -> Option<&str> {
        self.nodes.get(id).map(|n| n.label.as_str())
    }
    pub fn parent(&self, id: &str) -> Option<&str> {
        self.nodes.get(id).and_then(|n| n.parent.as_deref())
    }
    pub fn contains(&self, id: &str) -> bool {
        self.nodes.contains_key(id)
    }
    /// All nodes in insertion order.
    pub fn nodes(&self) -> impl Iterator<Item = &TreeNodeInfo> {
        self.nodes.values()
    }
    pub fn len(&self) -> usize {
        self.nodes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }
    /// Depth of a node (roots are 0).
    pub fn depth(&self, id: &str) -> Option<usize> {
        let mut n = self.nodes.get(id)?;
        let mut d = 0;
        while let Some(p) = &n.parent {
            n = self.nodes.get(p)?;
            d += 1;
        }
        Some(d)
    }
    /// Depth-first pre-order walk: `(depth, node)` for every node.
    pub fn walk(&self) -> Vec<(usize, &TreeNodeInfo)> {
        let mut out = Vec::with_capacity(self.nodes.len());
        let mut stack: Vec<(usize, &str)> = self.roots.iter().rev().map(|r| (0, r.as_str())).collect();
        while let Some((d, id)) = stack.pop() {
            if let Some(n) = self.nodes.get(id) {
                out.push((d, n));
                stack.extend(n.children.iter().rev().map(|c| (d + 1, c.as_str())));
            }
        }
        out
    }
    pub fn highlight_of(&self, id: &str) -> Option<&str> {
        self.highlights.style_of(id)
    }
    pub fn highlights(&self) -> &Highlights<String> {
        &self.highlights
    }
    pub fn to_json(&self) -> Value {
        json!({
            "roots": self.roots,
            "nodes": self.nodes.values().map(|n| json!({"id": n.id, "label": n.label, "parent": n.parent, "children": n.children})).collect::<Vec<_>>(),
            "highlights": self.highlights.to_json(),
        })
    }

    fn add(&mut self, id: String, label: String, parent: Option<String>) -> Result<(), String> {
        if self.nodes.contains_key(&id) {
            return Err(format!("add_node: duplicate id {id:?}"));
        }
        match &parent {
            Some(p) => self
                .nodes
                .get_mut(p)
                .ok_or_else(|| format!("add_node: unknown parent {p:?}"))?
                .children
                .push(id.clone()),
            None => self.roots.push(id.clone()),
        }
        self.nodes.insert(id.clone(), TreeNodeInfo { id, label, parent, children: Vec::new() });
        Ok(())
    }

    fn apply_op(&mut self, op: TreeOp) -> Result<(), String> {
        match op {
            TreeOp::AddNode { id, label, parent } => self.add(id, label, parent)?,
            TreeOp::SetLabel { id, label } => {
                self.nodes.get_mut(&id).ok_or_else(|| format!("set_label: unknown id {id:?}"))?.label = label
            }
            TreeOp::Remove { id } => {
                let node = self.nodes.get(&id).ok_or_else(|| format!("remove: unknown id {id:?}"))?;
                match node.parent.clone() {
                    Some(p) => {
                        if let Some(pn) = self.nodes.get_mut(&p) {
                            pn.children.retain(|c| c != &id);
                        }
                    }
                    None => self.roots.retain(|r| r != &id),
                }
                let mut stack = vec![id];
                while let Some(cur) = stack.pop() {
                    if let Some(n) = self.nodes.shift_remove(&cur) {
                        stack.extend(n.children);
                    }
                }
            }
            TreeOp::Highlight { ids, style } => self.highlights.add(&style, ids),
            TreeOp::ClearHighlight { style } => self.highlights.clear(style.as_deref()),
        }
        Ok(())
    }

    fn rebuilt_from(&self, d: TreeData) -> Result<Self, String> {
        let mut t = TreeState::new(self.props.clone());
        for n in &d.nodes {
            if t.nodes.contains_key(&n.id) {
                return Err(format!("snapshot: duplicate id {:?}", n.id));
            }
            t.nodes.insert(
                n.id.clone(),
                TreeNodeInfo { id: n.id.clone(), label: n.label.clone(), parent: n.parent.clone(), children: vec![] },
            );
        }
        for n in &d.nodes {
            match &n.parent {
                None => t.roots.push(n.id.clone()),
                Some(p) => t
                    .nodes
                    .get_mut(p)
                    .ok_or_else(|| format!("snapshot: unknown parent {p:?} of {:?}", n.id))?
                    .children
                    .push(n.id.clone()),
            }
        }
        if t.walk().len() != t.nodes.len() {
            return Err("snapshot: parent links contain a cycle".into());
        }
        Ok(t)
    }
}

impl ViewState for TreeState {
    state_boilerplate!(kinds::TREE);

    fn apply_snapshot(&mut self, data: &Value) -> Result<(), VizError> {
        let d: TreeData = de(data).map_err(|m| bad(kinds::TREE, format!("snapshot: {m}")))?;
        *self = self.rebuilt_from(d).map_err(|m| bad(kinds::TREE, m))?;
        Ok(())
    }

    fn apply_patch(&mut self, ops: &[Value]) -> Result<(), VizError> {
        patch_each(kinds::TREE, ops, |op| self.apply_op(de::<TreeOp>(op)?))
    }

    fn approx_bytes(&self) -> usize {
        64 + self
            .nodes
            .values()
            .map(|n| 128 + n.id.len() * 3 + n.label.len() + n.children.len() * 24)
            .sum::<usize>()
            + self.highlights.approx_bytes(32)
    }
}
