//! Graph searches and grid fills (KIT.md §3). Generic over the node type `N` (anything
//! `Clone + Eq + Hash`) with a `neighbors(&node)` callback returning any `IntoIterator`.
//!
//! Every search has a `*_viz` twin taking a [`Viz`] (or `(&ctx, "view")`) that draws
//! `frontier` / `visited` / `path` highlights on a grid view; it requires `N: VizPos`.

use super::geom::{Point, Pos};
use super::grid::Grid;
use super::hash::{FastMap, FastSet};
use super::viz::{Viz, VizPos};
use adv_protocol::views::styles::{FRONTIER, VISITED};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BinaryHeap};
use std::hash::Hash;
use std::ops::Add;

fn no_pos<N>(_: &N) -> Option<Point> {
    None
}

fn walk_back<N: Clone + Eq + Hash>(parent: &FastMap<N, N>, goal: &N) -> Vec<N> {
    let mut path = vec![goal.clone()];
    let mut cur = goal;
    while let Some(p) = parent.get(cur) {
        path.push(p.clone());
        cur = p;
    }
    path.reverse();
    path
}

/// Result of [`bfs`] / [`dijkstra`].
#[derive(Debug, Clone)]
pub struct SearchResult<N: Hash + Eq, C> {
    /// Distance of every reached node (for Dijkstra stopped at a goal: best known so far).
    pub dist: FastMap<N, C>,
    /// The first goal reached, if any.
    pub goal: Option<N>,
    /// Start → goal, both included.
    pub path: Option<Vec<N>>,
    /// Predecessor of every reached node except the start.
    pub parent: FastMap<N, N>,
}

impl<N: Clone + Eq + Hash, C: Copy> SearchResult<N, C> {
    /// Distance to the goal.
    pub fn goal_dist(&self) -> Option<C> {
        self.goal.as_ref().map(|g| self.dist[g])
    }
    /// Path from the start to any reached node.
    pub fn path_to(&self, n: &N) -> Option<Vec<N>> {
        self.dist.contains_key(n).then(|| walk_back(&self.parent, n))
    }
}

pub type BfsResult<N> = SearchResult<N, usize>;
pub type DijkstraResult<N, C> = SearchResult<N, C>;

/// Unweighted breadth-first search from `start` until `is_goal` (checked when a node is first
/// reached, including the start). Pass `|_| false` to explore everything.
pub fn bfs<N, I>(start: N, neighbors: impl FnMut(&N) -> I, is_goal: impl FnMut(&N) -> bool) -> BfsResult<N>
where
    N: Clone + Eq + Hash,
    I: IntoIterator<Item = N>,
{
    bfs_impl(start, neighbors, is_goal, &Viz::off(), no_pos)
}

/// [`bfs`] that draws each layer (one frame per layer, or per `every` layers).
pub fn bfs_viz<N, I>(
    start: N,
    neighbors: impl FnMut(&N) -> I,
    is_goal: impl FnMut(&N) -> bool,
    viz: impl Into<Viz>,
) -> BfsResult<N>
where
    N: Clone + Eq + Hash + VizPos,
    I: IntoIterator<Item = N>,
{
    bfs_impl(start, neighbors, is_goal, &viz.into(), N::viz_pos)
}

/// Every node reachable from `start` with its distance.
pub fn bfs_all<N, I>(start: N, neighbors: impl FnMut(&N) -> I) -> BfsResult<N>
where
    N: Clone + Eq + Hash,
    I: IntoIterator<Item = N>,
{
    bfs(start, neighbors, |_| false)
}

