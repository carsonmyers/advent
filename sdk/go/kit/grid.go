package kit

import (
	"fmt"
	"iter"
	"strings"
	"unicode/utf8"
)

// Grid is a dense, rectangular, row-major 2-D grid. Coordinates are (x, y) = (column, row).
//
// Cells of type rune or byte render as characters (String, Show); other types use fmt.Sprint
// (or String() for fmt.Stringer). Note that rune is int32, so a Grid[int32] renders as chars.
type Grid[T comparable] struct {
	w, h  int
	cells []T
	viz   *gridViz
}

// NewGrid creates a width×height grid filled with fill.
func NewGrid[T comparable](width, height int, fill T) *Grid[T] {
	g := &Grid[T]{w: width, h: height, cells: make([]T, width*height)}
	for i := range g.cells {
		g.cells[i] = fill
	}
	return g
}

// GridFromRows builds a grid from rows; shorter rows are padded with pad.
func GridFromRows[T comparable](rows [][]T, pad T) *Grid[T] {
	w := 0
	for _, r := range rows {
		w = max(w, len(r))
	}
	g := NewGrid(w, len(rows), pad)
	for y, r := range rows {
		copy(g.cells[y*w:], r)
	}
	return g
}

// ParseGrid parses a character grid: one cell per rune of Lines(text). Width is the longest
// line; shorter rows are padded with ' '.
func ParseGrid(text string) *Grid[rune] {
	return ParseGridWith(text, func(r rune) rune { return r })
}

// DigitGrid parses a grid of digit values; non-digits (and padding) become -1.
func DigitGrid(text string) *Grid[int] {
	return ParseGridWith(text, func(r rune) int {
		if r >= '0' && r <= '9' {
			return int(r - '0')
		}
		return -1
	})
}

// ParseGridWith parses a grid, converting each rune with f. Padding is f(' ').
func ParseGridWith[T comparable](text string, f func(rune) T) *Grid[T] {
	ls := Lines(text)
	rows := make([][]T, len(ls))
	for i, l := range ls {
		row := make([]T, 0, len(l))
		for _, r := range l {
			row = append(row, f(r))
		}
		rows[i] = row
	}
	return GridFromRows(rows, f(' '))
}

// Width is the number of columns.
func (g *Grid[T]) Width() int { return g.w }

// Height is the number of rows.
func (g *Grid[T]) Height() int { return g.h }

// InBounds reports whether (x, y) lies inside the grid.
func (g *Grid[T]) InBounds(x, y int) bool { return x >= 0 && y >= 0 && x < g.w && y < g.h }

// Contains reports whether p lies inside the grid.
func (g *Grid[T]) Contains(p Point) bool { return g.InBounds(p.X, p.Y) }

// Get returns the cell at (x, y); ok is false outside the bounds.
func (g *Grid[T]) Get(x, y int) (v T, ok bool) {
	if !g.InBounds(x, y) {
		return v, false
	}
	return g.cells[y*g.w+x], true
}

// At is Get for a Point.
func (g *Grid[T]) At(p Point) (T, bool) { return g.Get(p.X, p.Y) }

// GetOr returns the cell at p, or def outside the bounds.
func (g *Grid[T]) GetOr(p Point, def T) T {
	if v, ok := g.At(p); ok {
		return v
	}
	return def
}

// GetWrap returns the cell with both coordinates taken modulo the size (negatives wrap).
func (g *Grid[T]) GetWrap(x, y int) T {
	x = ((x % g.w) + g.w) % g.w
	y = ((y % g.h) + g.h) % g.h
	return g.cells[y*g.w+x]
}

// Set stores v at (x, y); out-of-bounds writes panic. If the grid is shown (see Show) this
// also emits a "set" patch op (verbosity 3) or marks the view dirty (verbosity 2).
func (g *Grid[T]) Set(x, y int, v T) {
	if !g.InBounds(x, y) {
		panic(fmt.Sprintf("kit.Grid.Set: (%d,%d) outside %dx%d grid", x, y, g.w, g.h))
	}
	g.cells[y*g.w+x] = v
	if g.viz != nil {
		g.viz.em.PatchView(g.viz.id, Obj{"op", "set", "x", x, "y", y, "v", cellString(v)})
	}
}

// SetAt is Set for a Point.
func (g *Grid[T]) SetAt(p Point, v T) { g.Set(p.X, p.Y, v) }

// Fill sets every cell to v (one "fill" op when shown).
func (g *Grid[T]) Fill(v T) {
	for i := range g.cells {
		g.cells[i] = v
	}
	if g.viz != nil {
		g.viz.em.PatchView(g.viz.id, Obj{"op", "fill", "v", cellString(v)})
	}
}

// Find returns the first cell equal to v in row-major order.
func (g *Grid[T]) Find(v T) (Point, bool) {
	for i, c := range g.cells {
		if c == v {
			return Point{i % g.w, i / g.w}, true
		}
	}
	return Point{}, false
}

