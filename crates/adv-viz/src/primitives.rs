//! Built-in primitive view states, one per kind in `adv_protocol::views::kinds`.
//!
//! Renderers downcast a `&dyn ViewState` to the concrete state with
//! `state.as_any().downcast_ref::<GridState>()` (or [`crate::Scene::state_as`]).
//!
//! | kind | state | representation |
//! |---|---|---|
//! | `text` | [`TextState`] | one `String` |
//! | `grid` | [`GridState`] | row-major `Vec<u32>` symbol ids + interned symbol table |
//! | `array` | [`ArrayState`] | `Vec<Value>` + named pointers + per-index highlights |
//! | `map` | [`MapState`] | ordered `IndexMap<String, Value>` (optionally kept sorted) |
//! | `tree` | [`TreeState`] | id → node (parent, ordered children), ordered roots |
//! | `graph` | [`GraphState`] | ordered nodes/edges + out/in adjacency sets |
//! | `code` | [`CodeState`] | lines + `pc` + annotations by line |
//! | `memory` | [`MemoryState`] | `base` + `Vec<i64>` + named address pointers |
//! | `series` | [`SeriesState`] | name → `Vec<f64>` |
//!
//! All highlights use [`Highlights`]: sticky style → key sets where the most recently applied
//! style wins. Patch semantics: each op is applied independently; a bad op returns
//! [`VizError::BadData`] and leaves the state unchanged *for that op*
//! (later ops in the same patch still apply; the first error is returned). A bad snapshot leaves
//! the state entirely unchanged.

use crate::{KindRegistry, ViewKind, ViewState, VizError};
use adv_protocol::views::kinds;
use serde_json::Value;
use std::sync::Arc;

mod array;
mod code;
mod common;
mod graph;
mod grid;
mod map;
mod memory;
mod series;
mod text;
mod tree;

pub use array::ArrayState;
pub use code::CodeState;
pub use common::{FxBuild, FxHashMap, FxHasher, Highlights, display_value, value_bytes};
pub use graph::{GraphEdgeInfo, GraphNodeInfo, GraphState};
pub use grid::{BLANK, GridMarker, GridState, MAX_GRID_CELLS};
pub use map::MapState;
pub use memory::{MAX_MEMORY_CELLS, MemoryState};
pub use series::SeriesState;
pub use text::TextState;
pub use tree::{TreeNodeInfo, TreeState};

use common::{bad, de_props};

/// Signature of a [`FnKind`] constructor.
pub type InitFn = fn(&Value) -> Result<Box<dyn ViewState>, VizError>;

/// A [`ViewKind`] backed by a plain function — the easiest way to register a kind, built-in or
/// custom: `registry.register(Arc::new(FnKind::new("asm", |props| Ok(Box::new(AsmState::new(props))))))`.
#[derive(Clone, Copy)]
pub struct FnKind {
    name: &'static str,
    init: InitFn,
}

impl FnKind {
    pub const fn new(name: &'static str, init: InitFn) -> Self {
        Self { name, init }
    }
}

impl ViewKind for FnKind {
    fn name(&self) -> &'static str {
        self.name
    }
    fn init(&self, props: &Value) -> Result<Box<dyn ViewState>, VizError> {
        (self.init)(props)
    }
}

/// The built-in kinds, in `kinds::ALL` order.
pub const BUILTIN: &[FnKind] = &[
    FnKind::new(kinds::TEXT, |p| Ok(Box::new(TextState::new(p.clone())))),
    FnKind::new(kinds::GRID, |p| Ok(Box::new(GridState::new(de_props(kinds::GRID, p)?)))),
    FnKind::new(kinds::ARRAY, |p| Ok(Box::new(ArrayState::new(p.clone())))),
    FnKind::new(kinds::MAP, |p| Ok(Box::new(MapState::new(de_props(kinds::MAP, p)?)))),
    FnKind::new(kinds::TREE, |p| Ok(Box::new(TreeState::new(p.clone())))),
    FnKind::new(kinds::GRAPH, |p| Ok(Box::new(GraphState::new(de_props(kinds::GRAPH, p)?)))),
    FnKind::new(kinds::CODE, |p| Ok(Box::new(CodeState::new(p.clone())))),
    FnKind::new(kinds::MEMORY, |p| {
        Ok(Box::new(MemoryState::new(de_props(kinds::MEMORY, p)?).map_err(|m| bad(kinds::MEMORY, m))?))
    }),
    FnKind::new(kinds::SERIES, |p| Ok(Box::new(SeriesState::new(p.clone())))),
];

/// Register every built-in primitive.
pub fn register_builtin(registry: &mut KindRegistry) {
    for k in BUILTIN {
        registry.register(Arc::new(*k));
    }
}

/// Canonical, deterministic JSON dump of a built-in state (for tests, debugging and `-vv`
/// dumps). `None` for states of other (custom) kinds.
pub fn state_to_json(state: &dyn ViewState) -> Option<Value> {
    let a = state.as_any();
    macro_rules! try_types {
        ($($t:ty),*) => {
            $(if let Some(s) = a.downcast_ref::<$t>() { return Some(s.to_json()); })*
        };
    }
    try_types!(TextState, GridState, ArrayState, MapState, TreeState, GraphState, CodeState, MemoryState, SeriesState);
    None
}
