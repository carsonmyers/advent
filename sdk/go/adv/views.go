package adv

import (
	"adv.local/sdk/kit"
)

// ViewOpt configures a view declaration (title and props).
type ViewOpt func(*viewCfg)

type viewCfg struct {
	title string
	props kit.Obj
}

// Title sets the view's title.
func Title(t string) ViewOpt { return func(c *viewCfg) { c.title = t } }

// Prop sets one props key (replacing an earlier value).
func Prop(key string, v any) ViewOpt {
	return func(c *viewCfg) {
		for i := 0; i+1 < len(c.props); i += 2 {
			if c.props[i] == key {
				c.props[i+1] = v
				return
			}
		}
		c.props = append(c.props, key, v)
	}
}

// Palette maps grid cell values to styles or #rrggbb colors (grid).
func Palette(p map[string]string) ViewOpt { return Prop("palette", p) }

// Rulers shows row/column rulers (grid).
func Rulers() ViewOpt { return Prop("rulers", true) }

// CellWidth sets the display width per cell in characters (grid, TUI).
func CellWidth(n int) ViewOpt { return Prop("cell_width", n) }

// Directed draws graph edges as arrows (graph).
func Directed() ViewOpt { return Prop("directed", true) }

// Sorted keeps map keys sorted instead of insertion order (map).
func Sorted() ViewOpt { return Prop("sorted", true) }

// Radix sets the display radix, 10 or 16 (memory).
func Radix(n int) ViewOpt { return Prop("radix", n) }

// RowWidth sets the number of cells per display row (memory).
func RowWidth(n int) ViewOpt { return Prop("width", n) }

func applyOpts(opts []ViewOpt) viewCfg {
	var cfg viewCfg
	for _, o := range opts {
		o(&cfg)
	}
	return cfg
}

// handle is embedded in every view handle. v is nil below verbosity 2, which makes every
// method a cheap no-op.
type handle struct {
	c *Ctx
	v *view
}

func (h *handle) declare(c *Ctx, id, kind string, opts []ViewOpt, snapshot func() any) {
	h.c = c
	cfg := applyOpts(opts)
	var props any
	if cfg.props != nil {
		props = cfg.props
	}
	h.v = c.declare(id, kind, cfg.title, props, snapshot)
}

// ID is the view id ("" below verbosity 2).
func (h *handle) ID() string {
	if h.v == nil {
		return ""
	}
	return h.v.id
}

// Enabled reports whether the view is live (verbosity ≥ 2). Use it to skip building
// expensive arguments.
func (h *handle) Enabled() bool { return h.v != nil }

// send emits op (verbosity 3) or applies it to the shadow state and marks the view dirty
// (verbosity 2). apply updates the shadow; it runs under the ctx lock.
func (h *handle) send(op kit.Obj, apply func()) {
	c := h.c
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.verb >= 3 {
		c.writePatch(h.v.id, []kit.Obj{op})
		return
	}
	if !h.v.decor.apply(op) && apply != nil {
		apply()
	}
	h.v.dirty = true
}

// resnapshot replaces the shadow (via set) and sends a snapshot now (verbosity 3) or at the
// next frame (verbosity 2). A snapshot clears decorations.
func (h *handle) resnapshot(set func()) {
	c := h.c
	c.mu.Lock()
	defer c.mu.Unlock()
	set()
	h.v.decor.reset()
	if c.verb >= 3 {
		if data := h.v.snapshot(); data != nil {
			c.write(kit.Obj{"$adv", "snapshot", "id", h.v.id, "data", data})
		}
		return
	}
	h.v.dirty = true
}

func clearHL(style []string) kit.Obj { return kit.ClearHighlightOp(style...) }

func nonNil[T any](s []T) []T {
	if s == nil {
		return []T{}
	}
	return s
}

// ---------------------------------------------------------------- text

// TextView is a "text" view.
type TextView struct {
	handle
	text string
}

