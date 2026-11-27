package kit

import (
	"cmp"
	"fmt"
)

// SearchResult is returned by BFS and Dijkstra.
type SearchResult[N comparable] struct {
	// Dist holds the distance of every node reached (settled nodes only for Dijkstra).
	// When a goal is given the search stops at the goal, so Dist may be partial.
	Dist map[N]int
	// Goal is the goal node reached (valid only when Found).
	Goal  N
	Found bool
	// Path runs from start to Goal, both included (nil when not Found).
	Path   []N
	parent map[N]N
	start  N
}

// PathTo reconstructs the path from the start to any reached node n (nil if n was not reached).
func (r SearchResult[N]) PathTo(n N) []N {
	if _, ok := r.Dist[n]; !ok {
		return nil
	}
	return buildPath(r.parent, r.start, n)
}

func buildPath[N comparable](parent map[N]N, start, end N) []N {
	path := []N{end}
	for end != start {
		end = parent[end]
		path = append(path, end)
	}
	for i, j := 0, len(path)-1; i < j; i, j = i+1, j-1 {
		path[i], path[j] = path[j], path[i]
	}
	return path
}

// BFS runs an unweighted breadth-first search from start. isGoal may be nil to explore
// everything reachable. Options: WithViz (one frame per BFS layer).
func BFS[N comparable](start N, neighbors func(N) []N, isGoal func(N) bool, opts ...SearchOption) SearchResult[N] {
	res, _ := bfsCore(start, neighbors, isGoal, false, opts)
	return res
}

// BFSOrder returns every node reachable from start in BFS order (start first).
func BFSOrder[N comparable](start N, neighbors func(N) []N, opts ...SearchOption) []N {
	_, order := bfsCore(start, neighbors, nil, true, opts)
	return order
}

func bfsCore[N comparable](start N, neighbors func(N) []N, isGoal func(N) bool, wantOrder bool, opts []SearchOption) (SearchResult[N], []N) {
	viz := newSearchViz(opts)
	res := SearchResult[N]{Dist: map[N]int{start: 0}, parent: map[N]N{}, start: start}
	var order []N
	layer := []N{start}
	viz.frontier(start)
	depth := 0
	for len(layer) > 0 {
		var next []N
		for _, n := range layer {
			if wantOrder {
				order = append(order, n)
			}
			if viz != nil {
				viz.visit(n)
			}
			if isGoal != nil && isGoal(n) {
				res.Goal, res.Found = n, true
				res.Path = buildPath(res.parent, start, n)
				finishPath(viz, res.Path)
				return res, order
			}
			for _, m := range neighbors(n) {
				if _, seen := res.Dist[m]; seen {
					continue
				}
				res.Dist[m] = depth + 1
				res.parent[m] = n
				next = append(next, m)
				if viz != nil {
					viz.frontier(m)
				}
			}
		}
		depth++
		layer = next
		if len(next) > 0 {
			viz.frame(fmt.Sprintf("bfs depth %d", depth))
		}
	}
	finishPath[N](viz, nil)
	return res, order
}

// DFS returns the nodes reachable from start in depth-first preorder, visiting neighbors in
// the order given (iterative, so deep graphs do not grow the call stack).
func DFS[N comparable](start N, neighbors func(N) []N) []N {
	seen := map[N]bool{}
	order := []N{}
	stack := []N{start}
	for len(stack) > 0 {
		n := stack[len(stack)-1]
		stack = stack[:len(stack)-1]
		if seen[n] {
			continue
		}
		seen[n] = true
		order = append(order, n)
		nb := neighbors(n)
		for i := len(nb) - 1; i >= 0; i-- {
			if !seen[nb[i]] {
				stack = append(stack, nb[i])
			}
		}
	}
	return order
}

// Edge is a weighted edge to To.
type Edge[N any] struct {
	To   N
	Cost int
}

