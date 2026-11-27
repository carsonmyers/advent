//! The puzzle utility kit: input shaping, data structures, algorithms and instrumentation.
//!
//! The API is specified language-neutrally in `sdk/spec/KIT.md` and pinned by the conformance
//! cases in `sdk/spec/kit/*.json` (run by `tests/conformance.rs`). Everything is re-exported here,
//! so `use adv_sdk::kit::*;` is all a solution needs.
//!
//! | area | items |
//! |---|---|
//! | input | [`lines`], [`blocks`]/[`sections`], [`words`], [`chars`], [`ints`], [`uints`], [`floats`], [`int_rows`], [`grid`], [`digit_grid`], [`parse`], [`parse_lines`], [`Pattern`], [`Parsed`] |
//! | structures | [`Grid`], [`Point`], [`Dir`], [`Counter`], [`Interval`], [`IntervalSet`], [`UnionFind`], [`FastMap`], [`FastSet`] |
//! | searches | [`bfs`], [`bfs_all`], [`dfs`], [`dijkstra`], [`astar`], [`flood_fill`], [`regions`], [`topo_sort`] (+ `*_viz`) |
//! | math | [`gcd`], [`lcm`], [`crt`], [`egcd`], [`mod_inv`], [`mod_pow`], [`shoelace`], [`lattice_points`], [`binary_search`] |
//! | misc | [`find_cycle`], [`nth_state`], [`memoize`], [`combinations`], [`permutations`], [`next_permutation`] |
//! | instrumentation | [`Grid::show`], [`Viz`], [`VizPos`] |

pub mod collections;
pub mod combi;
pub mod geom;
pub mod grid;
pub mod hash;
pub mod math;
pub mod parse;
pub mod search;
pub mod text;
pub mod viz;

pub use collections::{Counter, Interval, IntervalSet, UnionFind};
pub use combi::{Combinations, Permutations, combinations, next_permutation, permutations};
pub use geom::{Dir, Point, Pos, Vec2, manhattan};
pub use grid::{Grid, Neighbors};
pub use hash::{FastMap, FastSet, FxHasher};
pub use math::{
    LatticePoints, Memo, binary_search, crt, egcd, find_cycle, gcd, lattice_points, lcm, memoize, mod_inv, mod_pow,
    nth_state, shoelace,
};
pub use parse::{Parsed, Pattern, PatternError, Val, parse, parse_lines};
pub use search::{
    AstarResult, BfsResult, Cost, DijkstraResult, SearchResult, astar, astar_viz, bfs, bfs_all, bfs_viz, dfs, dijkstra,
    dijkstra_viz, flood_fill, flood_fill_by, flood_fill_viz, regions, topo_sort,
};
pub use text::{blocks, chars, digit_grid, floats, grid, int_rows, ints, lines, sections, uints, words};
pub use viz::{Viz, VizPos};