// Text declares a text view.
func (c *Ctx) Text(id, text string, opts ...ViewOpt) *TextView {
	t := &TextView{}
	t.c = c
	if c.verb < 2 {
		return t
	}
	t.text = text
	t.declare(c, id, "text", opts, func() any { return kit.Obj{"text", t.text} })
	return t
}

// Set replaces the text.
func (t *TextView) Set(text string) {
	if t.v != nil {
		t.send(kit.Obj{"op", "set", "text", text}, func() { t.text = text })
	}
}

// Append appends to the text.
func (t *TextView) Append(text string) {
	if t.v != nil {
		t.send(kit.Obj{"op", "append", "text", text}, func() { t.text += text })
	}
}

// ---------------------------------------------------------------- grid

// GridView is a "grid" view of string cells. For a kit.Grid, prefer grid.Show(ctx, id).
type GridView struct {
	handle
	cells [][]string
}

// Cell is an [x, y, v] triple for GridView.SetMany.
type Cell struct {
	X, Y int
	V    string
}

func rowsToCells(rows []string) [][]string {
	out := make([][]string, len(rows))
	for i, r := range rows {
		row := make([]string, 0, len(r))
		for _, ch := range r {
			row = append(row, string(ch))
		}
		out[i] = row
	}
	return out
}

// Grid declares a grid view from rows (one character per cell).
func (c *Ctx) Grid(id string, rows []string, opts ...ViewOpt) *GridView {
	g := &GridView{}
	g.c = c
	if c.verb < 2 {
		return g
	}
	return g.init(id, rowsToCells(rows), opts)
}

// GridCells declares a grid view whose cells are arbitrary short strings (row-major).
func (c *Ctx) GridCells(id string, cells [][]string, opts ...ViewOpt) *GridView {
	g := &GridView{}
	g.c = c
	if c.verb < 2 {
		return g
	}
	cp := make([][]string, len(cells))
	for i, r := range cells {
		cp[i] = append([]string(nil), r...)
	}
	return g.init(id, cp, opts)
}

func (g *GridView) init(id string, cells [][]string, opts []ViewOpt) *GridView {
	g.cells = cells
	g.declare(g.c, id, "grid", opts, func() any { return kit.GridSnapshot(g.cells) })
	return g
}

func (g *GridView) setCell(x, y int, v string) {
	if y >= 0 && y < len(g.cells) && x >= 0 && x < len(g.cells[y]) {
		g.cells[y][x] = v
	}
}

// Set sets one cell.
func (g *GridView) Set(x, y int, v string) {
	if g.v != nil {
		g.send(kit.Obj{"op", "set", "x", x, "y", y, "v", v}, func() { g.setCell(x, y, v) })
	}
}

// SetMany sets several cells in one op.
func (g *GridView) SetMany(cells []Cell) {
	if g.v == nil {
		return
	}
	triples := make([][3]any, len(cells))
	for i, c := range cells {
		triples[i] = [3]any{c.X, c.Y, c.V}
	}
	g.send(kit.Obj{"op", "set_many", "cells", triples}, func() {
		for _, c := range cells {
			g.setCell(c.X, c.Y, c.V)
		}
	})
}

// Fill sets every cell.
func (g *GridView) Fill(v string) {
	if g.v != nil {
		g.send(kit.Obj{"op", "fill", "v", v}, func() {
			for _, r := range g.cells {
				for x := range r {
					r[x] = v
				}
			}
		})
	}
}

// Resize changes the dimensions, keeping existing cells at the top-left; new cells get fill
// (renderer default when fill is omitted; the shadow uses " ").
func (g *GridView) Resize(width, height int, fill ...string) {
	if g.v == nil {
		return
	}
	op := kit.Obj{"op", "resize", "width", width, "height", height}
	f := " "
	if len(fill) > 0 {
		f = fill[0]
		op = append(op, "fill", f)
	}
	g.send(op, func() {
		out := make([][]string, height)
		for y := range out {
			row := make([]string, width)
			for x := range row {
				row[x] = f
				if y < len(g.cells) && x < len(g.cells[y]) {
					row[x] = g.cells[y][x]
				}
			}
			out[y] = row
		}
		g.cells = out
	})
}