// Dijkstra finds cheapest paths with non-negative costs. isGoal may be nil.
// Options: WithViz, VizEvery.
func Dijkstra[N comparable](start N, neighbors func(N) []Edge[N], isGoal func(N) bool, opts ...SearchOption) SearchResult[N] {
	viz := newSearchViz(opts)
	res := SearchResult[N]{Dist: map[N]int{}, parent: map[N]N{}, start: start}
	best := map[N]int{start: 0}
	var pq minHeap[N]
	pq.push(start, 0)
	viz.frontier(start)
	pops := 0
	for pq.len() > 0 {
		n, d := pq.pop()
		if _, done := res.Dist[n]; done {
			continue
		}
		res.Dist[n] = d
		if viz != nil {
			viz.visit(n)
		}
		if isGoal != nil && isGoal(n) {
			res.Goal, res.Found = n, true
			res.Path = buildPath(res.parent, start, n)
			finishPath(viz, res.Path)
			return res
		}
		for _, e := range neighbors(n) {
			nd := d + e.Cost
			if old, ok := best[e.To]; ok && old <= nd {
				continue
			}
			best[e.To] = nd
			res.parent[e.To] = n
			pq.push(e.To, nd)
			if viz != nil {
				viz.frontier(e.To)
			}
		}
		pops++
		if viz != nil && pops%viz.every == 0 {
			viz.frame(fmt.Sprintf("dijkstra pop %d (cost %d)", pops, d))
		}
	}
	finishPath[N](viz, nil)
	return res
}

// AStarResult is the cost and path (start to goal, inclusive) found by AStar.
type AStarResult[N comparable] struct {
	Cost int
	Path []N
}

// AStar finds a cheapest path to a goal using an admissible heuristic. ok is false when no goal
// is reachable. Options: WithViz, VizEvery.
func AStar[N comparable](start N, neighbors func(N) []Edge[N], heuristic func(N) int, isGoal func(N) bool, opts ...SearchOption) (res AStarResult[N], ok bool) {
	viz := newSearchViz(opts)
	g := map[N]int{start: 0}
	parent := map[N]N{}
	closed := map[N]bool{}
	var pq minHeap[N]
	pq.push(start, heuristic(start))
	viz.frontier(start)
	pops := 0
	for pq.len() > 0 {
		n, _ := pq.pop()
		if closed[n] {
			continue
		}
		closed[n] = true
		if viz != nil {
			viz.visit(n)
		}
		if isGoal(n) {
			path := buildPath(parent, start, n)
			finishPath(viz, path)
			return AStarResult[N]{Cost: g[n], Path: path}, true
		}
		for _, e := range neighbors(n) {
			ng := g[n] + e.Cost
			if old, seen := g[e.To]; seen && old <= ng {
				continue
			}
			g[e.To] = ng
			parent[e.To] = n
			pq.push(e.To, ng+heuristic(e.To))
			if viz != nil {
				viz.frontier(e.To)
			}
		}
		pops++
		if viz != nil && pops%viz.every == 0 {
			viz.frame(fmt.Sprintf("astar pop %d", pops))
		}
	}
	finishPath[N](viz, nil)
	return res, false
}

// FloodFill returns the 4-connected cells reachable from start (in BFS order, start first).
// same(from, to) decides whether the fill may step between two adjacent cells; nil means
// "cells equal to the start cell". Options: WithViz.
func FloodFill[T comparable](g *Grid[T], start Point, same func(from, to T) bool, opts ...SearchOption) []Point {
	sv, ok := g.At(start)
	if !ok {
		return []Point{}
	}
	if same == nil {
		same = func(_, to T) bool { return to == sv }
	}
	return BFSOrder(start, func(p Point) []Point {
		cur, _ := g.At(p)
		out := make([]Point, 0, 4)
		for _, q := range g.Neighbors4(p.X, p.Y) {
			if v, _ := g.At(q); same(cur, v) {
				out = append(out, q)
			}
		}
		return out
	}, opts...)
}

// Regions returns every 4-connected group of equal cells, ordered by each group's first cell
// in row-major order.
func Regions[T comparable](g *Grid[T]) [][]Point {
	seen := make([]bool, g.w*g.h)
	out := [][]Point{}
	for i := range g.cells {
		if seen[i] {
			continue
		}
		reg := FloodFill(g, Point{i % g.w, i / g.w}, nil)
		for _, p := range reg {
			seen[p.Y*g.w+p.X] = true
		}
		out = append(out, reg)
	}
	return out
}

// TopoSort orders nodes so that every edge [a, b] has a before b (Kahn's algorithm, ties broken
// by the smallest node first). Nodes that appear only in edges are included. ok is false when
// the graph has a cycle.
func TopoSort[N cmp.Ordered](nodes []N, edges [][2]N) ([]N, bool) {
	return TopoSortFunc(nodes, edges, func(a, b N) bool { return a < b })
}

