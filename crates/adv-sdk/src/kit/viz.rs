//! Search instrumentation (KIT.md §4): [`Viz`] draws frontier / visited / path on a grid view.

use super::geom::Point;
use crate::ctx::Ctx;
use crate::emit::Emitter;
use crate::views::GridView;
use adv_protocol::views::styles;
use std::cell::Cell;

/// Where a search draws itself: a grid view declared earlier (usually with `grid.show(ctx, id)`),
/// plus how often to emit a frame. Pass it to the `*_viz` search functions, either built
/// explicitly or as `(&ctx, "map")`:
///
/// ```no_run
/// # use adv_sdk::{Ctx, kit::*};
/// # fn f(ctx: &Ctx, mut g: Grid<char>) {
/// g.show(ctx, "map");
/// let start = g.find(&'S').unwrap();
/// let r = bfs_viz(start, |&p| g.neighbors4(p).filter(|&q| g[q] != '#'), |_| false, (ctx, "map"));
/// let r = dijkstra_viz(start, |&p| g.neighbors4(p).map(|q| (q, 1)), |_| false, Viz::new(ctx, "map").every(50));
/// # }
/// ```
///
/// Below verbosity 2 (or if no grid view `id` exists) a `Viz` is inert and costs one branch.
#[derive(Clone)]
pub struct Viz {
    inner: Option<(GridView, Emitter)>,
    every: usize,
    ticks: Cell<usize>,
}

impl Viz {
    /// Draw on grid view `view_id`. Logs a warning (and stays inert) if there is no such grid view.
    pub fn new(ctx: &Ctx, view_id: &str) -> Viz {
        let inner = ctx.find_grid(view_id).map(|v| (v, ctx.emitter().clone()));
        if inner.is_none() && ctx.viz() {
            ctx.warn(format_args!("viz: no grid view {view_id:?}; call grid.show(ctx, {view_id:?}) first"));
        }
        Viz { inner, every: 1, ticks: Cell::new(0) }
    }
    /// An inert `Viz`.
    pub fn off() -> Viz {
        Viz { inner: None, every: 1, ticks: Cell::new(0) }
    }
    /// Emit a frame every `n` steps (BFS layers or priority-queue pops). Default 1.
    pub fn every(mut self, n: usize) -> Self {
        self.every = n.max(1);
        self
    }
    pub fn enabled(&self) -> bool {
        self.inner.is_some()
    }
    pub(crate) fn highlight(&self, pts: impl IntoIterator<Item = Option<Point>>, style: &str) {
        if let Some((v, _)) = &self.inner {
            let pts: Vec<Point> = pts.into_iter().flatten().collect();
            if !pts.is_empty() {
                v.highlight(pts, style);
            }
        }
    }
    pub(crate) fn clear(&self, style: &str) {
        if let Some((v, _)) = &self.inner {
            v.clear_highlight(style);
        }
    }
    /// Count a step; emit a frame every `every` steps.
    pub(crate) fn tick(&self, label: impl FnOnce() -> String) {
        if let Some((_, em)) = &self.inner {
            let t = self.ticks.get() + 1;
            self.ticks.set(t);
            if t.is_multiple_of(self.every) {
                em.frame(Some(&label()));
            }
        }
    }
    pub(crate) fn frame(&self, label: &str) {
        if let Some((_, em)) = &self.inner {
            em.frame(Some(label));
        }
    }
    /// Final frame: mark the path (if any).
    pub(crate) fn finish(&self, path: Option<Vec<Option<Point>>>) {
        if !self.enabled() {
            return;
        }
        self.clear(styles::FRONTIER);
        if let Some(p) = path {
            self.highlight(p, styles::PATH);
            self.frame("path");
        } else {
            self.frame("done");
        }
    }
}

impl From<(&Ctx, &str)> for Viz {
    fn from((ctx, id): (&Ctx, &str)) -> Self {
        Viz::new(ctx, id)
    }
}
impl From<(&mut Ctx, &str)> for Viz {
    fn from((ctx, id): (&mut Ctx, &str)) -> Self {
        Viz::new(ctx, id)
    }
}

/// Search nodes that have a grid position for [`Viz`]. Implemented for `Point`, integer pairs and
/// tuples starting with a `Point` (e.g. `(Point, Dir)` states). Implement it for your own state
/// types; return `None` to skip drawing a node.
pub trait VizPos {
    fn viz_pos(&self) -> Option<Point>;
}
impl VizPos for Point {
    fn viz_pos(&self) -> Option<Point> {
        Some(*self)
    }
}
impl VizPos for (i64, i64) {
    fn viz_pos(&self) -> Option<Point> {
        Some(Point::new(self.0, self.1))
    }
}
impl VizPos for (i32, i32) {
    fn viz_pos(&self) -> Option<Point> {
        Some(Point::new(self.0 as i64, self.1 as i64))
    }
}
impl VizPos for (usize, usize) {
    fn viz_pos(&self) -> Option<Point> {
        Some(Point::new(self.0 as i64, self.1 as i64))
    }
}
impl<T> VizPos for (Point, T) {
    fn viz_pos(&self) -> Option<Point> {
        Some(self.0)
    }
}
impl<T, U> VizPos for (Point, T, U) {
    fn viz_pos(&self) -> Option<Point> {
        Some(self.0)
    }
}