// Highlight highlights cells with a style (sticky until cleared).
func (g *GridView) Highlight(cells []kit.Point, style string) {
	if g.v != nil {
		g.send(kit.HighlightOp(cells, style), nil)
	}
}

// ClearHighlight clears one style, or all highlights when style is omitted.
func (g *GridView) ClearHighlight(style ...string) {
	if g.v != nil {
		g.send(clearHL(style), nil)
	}
}

// Marker draws a text label at a cell, with an optional style.
func (g *GridView) Marker(x, y int, label string, style ...string) {
	if g.v == nil {
		return
	}
	op := kit.Obj{"op", "marker", "x", x, "y", y, "label", label}
	if len(style) > 0 {
		op = append(op, "style", style[0])
	}
	g.send(op, nil)
}

// ClearMarkers removes all markers.
func (g *GridView) ClearMarkers() {
	if g.v != nil {
		g.send(kit.Obj{"op", "clear_markers"}, nil)
	}
}

// Snapshot replaces the whole grid with rows.
func (g *GridView) Snapshot(rows []string) {
	if g.v != nil {
		cells := rowsToCells(rows)
		g.resnapshot(func() { g.cells = cells })
	}
}

// SnapshotCells replaces the whole grid with string cells.
func (g *GridView) SnapshotCells(cells [][]string) {
	if g.v == nil {
		return
	}
	cp := make([][]string, len(cells))
	for i, r := range cells {
		cp[i] = append([]string(nil), r...)
	}
	g.resnapshot(func() { g.cells = cp })
}

// ---------------------------------------------------------------- array

// ArrayView is an "array" view of JSON values.
type ArrayView struct {
	handle
	items []any
}

// Array declares an array view.
func (c *Ctx) Array(id string, items []any, opts ...ViewOpt) *ArrayView {
	a := &ArrayView{}
	a.c = c
	if c.verb < 2 {
		return a
	}
	a.items = append([]any{}, items...)
	a.declare(c, id, "array", opts, func() any { return kit.Obj{"items", nonNil(a.items)} })
	return a
}

// ArrayOf converts a typed slice for Ctx.Array.
func ArrayOf[T any](xs []T) []any {
	out := make([]any, len(xs))
	for i, x := range xs {
		out[i] = x
	}
	return out
}

// Set sets item i.
func (a *ArrayView) Set(i int, v any) {
	if a.v != nil {
		a.send(kit.Obj{"op", "set", "i", i, "v", v}, func() {
			if i >= 0 && i < len(a.items) {
				a.items[i] = v
			}
		})
	}
}

// Push appends an item.
func (a *ArrayView) Push(v any) {
	if a.v != nil {
		a.send(kit.Obj{"op", "push", "v", v}, func() { a.items = append(a.items, v) })
	}
}

// Pop removes the last item.
func (a *ArrayView) Pop() {
	if a.v != nil {
		a.send(kit.Obj{"op", "pop"}, func() {
			if len(a.items) > 0 {
				a.items = a.items[:len(a.items)-1]
			}
		})
	}
}

// Insert inserts v at index i.
func (a *ArrayView) Insert(i int, v any) {
	if a.v != nil {
		a.send(kit.Obj{"op", "insert", "i", i, "v", v}, func() {
			if i >= 0 && i <= len(a.items) {
				a.items = append(a.items[:i], append([]any{v}, a.items[i:]...)...)
			}
		})
	}
}

// Remove deletes item i.
func (a *ArrayView) Remove(i int) {
	if a.v != nil {
		a.send(kit.Obj{"op", "remove", "i", i}, func() {
			if i >= 0 && i < len(a.items) {
				a.items = append(a.items[:i], a.items[i+1:]...)
			}
		})
	}
}

// Swap swaps items i and j.
func (a *ArrayView) Swap(i, j int) {
	if a.v != nil {
		a.send(kit.Obj{"op", "swap", "i", i, "j", j}, func() {
			if i >= 0 && j >= 0 && i < len(a.items) && j < len(a.items) {
				a.items[i], a.items[j] = a.items[j], a.items[i]
			}
		})
	}
}

