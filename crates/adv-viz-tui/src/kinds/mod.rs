//! Built-in renderers, one per kind in `adv_protocol::views::kinds`.
//!
//! Each is a unit struct implementing [`TuiRenderer`]; they are public so callers can wrap or
//! reuse them (e.g. a custom kind that renders part of itself as a grid).

use crate::{TuiRegistry, TuiRenderer};
use std::sync::Arc;

mod array;
mod code;
mod graph;
mod grid;
mod map;
mod memory;
mod series;
mod text;
mod tree;

pub use array::ArrayRenderer;
pub use code::{CodeRenderer, follow_offset};
pub use graph::GraphRenderer;
pub use grid::{GridRenderer, grid_is_colorable};
pub use map::MapRenderer;
pub use memory::MemoryRenderer;
pub use series::{SeriesRenderer, downsample};
pub use text::TextRenderer;
pub use tree::{TreeRenderer, tree_lines};

/// Register every built-in renderer.
pub fn register_builtin(r: &mut TuiRegistry) {
    let all: [Arc<dyn TuiRenderer>; 9] = [
        Arc::new(TextRenderer),
        Arc::new(GridRenderer),
        Arc::new(ArrayRenderer),
        Arc::new(MapRenderer),
        Arc::new(TreeRenderer),
        Arc::new(GraphRenderer),
        Arc::new(CodeRenderer),
        Arc::new(MemoryRenderer),
        Arc::new(SeriesRenderer),
    ];
    for k in all {
        r.register(k);
    }
}

/// `let Some(s) = downcast!(state, T, area, buf) else { return };` — draws a notice on a
/// kind/state mismatch.
macro_rules! downcast {
    ($state:expr, $t:ty, $area:expr, $buf:expr) => {{
        let s = $state.as_any().downcast_ref::<$t>();
        if s.is_none() {
            $crate::util::notice($buf, $area, &format!("(state is not a {})", stringify!($t)));
        }
        s
    }};
}
pub(crate) use downcast;