// MustFind is Find that panics when v is absent.
func (g *Grid[T]) MustFind(v T) Point {
	p, ok := g.Find(v)
	if !ok {
		panic(fmt.Sprintf("kit.Grid.MustFind: %v not found", cellString(v)))
	}
	return p
}

// FindAll returns every cell equal to v in row-major order.
func (g *Grid[T]) FindAll(v T) []Point {
	out := []Point{}
	for i, c := range g.cells {
		if c == v {
			out = append(out, Point{i % g.w, i / g.w})
		}
	}
	return out
}

// Count returns the number of cells equal to v.
func (g *Grid[T]) Count(v T) int {
	n := 0
	for _, c := range g.cells {
		if c == v {
			n++
		}
	}
	return n
}

// CountFunc returns the number of cells for which f is true.
func (g *Grid[T]) CountFunc(f func(T) bool) int {
	n := 0
	for _, c := range g.cells {
		if f(c) {
			n++
		}
	}
	return n
}

// Neighbors4 returns the in-bounds orthogonal neighbors of (x, y) in the order N, E, S, W.
func (g *Grid[T]) Neighbors4(x, y int) []Point {
	out := make([]Point, 0, 4)
	for _, d := range dirs4 {
		if g.InBounds(x+d.X, y+d.Y) {
			out = append(out, Point{x + d.X, y + d.Y})
		}
	}
	return out
}

// Neighbors8 returns the in-bounds neighbors in the order N, NE, E, SE, S, SW, W, NW.
func (g *Grid[T]) Neighbors8(x, y int) []Point {
	out := make([]Point, 0, 8)
	for _, d := range dirs8 {
		if g.InBounds(x+d.X, y+d.Y) {
			out = append(out, Point{x + d.X, y + d.Y})
		}
	}
	return out
}

// Rows returns a copy of the cells as rows.
func (g *Grid[T]) Rows() [][]T {
	out := make([][]T, g.h)
	for y := range out {
		out[y] = append([]T(nil), g.cells[y*g.w:(y+1)*g.w]...)
	}
	return out
}

// Cols returns a copy of the cells as columns.
func (g *Grid[T]) Cols() [][]T {
	out := make([][]T, g.w)
	for x := range out {
		col := make([]T, g.h)
		for y := range col {
			col[y] = g.cells[y*g.w+x]
		}
		out[x] = col
	}
	return out
}

func (g *Grid[T]) remap(w, h int, src func(x, y int) T) *Grid[T] {
	out := &Grid[T]{w: w, h: h, cells: make([]T, w*h)}
	for y := 0; y < h; y++ {
		for x := 0; x < w; x++ {
			out.cells[y*w+x] = src(x, y)
		}
	}
	return out
}

// Transpose returns a new grid with rows and columns swapped.
func (g *Grid[T]) Transpose() *Grid[T] {
	return g.remap(g.h, g.w, func(x, y int) T { return g.cells[x*g.w+y] })
}

// RotateCW returns a new grid rotated 90° clockwise.
func (g *Grid[T]) RotateCW() *Grid[T] {
	return g.remap(g.h, g.w, func(x, y int) T { return g.cells[(g.h-1-x)*g.w+y] })
}

// RotateCCW returns a new grid rotated 90° counter-clockwise.
func (g *Grid[T]) RotateCCW() *Grid[T] {
	return g.remap(g.h, g.w, func(x, y int) T { return g.cells[x*g.w+(g.w-1-y)] })
}

// Clone returns an independent copy (not shown).
func (g *Grid[T]) Clone() *Grid[T] {
	return &Grid[T]{w: g.w, h: g.h, cells: append([]T(nil), g.cells...)}
}

// Equal reports whether both grids have the same size and cells.
func (g *Grid[T]) Equal(o *Grid[T]) bool {
	if g.w != o.w || g.h != o.h {
		return false
	}
	for i := range g.cells {
		if g.cells[i] != o.cells[i] {
			return false
		}
	}
	return true
}

// MapGrid returns a new grid with f applied to every cell.
func MapGrid[T, U comparable](g *Grid[T], f func(T) U) *Grid[U] {
	out := &Grid[U]{w: g.w, h: g.h, cells: make([]U, len(g.cells))}
	for i, c := range g.cells {
		out.cells[i] = f(c)
	}
	return out
}

// Positions returns every coordinate in row-major order.
func (g *Grid[T]) Positions() []Point {
	out := make([]Point, 0, len(g.cells))
	for y := 0; y < g.h; y++ {
		for x := 0; x < g.w; x++ {
			out = append(out, Point{x, y})
		}
	}
	return out
}

// All yields every (position, value) in row-major order, like maps.All and slices.All:
//
//	for p, v := range g.All() { ... }
func (g *Grid[T]) All() iter.Seq2[Point, T] {
	return func(yield func(Point, T) bool) {
		for i, c := range g.cells {
			if !yield(Point{i % g.w, i / g.w}, c) {
				return
			}
		}
	}
}