// Pointer places a named index pointer (e.g. "lo", "hi").
func (a *ArrayView) Pointer(name string, i int) {
	if a.v != nil {
		a.send(kit.Obj{"op", "pointer", "name", name, "i", i}, nil)
	}
}

// ClearPointer removes a named pointer.
func (a *ArrayView) ClearPointer(name string) {
	if a.v != nil {
		a.send(kit.Obj{"op", "pointer", "name", name, "i", nil}, nil)
	}
}

// Highlight highlights indices with a style.
func (a *ArrayView) Highlight(indices []int, style string) {
	if a.v != nil {
		a.send(kit.Obj{"op", "highlight", "indices", nonNil(indices), "style", style}, nil)
	}
}

// ClearHighlight clears one style, or all.
func (a *ArrayView) ClearHighlight(style ...string) {
	if a.v != nil {
		a.send(clearHL(style), nil)
	}
}

// Snapshot replaces all items.
func (a *ArrayView) Snapshot(items []any) {
	if a.v != nil {
		cp := append([]any{}, items...)
		a.resnapshot(func() { a.items = cp })
	}
}

// ---------------------------------------------------------------- map

// MapView is a "map" view: ordered string keys to JSON values (also good for registers).
type MapView struct {
	handle
	keys []string
	vals map[string]any
}

// Entry is one key/value pair of a MapView.
type Entry struct {
	K string
	V any
}

// Map declares a map view.
func (c *Ctx) Map(id string, entries []Entry, opts ...ViewOpt) *MapView {
	m := &MapView{}
	m.c = c
	if c.verb < 2 {
		return m
	}
	m.load(entries)
	m.declare(c, id, "map", opts, m.data)
	return m
}

func (m *MapView) load(entries []Entry) {
	m.keys, m.vals = nil, map[string]any{}
	for _, e := range entries {
		m.set(e.K, e.V)
	}
}

func (m *MapView) set(k string, v any) {
	if _, ok := m.vals[k]; !ok {
		m.keys = append(m.keys, k)
	}
	m.vals[k] = v
}

func (m *MapView) data() any {
	entries := make([][2]any, len(m.keys))
	for i, k := range m.keys {
		entries[i] = [2]any{k, m.vals[k]}
	}
	return kit.Obj{"entries", entries}
}

// Set sets key k.
func (m *MapView) Set(k string, v any) {
	if m.v != nil {
		m.send(kit.Obj{"op", "set", "k", k, "v", v}, func() { m.set(k, v) })
	}
}

// Del deletes key k.
func (m *MapView) Del(k string) {
	if m.v != nil {
		m.send(kit.Obj{"op", "del", "k", k}, func() {
			if _, ok := m.vals[k]; ok {
				delete(m.vals, k)
				for i, x := range m.keys {
					if x == k {
						m.keys = append(m.keys[:i], m.keys[i+1:]...)
						break
					}
				}
			}
		})
	}
}

// Clear removes every entry.
func (m *MapView) Clear() {
	if m.v != nil {
		m.send(kit.Obj{"op", "clear"}, func() { m.load(nil) })
	}
}

// Highlight highlights keys with a style.
func (m *MapView) Highlight(keys []string, style string) {
	if m.v != nil {
		m.send(kit.Obj{"op", "highlight", "keys", nonNil(keys), "style", style}, nil)
	}
}

// ClearHighlight clears one style, or all.
func (m *MapView) ClearHighlight(style ...string) {
	if m.v != nil {
		m.send(clearHL(style), nil)
	}
}

// Snapshot replaces all entries.
func (m *MapView) Snapshot(entries []Entry) {
	if m.v != nil {
		cp := append([]Entry(nil), entries...)
		m.resnapshot(func() { m.load(cp) })
	}
}

// ---------------------------------------------------------------- tree

// TreeNode is a tree view node; Parent "" means a root.
type TreeNode struct {
	ID, Label, Parent string
}

