"""Graph searches (KIT.md section 3): bfs, dfs, dijkstra, astar, flood_fill, regions, topo_sort.

The searches are generic over the node type (anything hashable) and take a ``neighbors(node)``
callback. ``bfs``, ``dijkstra``, ``astar`` and ``flood_fill`` accept ``viz=(ctx, "view")`` or a
:class:`~adv.kit.viz.Viz` to draw ``frontier``/``visited``/``path`` on a grid view.
"""

from __future__ import annotations

import heapq
from itertools import count
from typing import Callable, Dict, Hashable, Iterable, List, NamedTuple, Optional

from .geom import Point
from .viz import Viz

__all__ = ["SearchResult", "AStarResult", "bfs", "dfs", "dijkstra", "astar", "flood_fill",
           "regions", "topo_sort"]

_tnew = tuple.__new__


class SearchResult:
    """Result of :func:`bfs` / :func:`dijkstra`.

    * ``dist``: node -> distance for every node reached (settled nodes, plus tentative distances of
      the open set when the search stopped at a goal).
    * ``prev``: node -> predecessor (None for the start), for :meth:`path_to`.
    * ``goal``: the goal node found, or None. ``path``: start..goal (both included), or None.
    """

    __slots__ = ("dist", "prev", "goal", "path")

    def __init__(self, dist, prev, goal, path):
        self.dist: Dict = dist
        self.prev: Dict = prev
        self.goal = goal
        self.path: Optional[list] = path

    @property
    def goal_dist(self):
        """The distance to the goal, or None."""
        return None if self.goal is None else self.dist[self.goal]

    def path_to(self, node) -> Optional[list]:
        """The path start..``node``, or None if ``node`` was not reached."""
        return _path(self.prev, node) if node in self.prev else None

    def __repr__(self):
        return f"SearchResult(reached={len(self.dist)}, goal={self.goal!r}, dist={self.goal_dist!r})"


class AStarResult(NamedTuple):
    cost: float
    path: list


def _path(prev, goal):
    out = []
    n = goal
    while n is not None:
        out.append(n)
        n = prev[n]
    out.reverse()
    return out


def _goal_fn(is_goal):
    if is_goal is None:
        return None
    if callable(is_goal):
        return is_goal
    target = is_goal
    return lambda n: n == target


def bfs(start, neighbors: Callable[[Hashable], Iterable], is_goal=None, viz=None) -> SearchResult:
    """Unweighted breadth-first search from ``start``.

    ``is_goal`` is a predicate or a target node; without it every reachable node is visited.
    With ``viz`` one frame is emitted per BFS layer (or per ``every`` layers).
    """
    v = Viz.make(viz)
    goal_fn = _goal_fn(is_goal)
    dist = {start: 0}
    prev = {start: None}
    layer = [start]
    d = 0
    goal = None
    if v is not None:
        v.highlight(layer, "frontier")
        v.tick("bfs depth 0")
    while layer:
        nxt = []
        d1 = d + 1
        for n in layer:
            if goal_fn is not None and goal_fn(n):
                goal = n
                break
            for m in neighbors(n):
                if m not in dist:
                    dist[m] = d1
                    prev[m] = n
                    nxt.append(m)
        if goal is not None:
            break
        d = d1
        if v is not None:
            v.clear("frontier")
            v.highlight(layer, "visited")
            v.highlight(nxt, "frontier")
            v.tick(f"bfs depth {d}")
        layer = nxt
    path = _path(prev, goal) if goal is not None else None
    if v is not None:
        v.finish(path)
    return SearchResult(dist, prev, goal, path)


def dfs(start, neighbors: Callable[[Hashable], Iterable]) -> list:
    """Depth-first preorder from ``start`` (neighbors visited in the order given). Iterative."""
    seen = set()
    order = []
    stack = [start]
    while stack:
        n = stack.pop()
        if n in seen:
            continue
        seen.add(n)
        order.append(n)
        nb = [m for m in neighbors(n) if m not in seen]
        nb.reverse()
        stack.extend(nb)
    return order


def _best_first(start, neighbors, goal_fn, heuristic, v):
    dist = {start: 0}
    prev = {start: None}
    c = count()
    heap = [(heuristic(start) if heuristic else 0, 0, 0, start)]
    goal = None
    pops = 0
    pop, push = heapq.heappop, heapq.heappush
    while heap:
        _, _, g, n = pop(heap)
        if g > dist[n]:
            continue
        if v is not None:
            pops += 1
            v.highlight((n,), "visited")
            v.tick(lambda: f"pop {pops}")
        if goal_fn is not None and goal_fn(n):
            goal = n
            break
        for m, w in neighbors(n):
            nd = g + w
            od = dist.get(m)
            if od is None or nd < od:
                dist[m] = nd
                prev[m] = n
                push(heap, (nd + heuristic(m) if heuristic else nd, next(c), nd, m))
                if v is not None:
                    v.highlight((m,), "frontier")
    path = _path(prev, goal) if goal is not None else None
    if v is not None:
        v.finish(path)
    return SearchResult(dist, prev, goal, path)