// Points yields every coordinate in row-major order (Positions without the slice).
func (g *Grid[T]) Points() iter.Seq[Point] {
	return func(yield func(Point) bool) {
		for y := 0; y < g.h; y++ {
			for x := 0; x < g.w; x++ {
				if !yield(Point{x, y}) {
					return
				}
			}
		}
	}
}

// String joins the rows with "\n"; each row is its cells concatenated as strings.
func (g *Grid[T]) String() string {
	var b strings.Builder
	for y := 0; y < g.h; y++ {
		if y > 0 {
			b.WriteByte('\n')
		}
		for x := 0; x < g.w; x++ {
			b.WriteString(cellString(g.cells[y*g.w+x]))
		}
	}
	return b.String()
}

func cellString(v any) string {
	switch x := v.(type) {
	case string:
		return x
	case rune:
		return string(x)
	case byte:
		return string(rune(x))
	case fmt.Stringer:
		return x.String()
	}
	return fmt.Sprint(v)
}

// ---------------------------------------------------------------- instrumentation (KIT.md §4)

type gridViz struct {
	em Emitter
	id string
}

// Show declares a "grid" view with the given id (and optional title) on em and sends a
// snapshot. Afterwards Set/Fill/Highlight emit patches (verbosity ≥ 3) or mark the view dirty
// so a fresh snapshot goes out at the next em.Frame (verbosity 2). Below verbosity 2 it does
// nothing, and Set costs one nil check. Returns g for chaining.
func (g *Grid[T]) Show(em Emitter, id string, title ...string) *Grid[T] {
	t := ""
	if len(title) > 0 {
		t = title[0]
	}
	return g.ShowWith(em, id, t, nil)
}

// ShowWith is Show with explicit grid props, e.g. kit.Obj{"palette", map[string]string{"#": "#666666"}}.
func (g *Grid[T]) ShowWith(em Emitter, id, title string, props any) *Grid[T] {
	if em == nil || em.Verbosity() < 2 {
		return g
	}
	g.viz = &gridViz{em: em, id: id}
	em.DeclareView(id, "grid", title, props, g.snapshotData)
	return g
}

// Hide detaches the grid from its view; later mutations no longer emit anything.
func (g *Grid[T]) Hide() { g.viz = nil }

// Highlight highlights cells on the shown view with a style (no-op when not shown).
func (g *Grid[T]) Highlight(cells []Point, style string) {
	if g.viz != nil {
		g.viz.em.PatchView(g.viz.id, HighlightOp(cells, style))
	}
}

// ClearHighlight clears one style, or every highlight when style is omitted.
func (g *Grid[T]) ClearHighlight(style ...string) {
	if g.viz != nil {
		g.viz.em.PatchView(g.viz.id, ClearHighlightOp(style...))
	}
}

// Marker draws a text label at a cell of the shown view.
func (g *Grid[T]) Marker(p Point, label string, style ...string) {
	if g.viz == nil {
		return
	}
	op := Obj{"op", "marker", "x", p.X, "y", p.Y, "label", label}
	if len(style) > 0 {
		op = append(op, "style", style[0])
	}
	g.viz.em.PatchView(g.viz.id, op)
}

// ClearMarkers removes every marker from the shown view.
func (g *Grid[T]) ClearMarkers() {
	if g.viz != nil {
		g.viz.em.PatchView(g.viz.id, Obj{"op", "clear_markers"})
	}
}

func (g *Grid[T]) snapshotData() any {
	cells := make([][]string, g.h)
	for y := range cells {
		row := make([]string, g.w)
		for x := range row {
			row[x] = cellString(g.cells[y*g.w+x])
		}
		cells[y] = row
	}
	return GridSnapshot(cells)
}

// GridSnapshot builds grid snapshot data: {"rows":[...]} when every cell is a single
// character, otherwise {"cells":[[...]]}.
func GridSnapshot(cells [][]string) Obj {
	single := true
	for _, r := range cells {
		for _, c := range r {
			if utf8.RuneCountInString(c) != 1 {
				single = false
			}
		}
	}
	if !single {
		return Obj{"cells", cells}
	}
	rows := make([]string, len(cells))
	for i, r := range cells {
		rows[i] = strings.Join(r, "")
	}
	return Obj{"rows", rows}
}

// HighlightOp builds a grid "highlight" op for cells.
func HighlightOp(cells []Point, style string) Obj {
	xy := make([][2]int, len(cells))
	for i, c := range cells {
		xy[i] = [2]int{c.X, c.Y}
	}
	return Obj{"op", "highlight", "cells", xy, "style", style}
}

// ClearHighlightOp builds a "clear_highlight" op (all styles when style is omitted).
func ClearHighlightOp(style ...string) Obj {
	if len(style) > 0 && style[0] != "" {
		return Obj{"op", "clear_highlight", "style", style[0]}
	}
	return Obj{"op", "clear_highlight"}
}