func (n TreeNode) obj() kit.Obj {
	o := kit.Obj{"id", n.ID, "label", n.Label}
	if n.Parent != "" {
		o = append(o, "parent", n.Parent)
	}
	return o
}

// TreeView is a "tree" view.
type TreeView struct {
	handle
	nodes []TreeNode
}

// Tree declares a tree view.
func (c *Ctx) Tree(id string, nodes []TreeNode, opts ...ViewOpt) *TreeView {
	t := &TreeView{}
	t.c = c
	if c.verb < 2 {
		return t
	}
	t.nodes = append([]TreeNode(nil), nodes...)
	t.declare(c, id, "tree", opts, func() any {
		ns := make([]kit.Obj, len(t.nodes))
		for i, n := range t.nodes {
			ns[i] = n.obj()
		}
		return kit.Obj{"nodes", ns}
	})
	return t
}

// AddNode adds a node under parent ("" for a root).
func (t *TreeView) AddNode(id, label, parent string) {
	if t.v == nil {
		return
	}
	n := TreeNode{ID: id, Label: label, Parent: parent}
	op := append(kit.Obj{"op", "add_node"}, n.obj()...)
	t.send(op, func() { t.nodes = append(t.nodes, n) })
}

// SetLabel relabels a node.
func (t *TreeView) SetLabel(id, label string) {
	if t.v != nil {
		t.send(kit.Obj{"op", "set_label", "id", id, "label", label}, func() {
			for i := range t.nodes {
				if t.nodes[i].ID == id {
					t.nodes[i].Label = label
				}
			}
		})
	}
}

// Remove removes a node and its subtree.
func (t *TreeView) Remove(id string) {
	if t.v == nil {
		return
	}
	t.send(kit.Obj{"op", "remove", "id", id}, func() {
		gone := map[string]bool{id: true}
		for changed := true; changed; {
			changed = false
			for _, n := range t.nodes {
				if !gone[n.ID] && gone[n.Parent] {
					gone[n.ID], changed = true, true
				}
			}
		}
		kept := t.nodes[:0]
		for _, n := range t.nodes {
			if !gone[n.ID] {
				kept = append(kept, n)
			}
		}
		t.nodes = kept
	})
}

// Highlight highlights node ids with a style.
func (t *TreeView) Highlight(ids []string, style string) {
	if t.v != nil {
		t.send(kit.Obj{"op", "highlight", "ids", nonNil(ids), "style", style}, nil)
	}
}

// ClearHighlight clears one style, or all.
func (t *TreeView) ClearHighlight(style ...string) {
	if t.v != nil {
		t.send(clearHL(style), nil)
	}
}

// Snapshot replaces all nodes.
func (t *TreeView) Snapshot(nodes []TreeNode) {
	if t.v != nil {
		cp := append([]TreeNode(nil), nodes...)
		t.resnapshot(func() { t.nodes = cp })
	}
}

// ---------------------------------------------------------------- graph

// GraphNode is a graph node. Label "" is omitted; X/Y are an optional fixed position.
type GraphNode struct {
	ID, Label string
	X, Y      *float64
}

// NodeAt returns a node with a fixed position.
func NodeAt(id, label string, x, y float64) GraphNode {
	return GraphNode{ID: id, Label: label, X: &x, Y: &y}
}

func (n GraphNode) obj() kit.Obj {
	o := kit.Obj{"id", n.ID}
	if n.Label != "" {
		o = append(o, "label", n.Label)
	}
	if n.X != nil {
		o = append(o, "x", *n.X)
	}
	if n.Y != nil {
		o = append(o, "y", *n.Y)
	}
	return o
}

// GraphEdge is a graph edge; Label "" is omitted.
type GraphEdge struct {
	From, To, Label string
}

func (e GraphEdge) obj() kit.Obj {
	o := kit.Obj{"from", e.From, "to", e.To}
	if e.Label != "" {
		o = append(o, "label", e.Label)
	}
	return o
}

// GraphView is a "graph" view.
type GraphView struct {
	handle
	nodes []GraphNode
	edges []GraphEdge
}

