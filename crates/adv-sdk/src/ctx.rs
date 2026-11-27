//! [`Ctx`]: the solution's handle to the companion (logs, progress, values, views, frames).

use crate::emit::Emitter;
use crate::shadow::*;
use crate::views::*;
use adv_protocol::views::{CodeData, GraphData, MemoryData, kinds};
use adv_protocol::{Format, Invocation, LayoutNode, LogLevel, SplitDir};
use serde_json::Value;
use std::fmt::Display;
use std::io::Write;

/// Passed to `part1`/`part2`. All methods take `&self` and are cheap no-ops when the current
/// verbosity does not include their output, so they can be called unconditionally:
///
/// | output | emitted at verbosity |
/// |---|---|
/// | `log`, `progress`, `value` | ≥ 1 |
/// | views (`grid`, …), snapshots, `frame`, `layout` | ≥ 2 (ndjson only) |
/// | every patch op | ≥ 3 |
///
/// At verbosity 2 patch calls update the view's mirror and the view is re-sent as a snapshot at
/// the next [`Ctx::frame`].
///
/// To avoid formatting cost when logs are off, pass `format_args!(..)` (it implements `Display`
/// lazily) or use the [`crate::log!`] macro.
pub struct Ctx {
    em: Emitter,
    inv: Invocation,
}

impl Ctx {
    pub fn new(inv: Invocation, em: Emitter) -> Self {
        Ctx { em, inv }
    }

    /// A context that writes ndjson at `verbosity` into `out` (handy in tests).
    pub fn to_writer(verbosity: u8, out: impl Write + 'static) -> Self {
        let mut inv = Invocation::new("aoc", 0, 0, 1);
        inv.verbosity = verbosity;
        inv.format = Format::Ndjson;
        Ctx::new(inv, Emitter::new(verbosity, Format::Ndjson, Box::new(out), Box::new(std::io::sink())))
    }

    /// A context that emits nothing (verbosity 0).
    pub fn silent() -> Self {
        let inv = Invocation::new("aoc", 0, 0, 1);
        Ctx::new(inv, Emitter::new(0, Format::Plain, Box::new(std::io::sink()), Box::new(std::io::sink())))
    }

    pub fn verbosity(&self) -> u8 {
        self.em.verbosity()
    }
    /// True when views are emitted (verbosity ≥ 2 and ndjson). Guard expensive viz code with it.
    pub fn viz(&self) -> bool {
        self.em.views_enabled()
    }
    /// True when every patch is emitted (verbosity ≥ 3).
    pub fn viz_patches(&self) -> bool {
        self.em.patches_enabled()
    }
    pub fn invocation(&self) -> &Invocation {
        &self.inv
    }
    pub fn part(&self) -> u8 {
        self.inv.part
    }
    pub fn is_sample(&self) -> bool {
        self.inv.input == adv_protocol::InputKind::Sample
    }
    /// The shared emitter (for kit structures and custom integrations).
    pub fn emitter(&self) -> &Emitter {
        &self.em
    }

    // ------------------------------------------------------------ logs, progress, values

    pub fn log(&self, msg: impl Display) {
        self.em.log(LogLevel::Info, &msg);
    }
    pub fn log_at(&self, level: LogLevel, msg: impl Display) {
        self.em.log(level, &msg);
    }
    pub fn debug(&self, msg: impl Display) {
        self.em.log(LogLevel::Debug, &msg);
    }
    pub fn warn(&self, msg: impl Display) {
        self.em.log(LogLevel::Warn, &msg);
    }
    /// Progress (`total` may be `None`). Throttled to one message per 20 ms, except the final one.
    pub fn progress(&self, done: u64, total: impl Into<Option<u64>>) {
        self.em.progress(done, total.into(), None);
    }
    pub fn progress_label(&self, done: u64, total: impl Into<Option<u64>>, label: &str) {
        self.em.progress(done, total.into(), Some(label));
    }
    /// A watched scalar (latest value wins).
    pub fn value(&self, name: &str, value: impl Into<Value>) {
        if self.em.verbosity() >= 1 {
            self.em.value(name, value.into());
        }
    }

    // ------------------------------------------------------------ frames, layout

    /// Step boundary. At verbosity 2 every view changed since the last frame is re-sent first.
    /// An empty label sends an unlabeled frame.
    pub fn frame(&self, label: impl AsRef<str>) {
        if self.em.views_enabled() {
            let l = label.as_ref();
            self.em.frame((!l.is_empty()).then_some(l));
        }
    }
    /// Like [`Ctx::frame`] but builds the label only when frames are emitted.
    pub fn frame_with(&self, label: impl FnOnce() -> String) {
        if self.em.views_enabled() {
            let l = label();
            self.em.frame((!l.is_empty()).then_some(l.as_str()));
        }
    }
    /// Arrange views. See [`layout`] for constructors.
    pub fn layout(&self, root: LayoutNode) {
        self.em.layout(root);
    }

    // ------------------------------------------------------------ views