def dijkstra(start, neighbors: Callable[[Hashable], Iterable], is_goal=None, viz=None) -> SearchResult:
    """Dijkstra from ``start``; ``neighbors(n)`` yields ``(node, cost)`` with cost >= 0.

    With ``viz``, popped nodes are drawn ``visited`` and queued ones ``frontier``, one frame per
    ``every`` pops (``Viz(ctx, "map", every=100)``).
    """
    return _best_first(start, neighbors, _goal_fn(is_goal), None, Viz.make(viz))


def astar(start, neighbors, heuristic: Callable, is_goal, viz=None) -> Optional[AStarResult]:
    """A* search; ``heuristic`` must be admissible. Returns ``(cost, path)`` or None."""
    r = _best_first(start, neighbors, _goal_fn(is_goal), heuristic, Viz.make(viz))
    if r.goal is None:
        return None
    return AStarResult(r.dist[r.goal], r.path)


def flood_fill(grid, start, same: Optional[Callable] = None, viz=None) -> List[Point]:
    """4-connected cells reachable from ``start`` through cells ``same(start_value, value)``
    (default: equal to the start cell), in BFS order."""
    v = Viz.make(viz)
    sx, sy = start
    if not grid.in_bounds(sx, sy):
        return []
    cells = grid.cells
    w, h = grid.width, grid.height
    sv = cells[sy][sx]
    ok = (lambda val: val == sv) if same is None else (lambda val: same(sv, val))
    p0 = _tnew(Point, (sx, sy))
    seen = {p0}
    out = [p0]
    i = 0
    layer_start = 0
    while i < len(out):
        layer_end = len(out)
        while i < layer_end:
            x, y = out[i]
            i += 1
            for nx, ny in ((x, y - 1), (x + 1, y), (x, y + 1), (x - 1, y)):
                if 0 <= nx < w and 0 <= ny < h:
                    q = _tnew(Point, (nx, ny))
                    if q not in seen and ok(cells[ny][nx]):
                        seen.add(q)
                        out.append(q)
        if v is not None:
            v.clear("frontier")
            v.highlight(out[layer_start:layer_end], "visited")
            v.highlight(out[layer_end:], "frontier")
            v.tick(lambda: f"fill {len(out)}")
        layer_start = layer_end
    if v is not None:
        v.finish(None)
    return out


def regions(grid) -> List[List[Point]]:
    """All 4-connected groups of equal cells, ordered by their first cell (row-major)."""
    w, h = grid.width, grid.height
    cells = grid.cells
    seen = [[False] * w for _ in range(h)]
    out = []
    for y0 in range(h):
        for x0 in range(w):
            if seen[y0][x0]:
                continue
            v = cells[y0][x0]
            seen[y0][x0] = True
            reg = [_tnew(Point, (x0, y0))]
            i = 0
            while i < len(reg):
                x, y = reg[i]
                i += 1
                for nx, ny in ((x, y - 1), (x + 1, y), (x, y + 1), (x - 1, y)):
                    if 0 <= nx < w and 0 <= ny < h and not seen[ny][nx] and cells[ny][nx] == v:
                        seen[ny][nx] = True
                        reg.append(_tnew(Point, (nx, ny)))
            out.append(reg)
    return out


def topo_sort(nodes: Iterable, edges: Iterable) -> Optional[list]:
    """Kahn's algorithm; an edge ``(a, b)`` puts ``a`` before ``b``. Ties go to the smallest node.
    Nodes that appear only in ``edges`` are included. None if there is a cycle."""
    indeg = {n: 0 for n in nodes}
    adj = {}
    for a, b in edges:
        indeg.setdefault(a, 0)
        indeg[b] = indeg.get(b, 0) + 1
        adj.setdefault(a, []).append(b)
    ready = [n for n, d in indeg.items() if d == 0]
    heapq.heapify(ready)
    out = []
    while ready:
        n = heapq.heappop(ready)
        out.append(n)
        for m in adj.get(n, ()):
            indeg[m] -= 1
            if indeg[m] == 0:
                heapq.heappush(ready, m)
    return out if len(out) == len(indeg) else None