// Graph declares a graph view (add Directed() for arrows).
func (c *Ctx) Graph(id string, nodes []GraphNode, edges []GraphEdge, opts ...ViewOpt) *GraphView {
	g := &GraphView{}
	g.c = c
	if c.verb < 2 {
		return g
	}
	g.nodes = append([]GraphNode(nil), nodes...)
	g.edges = append([]GraphEdge(nil), edges...)
	g.declare(c, id, "graph", opts, g.data)
	return g
}

func (g *GraphView) data() any {
	ns := make([]kit.Obj, len(g.nodes))
	for i, n := range g.nodes {
		ns[i] = n.obj()
	}
	es := make([]kit.Obj, len(g.edges))
	for i, e := range g.edges {
		es[i] = e.obj()
	}
	return kit.Obj{"nodes", ns, "edges", es}
}

// AddNode adds a node.
func (g *GraphView) AddNode(n GraphNode) {
	if g.v != nil {
		g.send(kit.Obj{"op", "add_node", "node", n.obj()}, func() { g.nodes = append(g.nodes, n) })
	}
}

// AddEdge adds an edge.
func (g *GraphView) AddEdge(e GraphEdge) {
	if g.v != nil {
		g.send(kit.Obj{"op", "add_edge", "edge", e.obj()}, func() { g.edges = append(g.edges, e) })
	}
}

// RemoveNode removes a node and its incident edges.
func (g *GraphView) RemoveNode(id string) {
	if g.v == nil {
		return
	}
	g.send(kit.Obj{"op", "remove_node", "id", id}, func() {
		ns := g.nodes[:0]
		for _, n := range g.nodes {
			if n.ID != id {
				ns = append(ns, n)
			}
		}
		g.nodes = ns
		es := g.edges[:0]
		for _, e := range g.edges {
			if e.From != id && e.To != id {
				es = append(es, e)
			}
		}
		g.edges = es
	})
}

// RemoveEdge removes the edges from → to.
func (g *GraphView) RemoveEdge(from, to string) {
	if g.v == nil {
		return
	}
	g.send(kit.Obj{"op", "remove_edge", "from", from, "to", to}, func() {
		es := g.edges[:0]
		for _, e := range g.edges {
			if e.From != from || e.To != to {
				es = append(es, e)
			}
		}
		g.edges = es
	})
}

// SetLabel relabels a node.
func (g *GraphView) SetLabel(id, label string) {
	if g.v != nil {
		g.send(kit.Obj{"op", "set_label", "id", id, "label", label}, func() {
			for i := range g.nodes {
				if g.nodes[i].ID == id {
					g.nodes[i].Label = label
				}
			}
		})
	}
}

// Highlight highlights nodes and [from, to] edges with a style.
func (g *GraphView) Highlight(nodes []string, edges [][2]string, style string) {
	if g.v != nil {
		g.send(kit.Obj{"op", "highlight", "nodes", nonNil(nodes), "edges", nonNil(edges), "style", style}, nil)
	}
}

// ClearHighlight clears one style, or all.
func (g *GraphView) ClearHighlight(style ...string) {
	if g.v != nil {
		g.send(clearHL(style), nil)
	}
}

// Snapshot replaces all nodes and edges.
func (g *GraphView) Snapshot(nodes []GraphNode, edges []GraphEdge) {
	if g.v != nil {
		ns, es := append([]GraphNode(nil), nodes...), append([]GraphEdge(nil), edges...)
		g.resnapshot(func() { g.nodes, g.edges = ns, es })
	}
}

// ---------------------------------------------------------------- code

// CodeView is a "code" view: a listing with a program counter.
type CodeView struct {
	handle
	lines []string
	pc    int // -1 = none
}

// Code declares a code listing view with no pc.
func (c *Ctx) Code(id string, lines []string, opts ...ViewOpt) *CodeView {
	cv := &CodeView{pc: -1}
	cv.c = c
	if c.verb < 2 {
		return cv
	}
	cv.lines = append([]string(nil), lines...)
	cv.declare(c, id, "code", opts, cv.data)
	return cv
}