fn bfs_impl<N, I>(
    start: N,
    mut neighbors: impl FnMut(&N) -> I,
    mut is_goal: impl FnMut(&N) -> bool,
    viz: &Viz,
    pos: impl Fn(&N) -> Option<Point>,
) -> BfsResult<N>
where
    N: Clone + Eq + Hash,
    I: IntoIterator<Item = N>,
{
    let mut dist: FastMap<N, usize> = FastMap::default();
    let mut parent: FastMap<N, N> = FastMap::default();
    dist.insert(start.clone(), 0);
    let mut goal = is_goal(&start).then(|| start.clone());
    let mut layer = vec![start];
    let on = viz.enabled();
    if on {
        viz.highlight(layer.iter().map(&pos), FRONTIER);
        viz.tick(|| "bfs depth 0".into());
    }
    let mut d = 0;
    while goal.is_none() && !layer.is_empty() {
        let mut next = vec![];
        'layer: for n in &layer {
            for m in neighbors(n) {
                if dist.contains_key(&m) {
                    continue;
                }
                dist.insert(m.clone(), d + 1);
                parent.insert(m.clone(), n.clone());
                if is_goal(&m) {
                    goal = Some(m.clone());
                    next.push(m);
                    break 'layer;
                }
                next.push(m);
            }
        }
        d += 1;
        if on {
            viz.clear(FRONTIER);
            viz.highlight(layer.iter().map(&pos), VISITED);
            viz.highlight(next.iter().map(&pos), FRONTIER);
            viz.tick(|| format!("bfs depth {d}"));
        }
        layer = next;
    }
    let path = goal.as_ref().map(|g| walk_back(&parent, g));
    if on {
        viz.finish(path.as_ref().map(|p| p.iter().map(&pos).collect()));
    }
    SearchResult { dist, goal, path, parent }
}

/// Depth-first preorder from `start` (neighbors visited in the order given).
pub fn dfs<N, I>(start: N, mut neighbors: impl FnMut(&N) -> I) -> Vec<N>
where
    N: Clone + Eq + Hash,
    I: IntoIterator<Item = N>,
{
    let mut seen: FastSet<N> = FastSet::default();
    let mut order = vec![];
    let mut stack = vec![start];
    while let Some(n) = stack.pop() {
        if !seen.insert(n.clone()) {
            continue;
        }
        let mut ns: Vec<N> = neighbors(&n).into_iter().filter(|m| !seen.contains(m)).collect();
        ns.reverse();
        stack.extend(ns);
        order.push(n);
    }
    order
}

/// Cost types usable by [`dijkstra`] / [`astar`]: any `Copy + Ord + Add + Default` (zero) number.
pub trait Cost: Copy + Ord + Add<Output = Self> + Default {}
impl<T: Copy + Ord + Add<Output = T> + Default> Cost for T {}

/// Dijkstra from `start` with non-negative edge costs; `neighbors` yields `(node, cost)`. The goal
/// test happens when a node is settled (popped). Pass `|_| false` to settle everything.
pub fn dijkstra<N, C, I>(
    start: N,
    neighbors: impl FnMut(&N) -> I,
    is_goal: impl FnMut(&N) -> bool,
) -> DijkstraResult<N, C>
where
    N: Clone + Eq + Hash,
    C: Cost,
    I: IntoIterator<Item = (N, C)>,
{
    dijkstra_impl(start, neighbors, is_goal, |_| C::default(), &Viz::off(), no_pos)
}

/// [`dijkstra`] that draws settled/frontier nodes (one frame per `every` pops, default 1).
pub fn dijkstra_viz<N, C, I>(
    start: N,
    neighbors: impl FnMut(&N) -> I,
    is_goal: impl FnMut(&N) -> bool,
    viz: impl Into<Viz>,
) -> DijkstraResult<N, C>
where
    N: Clone + Eq + Hash + VizPos,
    C: Cost,
    I: IntoIterator<Item = (N, C)>,
{
    dijkstra_impl(start, neighbors, is_goal, |_| C::default(), &viz.into(), N::viz_pos)
}

/// Result of [`astar`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AstarResult<N, C> {
    pub cost: C,
    pub path: Vec<N>,
}