// TopoSortFunc is TopoSort with an explicit ordering for tie-breaking.
func TopoSortFunc[N comparable](nodes []N, edges [][2]N, less func(a, b N) bool) ([]N, bool) {
	indeg := map[N]int{}
	adj := map[N][]N{}
	var all []N
	add := func(n N) {
		if _, ok := indeg[n]; !ok {
			indeg[n] = 0
			all = append(all, n)
		}
	}
	for _, n := range nodes {
		add(n)
	}
	for _, e := range edges {
		add(e[0])
		add(e[1])
		adj[e[0]] = append(adj[e[0]], e[1])
		indeg[e[1]]++
	}
	h := &funcHeap[N]{less: less}
	for _, n := range all {
		if indeg[n] == 0 {
			h.push(n)
		}
	}
	out := make([]N, 0, len(all))
	for len(h.items) > 0 {
		n := h.pop()
		out = append(out, n)
		for _, m := range adj[n] {
			indeg[m]--
			if indeg[m] == 0 {
				h.push(m)
			}
		}
	}
	if len(out) != len(all) {
		return nil, false
	}
	return out, true
}

// FindCycle iterates step from start until a state repeats. mu is the index of the first
// repeated state and lambda the cycle length.
func FindCycle[S comparable](start S, step func(S) S) (mu, lambda int) {
	_, mu, lambda = runCycle(start, step, -1)
	return mu, lambda
}

// NthState returns the state after n steps, skipping ahead with FindCycle.
func NthState[S comparable](start S, step func(S) S, n int) S {
	hist, mu, lambda := runCycle(start, step, n)
	if n < len(hist) {
		return hist[n]
	}
	return hist[mu+(n-mu)%lambda]
}

// runCycle records states until a repeat (or until index limit is reached when limit >= 0).
func runCycle[S comparable](start S, step func(S) S, limit int) (hist []S, mu, lambda int) {
	seen := map[S]int{}
	s := start
	for i := 0; ; i++ {
		if j, ok := seen[s]; ok {
			return hist, j, i - j
		}
		if limit >= 0 && i > limit {
			return hist, 0, 1
		}
		seen[s] = i
		hist = append(hist, s)
		s = step(s)
	}
}

// ---------------------------------------------------------------- heaps

type heapItem[N any] struct {
	n   N
	pri int
	seq int
}

// minHeap is a binary min-heap on (pri, seq); seq keeps ties FIFO and deterministic.
type minHeap[N any] struct {
	items []heapItem[N]
	seq   int
}

func (h *minHeap[N]) len() int { return len(h.items) }

func (h *minHeap[N]) lessAt(i, j int) bool {
	a, b := h.items[i], h.items[j]
	if a.pri != b.pri {
		return a.pri < b.pri
	}
	return a.seq < b.seq
}

func (h *minHeap[N]) push(n N, pri int) {
	h.items = append(h.items, heapItem[N]{n, pri, h.seq})
	h.seq++
	i := len(h.items) - 1
	for i > 0 {
		p := (i - 1) / 2
		if !h.lessAt(i, p) {
			break
		}
		h.items[i], h.items[p] = h.items[p], h.items[i]
		i = p
	}
}

func (h *minHeap[N]) pop() (N, int) {
	top := h.items[0]
	last := len(h.items) - 1
	h.items[0] = h.items[last]
	h.items = h.items[:last]
	i := 0
	for {
		l, r, m := 2*i+1, 2*i+2, i
		if l < last && h.lessAt(l, m) {
			m = l
		}
		if r < last && h.lessAt(r, m) {
			m = r
		}
		if m == i {
			break
		}
		h.items[i], h.items[m] = h.items[m], h.items[i]
		i = m
	}
	return top.n, top.pri
}

type funcHeap[N any] struct {
	items []N
	less  func(a, b N) bool
}

func (h *funcHeap[N]) push(n N) {
	h.items = append(h.items, n)
	i := len(h.items) - 1
	for i > 0 {
		p := (i - 1) / 2
		if !h.less(h.items[i], h.items[p]) {
			break
		}
		h.items[i], h.items[p] = h.items[p], h.items[i]
		i = p
	}
}

func (h *funcHeap[N]) pop() N {
	top := h.items[0]
	last := len(h.items) - 1
	h.items[0] = h.items[last]
	h.items = h.items[:last]
	i := 0
	for {
		l, r, m := 2*i+1, 2*i+2, i
		if l < last && h.less(h.items[l], h.items[m]) {
			m = l
		}
		if r < last && h.less(h.items[r], h.items[m]) {
			m = r
		}
		if m == i {
			break
		}
		h.items[i], h.items[m] = h.items[m], h.items[i]
		i = m
	}
	return top
}
