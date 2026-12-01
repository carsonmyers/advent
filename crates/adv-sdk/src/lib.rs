//! # adv-sdk
//!
//! Rust SDK for adv puzzle solutions.
//!
//! * Protocol layer: [`run`] parses the invocation (`adv_protocol::Invocation`), reads stdin, and
//!   calls `part1`/`part2` with an [`Input`] and a [`Ctx`]. `Ctx` provides `log` / `progress` /
//!   `value`, view handles (`grid`, `array`, `map`, `tree`, `graph`, `code`, `memory`, `series`,
//!   `text`, `custom`), `layout` and `frame`, all gated on the verbosity.
//! * [`kit`]: input shaping, data structures and algorithms — API defined by `sdk/spec/KIT.md`,
//!   behavior pinned by `sdk/spec/kit/*.json` conformance cases.
//!
//! ```no_run
//! use adv_sdk::{run, Ctx, Input, kit::*};
//!
//! fn part1(inp: &Input, ctx: &mut Ctx) -> usize {
//!     let mut g = inp.grid();
//!     g.show(ctx, "map");
//!     let start = g.find(&'S').unwrap();
//!     let r = bfs_viz(start, |&p| g.neighbors4(p).filter(|&q| g[q] != '#'), |_| false, (&*ctx, "map"));
//!     r.dist.len()
//! }
//!
//! fn part2(inp: &Input, _ctx: &mut Ctx) -> i64 {
//!     inp.ints().iter().sum()
//! }
//!
//! fn main() {
//!     run(part1, part2);
//! }
//! ```

pub use adv_protocol as protocol;

mod ctx;
mod emit;
mod input;
pub mod kit;
mod run;
mod shadow;
mod views;

pub use adv_protocol::{LayoutNode, LogLevel};
pub use ctx::{Ctx, layout};
pub use emit::Emitter;
pub use input::Input;
pub use run::{STACK_SIZE, exit, run, run_with};
pub use views::{
    ArrayView, CodeView, CustomView, GraphView, GridView, MapView, MemoryView, SeriesView, TextView, TreeView,
};

/// Everything a solution usually needs: `use adv_sdk::prelude::*;`.
pub mod prelude {
    pub use crate::kit::*;
    pub use crate::{Ctx, Input, layout, run};
    /// A part may return any `Display` value (`-> impl Display + use<>` in the template).
    pub use std::fmt::Display;
}

#[cfg(test)]
mod tests;