/// A* with an admissible `heuristic`; `None` if no goal is reachable.
pub fn astar<N, C, I>(
    start: N,
    neighbors: impl FnMut(&N) -> I,
    heuristic: impl FnMut(&N) -> C,
    is_goal: impl FnMut(&N) -> bool,
) -> Option<AstarResult<N, C>>
where
    N: Clone + Eq + Hash,
    C: Cost,
    I: IntoIterator<Item = (N, C)>,
{
    let r = dijkstra_impl(start, neighbors, is_goal, heuristic, &Viz::off(), no_pos);
    Some(AstarResult { cost: r.goal_dist()?, path: r.path? })
}

/// [`astar`] that draws settled/frontier nodes.
pub fn astar_viz<N, C, I>(
    start: N,
    neighbors: impl FnMut(&N) -> I,
    heuristic: impl FnMut(&N) -> C,
    is_goal: impl FnMut(&N) -> bool,
    viz: impl Into<Viz>,
) -> Option<AstarResult<N, C>>
where
    N: Clone + Eq + Hash + VizPos,
    C: Cost,
    I: IntoIterator<Item = (N, C)>,
{
    let r = dijkstra_impl(start, neighbors, is_goal, heuristic, &viz.into(), N::viz_pos);
    Some(AstarResult { cost: r.goal_dist()?, path: r.path? })
}

/// Best-first search keyed by `g + h(n)` (h = 0 gives Dijkstra).
fn dijkstra_impl<N, C, I>(
    start: N,
    mut neighbors: impl FnMut(&N) -> I,
    mut is_goal: impl FnMut(&N) -> bool,
    mut h: impl FnMut(&N) -> C,
    viz: &Viz,
    pos: impl Fn(&N) -> Option<Point>,
) -> DijkstraResult<N, C>
where
    N: Clone + Eq + Hash,
    C: Cost,
    I: IntoIterator<Item = (N, C)>,
{
    let on = viz.enabled();
    let mut dist: FastMap<N, C> = FastMap::default();
    let mut parent: FastMap<N, N> = FastMap::default();
    // Lazy-deletion heap over (f, g, slot); `slots` holds the node of each push.
    let mut slots: Vec<Option<N>> = vec![];
    let mut heap: BinaryHeap<Reverse<(C, C, usize)>> = BinaryHeap::new();
    dist.insert(start.clone(), C::default());
    heap.push(Reverse((h(&start), C::default(), 0)));
    slots.push(Some(start));
    let mut goal = None;
    let mut pops = 0usize;
    while let Some(Reverse((_, g, slot))) = heap.pop() {
        let n = slots[slot].take().expect("each slot popped once");
        if dist.get(&n).is_some_and(|&best| g > best) {
            continue; // stale entry
        }
        if on {
            pops += 1;
            viz.highlight([pos(&n)], VISITED);
            viz.tick(|| format!("pop {pops}"));
        }
        if is_goal(&n) {
            goal = Some(n);
            break;
        }
        for (m, w) in neighbors(&n) {
            let ng = g + w;
            if dist.get(&m).is_none_or(|&old| ng < old) {
                dist.insert(m.clone(), ng);
                parent.insert(m.clone(), n.clone());
                if on {
                    viz.highlight([pos(&m)], FRONTIER);
                }
                heap.push(Reverse((ng + h(&m), ng, slots.len())));
                slots.push(Some(m));
            }
        }
    }
    let path = goal.as_ref().map(|g| walk_back(&parent, g));
    if on {
        viz.finish(path.as_ref().map(|p| p.iter().map(&pos).collect()));
    }
    SearchResult { dist, goal, path, parent }
}

/// 4-connected fill from `start` over cells equal to the start cell. Returns the cells in BFS
/// order (empty if `start` is outside the grid).
pub fn flood_fill<T: PartialEq>(grid: &Grid<T>, start: impl Pos) -> Vec<Point> {
    flood_impl(grid, start.point(), |a, b| a == b, &Viz::off())
}