func (cv *CodeView) data() any {
	o := kit.Obj{"lines", nonNil(cv.lines)}
	if cv.pc >= 0 {
		o = append(o, "pc", cv.pc)
	}
	return o
}

// Pc sets the current instruction (zero-based line).
func (cv *CodeView) Pc(line int) {
	if cv.v != nil {
		cv.send(kit.Obj{"op", "pc", "line", line}, func() { cv.pc = line })
	}
}

// ClearPc removes the program counter.
func (cv *CodeView) ClearPc() {
	if cv.v != nil {
		cv.send(kit.Obj{"op", "pc", "line", nil}, func() { cv.pc = -1 })
	}
}

// EditLine replaces a line.
func (cv *CodeView) EditLine(line int, text string) {
	if cv.v != nil {
		cv.send(kit.Obj{"op", "edit_line", "line", line, "text", text}, func() {
			if line >= 0 && line < len(cv.lines) {
				cv.lines[line] = text
			}
		})
	}
}

// InsertLine inserts a line before index line.
func (cv *CodeView) InsertLine(line int, text string) {
	if cv.v != nil {
		cv.send(kit.Obj{"op", "insert_line", "line", line, "text", text}, func() {
			if line >= 0 && line <= len(cv.lines) {
				cv.lines = append(cv.lines[:line], append([]string{text}, cv.lines[line:]...)...)
			}
		})
	}
}

// DeleteLine deletes a line.
func (cv *CodeView) DeleteLine(line int) {
	if cv.v != nil {
		cv.send(kit.Obj{"op", "delete_line", "line", line}, func() {
			if line >= 0 && line < len(cv.lines) {
				cv.lines = append(cv.lines[:line], cv.lines[line+1:]...)
			}
		})
	}
}

// Annotate sets a gutter annotation on a line; "" removes it.
func (cv *CodeView) Annotate(line int, text string) {
	if cv.v != nil {
		cv.send(kit.Obj{"op", "annotate", "line", line, "text", text}, nil)
	}
}

// Highlight highlights lines with a style.
func (cv *CodeView) Highlight(lines []int, style string) {
	if cv.v != nil {
		cv.send(kit.Obj{"op", "highlight", "lines", nonNil(lines), "style", style}, nil)
	}
}

// ClearHighlight clears one style, or all.
func (cv *CodeView) ClearHighlight(style ...string) {
	if cv.v != nil {
		cv.send(clearHL(style), nil)
	}
}

// Snapshot replaces the listing; pc < 0 means none.
func (cv *CodeView) Snapshot(lines []string, pc int) {
	if cv.v != nil {
		cp := append([]string(nil), lines...)
		cv.resnapshot(func() { cv.lines, cv.pc = cp, pc })
	}
}

// ---------------------------------------------------------------- memory

// MemoryView is a "memory" view: a strip of integer cells starting at address base.
type MemoryView struct {
	handle
	cells []int64
	base  int64
}

// Memory declares a memory view.
func (c *Ctx) Memory(id string, cells []int64, base int64, opts ...ViewOpt) *MemoryView {
	m := &MemoryView{}
	m.c = c
	if c.verb < 2 {
		return m
	}
	m.cells, m.base = append([]int64{}, cells...), base
	m.declare(c, id, "memory", opts, func() any { return kit.Obj{"cells", nonNil(m.cells), "base", m.base} })
	return m
}

// Set stores v at addr (the shadow grows to cover addr).
func (m *MemoryView) Set(addr, v int64) {
	if m.v != nil {
		m.send(kit.Obj{"op", "set", "addr", addr, "v", v}, func() {
			if addr < m.base {
				m.cells = append(make([]int64, m.base-addr), m.cells...)
				m.base = addr
			}
			for int64(len(m.cells)) <= addr-m.base {
				m.cells = append(m.cells, 0)
			}
			m.cells[addr-m.base] = v
		})
	}
}

// Pointer places a named address pointer (e.g. "ip", "sp").
func (m *MemoryView) Pointer(name string, addr int64) {
	if m.v != nil {
		m.send(kit.Obj{"op", "pointer", "name", name, "addr", addr}, nil)
	}
}

