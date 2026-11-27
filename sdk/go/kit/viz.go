package kit

// SearchOption configures BFS, BFSOrder, Dijkstra, AStar and FloodFill.
type SearchOption func(*searchCfg)

type searchCfg struct {
	em    Emitter
	id    string
	every int
}

// Positioned is implemented by search states that carry a grid position (e.g. a struct of
// position + direction). WithViz highlights nodes that are a Point or implement Positioned.
type Positioned interface{ Pos() Point }

// WithViz visualizes a search on the grid view viewID (usually declared with Grid.Show):
// visited cells get the "visited" style, the open set "frontier", and the final path "path".
// It calls em.Frame once per BFS layer, or once every N pops for Dijkstra/AStar (see VizEvery).
// Below verbosity 2 it does nothing; the search costs one nil check per node.
func WithViz(em Emitter, viewID string) SearchOption {
	return func(c *searchCfg) { c.em, c.id = em, viewID }
}

// VizEvery sets how many pops Dijkstra/AStar perform between frames (default 1, minimum 1).
func VizEvery(n int) SearchOption {
	return func(c *searchCfg) { c.every = max(1, n) }
}

type searchViz struct {
	em       Emitter
	id       string
	every    int
	visited  []Point
	front    map[Point]bool
	frontNew bool
}

func newSearchViz(opts []SearchOption) *searchViz {
	cfg := searchCfg{every: 1}
	for _, o := range opts {
		o(&cfg)
	}
	if cfg.em == nil || cfg.em.Verbosity() < 2 {
		return nil
	}
	return &searchViz{em: cfg.em, id: cfg.id, every: cfg.every, front: map[Point]bool{}}
}

func posOf(n any) (Point, bool) {
	switch v := n.(type) {
	case Point:
		return v, true
	case Positioned:
		return v.Pos(), true
	}
	return Point{}, false
}

func (v *searchViz) frontier(n any) {
	if v == nil {
		return
	}
	if p, ok := posOf(n); ok && !v.front[p] {
		v.front[p] = true
		v.frontNew = true
	}
}

func (v *searchViz) visit(n any) {
	if v == nil {
		return
	}
	if p, ok := posOf(n); ok {
		v.visited = append(v.visited, p)
		if v.front[p] {
			delete(v.front, p)
			v.frontNew = true
		}
	}
}

func (v *searchViz) flushOps() []Obj {
	var ops []Obj
	if len(v.visited) > 0 {
		ops = append(ops, HighlightOp(v.visited, "visited"))
		v.visited = v.visited[:0]
	}
	if v.frontNew {
		ops = append(ops, ClearHighlightOp("frontier"))
		if len(v.front) > 0 {
			cells := make([]Point, 0, len(v.front))
			for p := range v.front {
				cells = append(cells, p)
			}
			SortPoints(cells)
			ops = append(ops, HighlightOp(cells, "frontier"))
		}
		v.frontNew = false
	}
	return ops
}

func (v *searchViz) frame(label string) {
	if v == nil {
		return
	}
	if ops := v.flushOps(); len(ops) > 0 {
		v.em.PatchView(v.id, ops...)
	}
	v.em.Frame(label)
}

// finish flushes pending highlights and, when path is non-nil, highlights it.
func finishPath[N any](v *searchViz, path []N) {
	if v == nil {
		return
	}
	if path != nil {
		// The search is over: drop the open set so flushOps clears the frontier style once.
		for p := range v.front {
			delete(v.front, p)
		}
		v.frontNew = true
	}
	ops := v.flushOps()
	if path != nil {
		cells := make([]Point, 0, len(path))
		for _, n := range path {
			if p, ok := posOf(n); ok {
				cells = append(cells, p)
			}
		}
		ops = append(ops, HighlightOp(cells, "path"))
	}
	if len(ops) > 0 {
		v.em.PatchView(v.id, ops...)
		label := "done"
		if path != nil {
			label = "path"
		}
		v.em.Frame(label)
	}
}