/// [`flood_fill`] with a custom `same(start_cell, other_cell)` predicate.
pub fn flood_fill_by<T>(grid: &Grid<T>, start: impl Pos, same: impl Fn(&T, &T) -> bool) -> Vec<Point> {
    flood_impl(grid, start.point(), same, &Viz::off())
}

/// [`flood_fill`] that draws each BFS layer.
pub fn flood_fill_viz<T: PartialEq>(grid: &Grid<T>, start: impl Pos, viz: impl Into<Viz>) -> Vec<Point> {
    flood_impl(grid, start.point(), |a, b| a == b, &viz.into())
}

fn flood_impl<T>(grid: &Grid<T>, start: Point, same: impl Fn(&T, &T) -> bool, viz: &Viz) -> Vec<Point> {
    let Some(s) = grid.get(start) else { return vec![] };
    let mut seen = vec![false; grid.width() * grid.height()];
    let idx = |p: Point| p.y as usize * grid.width() + p.x as usize;
    seen[idx(start)] = true;
    let mut out = vec![start];
    let mut layer_start = 0;
    let on = viz.enabled();
    while layer_start < out.len() {
        let layer_end = out.len();
        for i in layer_start..layer_end {
            for q in grid.neighbors4(out[i]) {
                if !seen[idx(q)] && same(s, &grid[q]) {
                    seen[idx(q)] = true;
                    out.push(q);
                }
            }
        }
        if on {
            viz.clear(FRONTIER);
            viz.highlight(out[layer_start..layer_end].iter().map(|&p| Some(p)), VISITED);
            viz.highlight(out[layer_end..].iter().map(|&p| Some(p)), FRONTIER);
            viz.tick(|| format!("fill {}", out.len()));
        }
        layer_start = layer_end;
    }
    if on {
        viz.finish(None);
    }
    out
}

/// All 4-connected groups of equal cells, each in BFS order, groups ordered by their first cell
/// (row-major).
pub fn regions<T: PartialEq>(grid: &Grid<T>) -> Vec<Vec<Point>> {
    let mut seen = vec![false; grid.width() * grid.height()];
    let mut out = vec![];
    for p in grid.positions() {
        let i = p.y as usize * grid.width() + p.x as usize;
        if seen[i] {
            continue;
        }
        let r = flood_fill(grid, p);
        for q in &r {
            seen[q.y as usize * grid.width() + q.x as usize] = true;
        }
        out.push(r);
    }
    out
}

/// Kahn's topological sort with ties broken by the smallest node. Nodes that appear only in
/// `edges` are included. `None` if there is a cycle.
pub fn topo_sort<N: Ord + Clone>(nodes: &[N], edges: &[(N, N)]) -> Option<Vec<N>> {
    let mut indeg: BTreeMap<N, usize> = nodes.iter().map(|n| (n.clone(), 0)).collect();
    let mut adj: BTreeMap<N, Vec<N>> = BTreeMap::new();
    for (a, b) in edges {
        indeg.entry(a.clone()).or_insert(0);
        *indeg.entry(b.clone()).or_insert(0) += 1;
        adj.entry(a.clone()).or_default().push(b.clone());
    }
    let mut ready: BinaryHeap<Reverse<N>> =
        indeg.iter().filter(|(_, d)| **d == 0).map(|(n, _)| Reverse(n.clone())).collect();
    let mut out = Vec::with_capacity(indeg.len());
    while let Some(Reverse(n)) = ready.pop() {
        if let Some(next) = adj.get(&n) {
            for m in next {
                let d = indeg.get_mut(m).unwrap();
                *d -= 1;
                if *d == 0 {
                    ready.push(Reverse(m.clone()));
                }
            }
        }
        out.push(n);
    }
    (out.len() == indeg.len()).then_some(out)
}