    /// A char grid from rows (`inp.lines()`, `grid.rows()` as strings, …).
    pub fn grid<S: AsRef<str>>(&self, id: &str, rows: impl IntoIterator<Item = S>) -> GridView {
        GridView { h: Handle::new(&self.em, id, kinds::GRID, || Shadow::Grid(GridSh::from_cells(rows_to_cells(rows)))) }
    }
    /// A grid of short string cells (e.g. numbers), row-major.
    pub fn grid_cells<R: IntoIterator<Item = V>, V: Display>(
        &self,
        id: &str,
        cells: impl IntoIterator<Item = R>,
    ) -> GridView {
        GridView {
            h: Handle::new(&self.em, id, kinds::GRID, || Shadow::Grid(GridSh::from_cells(cells_to_strings(cells)))),
        }
    }
    pub fn array<V: Into<Value>>(&self, id: &str, items: impl IntoIterator<Item = V>) -> ArrayView {
        ArrayView {
            h: Handle::new(&self.em, id, kinds::ARRAY, || {
                Shadow::Array(ArraySh { items: items.into_iter().map(Into::into).collect(), ..Default::default() })
            }),
        }
    }
    /// A key/value table, initially empty.
    pub fn map(&self, id: &str) -> MapView {
        MapView { h: Handle::new(&self.em, id, kinds::MAP, || Shadow::Map(MapSh::default())) }
    }
    /// A tree, initially empty.
    pub fn tree(&self, id: &str) -> TreeView {
        TreeView { h: Handle::new(&self.em, id, kinds::TREE, || Shadow::Tree(TreeSh::default())) }
    }
    /// A graph, initially empty. Chain `.directed(true)` for arrows.
    pub fn graph(&self, id: &str) -> GraphView {
        GraphView {
            h: Handle::new(&self.em, id, kinds::GRAPH, || {
                Shadow::Graph(GraphSh { data: GraphData::default(), ..Default::default() })
            }),
        }
    }
    /// A code listing.
    pub fn code<S: Display>(&self, id: &str, lines: impl IntoIterator<Item = S>) -> CodeView {
        CodeView {
            h: Handle::new(&self.em, id, kinds::CODE, || {
                Shadow::Code(CodeSh {
                    data: CodeData { lines: lines.into_iter().map(|l| l.to_string()).collect(), pc: None },
                    ..Default::default()
                })
            }),
        }
    }
    /// A memory strip starting at address 0.
    pub fn memory(&self, id: &str, cells: impl IntoIterator<Item = i64>) -> MemoryView {
        MemoryView {
            h: Handle::new(&self.em, id, kinds::MEMORY, || {
                Shadow::Memory(MemorySh {
                    data: MemoryData { cells: cells.into_iter().collect(), base: 0 },
                    ..Default::default()
                })
            }),
        }
    }
    /// Numeric series, initially empty.
    pub fn series(&self, id: &str) -> SeriesView {
        SeriesView { h: Handle::new(&self.em, id, kinds::SERIES, || Shadow::Series(Default::default())) }
    }
    pub fn text(&self, id: &str, text: impl Display) -> TextView {
        TextView { h: Handle::new(&self.em, id, kinds::TEXT, || Shadow::Text(text.to_string())) }
    }
    /// A view of a custom kind with the given props (`Value::Null` for none). Call
    /// [`CustomView::snapshot`] to send data.
    pub fn custom(&self, kind: &str, id: &str, props: impl Into<Value>) -> CustomView {
        let v = CustomView { h: Handle::new(&self.em, id, kind, || Shadow::Custom(CustomSh::default())) };
        let props = props.into();
        if props.is_null() { v } else { v.prop_object(props) }
    }

    /// A handle to an already declared grid view (used by kit `Viz`).
    pub(crate) fn find_grid(&self, id: &str) -> Option<GridView> {
        if !self.em.views_enabled() {
            return None;
        }
        match self.em.lookup(id) {
            Some((slot, kind)) if kind == kinds::GRID => Some(GridView { h: Handle::existing(&self.em, slot) }),
            _ => None,
        }
    }
}

impl CustomView {
    fn prop_object(self, props: Value) -> Self {
        match props {
            Value::Object(m) => m.into_iter().fold(self, |v, (k, val)| v.prop(&k, val)),
            other => self.prop("value", other),
        }
    }
}

/// Constructors for [`LayoutNode`] trees.
pub mod layout {
    use super::*;

    /// A leaf showing one view.
    pub fn view(id: &str) -> LayoutNode {
        LayoutNode::View { view: id.to_string() }
    }
    /// Children side by side.
    pub fn hsplit(children: impl IntoIterator<Item = LayoutNode>) -> LayoutNode {
        LayoutNode::Split { split: SplitDir::Horizontal, children: children.into_iter().collect(), weights: vec![] }
    }
    /// Children stacked.
    pub fn vsplit(children: impl IntoIterator<Item = LayoutNode>) -> LayoutNode {
        LayoutNode::Split { split: SplitDir::Vertical, children: children.into_iter().collect(), weights: vec![] }
    }
    /// Views side by side, by id.
    pub fn row(ids: &[&str]) -> LayoutNode {
        hsplit(ids.iter().map(|i| view(i)))
    }
    /// Views stacked, by id.
    pub fn column(ids: &[&str]) -> LayoutNode {
        vsplit(ids.iter().map(|i| view(i)))
    }
    /// Set split weights.
    pub fn weighted(node: LayoutNode, w: &[f32]) -> LayoutNode {
        match node {
            LayoutNode::Split { split, children, .. } => LayoutNode::Split { split, children, weights: w.to_vec() },
            leaf => leaf,
        }
    }
}

/// Log with lazy formatting: `log!(ctx, "x = {}", x)` formats only at verbosity ≥ 1.
#[macro_export]
macro_rules! log {
    ($ctx:expr, $($arg:tt)*) => {
        if $ctx.verbosity() >= 1 {
            $ctx.log(format_args!($($arg)*));
        }
    };
}