// ClearPointer removes a named pointer.
func (m *MemoryView) ClearPointer(name string) {
	if m.v != nil {
		m.send(kit.Obj{"op", "pointer", "name", name, "addr", nil}, nil)
	}
}

// Highlight highlights addresses with a style.
func (m *MemoryView) Highlight(addrs []int64, style string) {
	if m.v != nil {
		m.send(kit.Obj{"op", "highlight", "addrs", nonNil(addrs), "style", style}, nil)
	}
}

// ClearHighlight clears one style, or all.
func (m *MemoryView) ClearHighlight(style ...string) {
	if m.v != nil {
		m.send(clearHL(style), nil)
	}
}

// Snapshot replaces all cells.
func (m *MemoryView) Snapshot(cells []int64, base int64) {
	if m.v != nil {
		cp := append([]int64{}, cells...)
		m.resnapshot(func() { m.cells, m.base = cp, base })
	}
}

// ---------------------------------------------------------------- series

// SeriesView is a "series" view: named numeric series plotted against their index.
type SeriesView struct {
	handle
	series map[string][]float64
}

// Series declares an (initially empty) series view.
func (c *Ctx) Series(id string, opts ...ViewOpt) *SeriesView {
	s := &SeriesView{}
	s.c = c
	if c.verb < 2 {
		return s
	}
	s.series = map[string][]float64{}
	s.declare(c, id, "series", opts, func() any { return kit.Obj{"series", s.series} })
	return s
}

// Push appends v to the named series.
func (s *SeriesView) Push(name string, v float64) {
	if s.v != nil {
		s.send(kit.Obj{"op", "push", "name", name, "v", v}, func() { s.series[name] = append(s.series[name], v) })
	}
}

// Clear empties one series, or all when name is omitted.
func (s *SeriesView) Clear(name ...string) {
	if s.v == nil {
		return
	}
	if len(name) > 0 {
		s.send(kit.Obj{"op", "clear", "name", name[0]}, func() { delete(s.series, name[0]) })
	} else {
		s.send(kit.Obj{"op", "clear"}, func() { s.series = map[string][]float64{} })
	}
}

// Snapshot replaces every series.
func (s *SeriesView) Snapshot(series map[string][]float64) {
	if s.v == nil {
		return
	}
	cp := make(map[string][]float64, len(series))
	for k, v := range series {
		cp[k] = append([]float64{}, v...)
	}
	s.resnapshot(func() { s.series = cp })
}

// ---------------------------------------------------------------- custom

// CustomView is a view of a custom kind, rendered by a plugin (or as JSON when none is
// registered). Its data is opaque, so the SDK cannot shadow patches: at verbosity 2 Patch is
// dropped and the latest Snapshot is re-sent at each frame after it changes. Call Snapshot
// whenever the state changes meaningfully.
type CustomView struct {
	handle
	data any
}

// Custom declares a view of a custom kind with arbitrary props (may be nil).
func (c *Ctx) Custom(kind, id string, props any, opts ...ViewOpt) *CustomView {
	cv := &CustomView{}
	cv.c = c
	if c.verb < 2 {
		return cv
	}
	cfg := applyOpts(opts)
	cv.v = c.declare(id, kind, cfg.title, props, func() any { return cv.data })
	return cv
}

// Snapshot replaces the view's data (any JSON-encodable value).
func (cv *CustomView) Snapshot(data any) {
	if cv.v != nil {
		cv.resnapshot(func() { cv.data = data })
	}
}

// Patch sends kind-specific ops (verbosity 3 only). Ops are kit.Obj or any JSON objects with an
// "op" key, e.g. map[string]any{"op": "step"}.
func (cv *CustomView) Patch(ops ...any) {
	if cv.v == nil || cv.c.verb < 3 || len(ops) == 0 {
		return
	}
	c := cv.c
	c.mu.Lock()
	defer c.mu.Unlock()
	c.write(kit.Obj{"$adv", "patch", "id", cv.v.id, "ops", ops})
}
