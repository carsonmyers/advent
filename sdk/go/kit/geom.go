package kit

import (
	"encoding/json"
	"fmt"
	"sort"
	"unicode"
)

// Point is an (x, y) = (column, row) coordinate, origin top-left, y growing downward.
// Points are comparable (usable as map keys) and order row-major via Less / SortPoints.
// They encode to JSON as [x, y].
type Point struct{ X, Y int }

// P is shorthand for Point{X: x, Y: y}.
func P(x, y int) Point { return Point{X: x, Y: y} }

// Add returns p + q.
func (p Point) Add(q Point) Point { return Point{p.X + q.X, p.Y + q.Y} }

// Sub returns p - q.
func (p Point) Sub(q Point) Point { return Point{p.X - q.X, p.Y - q.Y} }

// Mul returns p scaled by k.
func (p Point) Mul(k int) Point { return Point{p.X * k, p.Y * k} }

// Move returns p moved n steps in direction d.
func (p Point) Move(d Dir, n int) Point { return p.Add(d.Delta().Mul(n)) }

// Step returns the neighbor of p in direction d.
func (p Point) Step(d Dir) Point { return p.Add(d.Delta()) }

// Manhattan returns |dx| + |dy|.
func (p Point) Manhattan(q Point) int { return abs(p.X-q.X) + abs(p.Y-q.Y) }

// Neighbors4 returns the 4 orthogonal neighbors in the order N, E, S, W.
func (p Point) Neighbors4() []Point {
	out := make([]Point, 4)
	for i, d := range dirs4 {
		out[i] = p.Add(d)
	}
	return out
}

// Neighbors8 returns the 8 neighbors in the order N, NE, E, SE, S, SW, W, NW.
func (p Point) Neighbors8() []Point {
	out := make([]Point, 8)
	for i, d := range dirs8 {
		out[i] = p.Add(d)
	}
	return out
}

// Less orders points row-major, i.e. by (y, x).
func (p Point) Less(q Point) bool {
	if p.Y != q.Y {
		return p.Y < q.Y
	}
	return p.X < q.X
}

// Compare returns -1, 0 or 1 in row-major order (for slices.SortFunc).
func (p Point) Compare(q Point) int {
	switch {
	case p.Less(q):
		return -1
	case q.Less(p):
		return 1
	}
	return 0
}

func (p Point) String() string { return fmt.Sprintf("(%d,%d)", p.X, p.Y) }

// MarshalJSON encodes the point as [x, y].
func (p Point) MarshalJSON() ([]byte, error) { return json.Marshal([2]int{p.X, p.Y}) }

// UnmarshalJSON decodes [x, y].
func (p *Point) UnmarshalJSON(b []byte) error {
	var a [2]int
	if err := json.Unmarshal(b, &a); err != nil {
		return err
	}
	p.X, p.Y = a[0], a[1]
	return nil
}

// SortPoints sorts points in place in row-major order.
func SortPoints(ps []Point) {
	sort.Slice(ps, func(i, j int) bool { return ps[i].Less(ps[j]) })
}

// Manhattan returns the Manhattan distance between a and b.
func Manhattan(a, b Point) int { return a.Manhattan(b) }

var dirs4 = [4]Point{{0, -1}, {1, 0}, {0, 1}, {-1, 0}}
var dirs8 = [8]Point{{0, -1}, {1, -1}, {1, 0}, {1, 1}, {0, 1}, {-1, 1}, {-1, 0}, {-1, -1}}

func abs(x int) int {
	if x < 0 {
		return -x
	}
	return x
}

// Dir is a compass direction: N, E, S or W (clockwise order).
type Dir int

const (
	N Dir = iota
	E
	S
	W
)

// Dirs lists the four directions in the order N, E, S, W.
var Dirs = [4]Dir{N, E, S, W}

// Delta is the unit step: N=(0,-1), E=(1,0), S=(0,1), W=(-1,0).
func (d Dir) Delta() Point { return dirs4[d&3] }

// TurnRight rotates 90° clockwise.
func (d Dir) TurnRight() Dir { return (d + 1) & 3 }

// TurnLeft rotates 90° counter-clockwise.
func (d Dir) TurnLeft() Dir { return (d + 3) & 3 }

// Reverse returns the opposite direction.
func (d Dir) Reverse() Dir { return (d + 2) & 3 }

// Char returns 'N', 'E', 'S' or 'W'.
func (d Dir) Char() rune { return rune("NESW"[d&3]) }

// Arrow returns '^', '>', 'v' or '<'.
func (d Dir) Arrow() rune { return rune("^>v<"[d&3]) }

func (d Dir) String() string { return string(d.Char()) }

// DirFromChar parses ^>v<, URDL or NESW (letters case-insensitive).
func DirFromChar(c rune) (Dir, bool) {
	switch c {
	case '^':
		return N, true
	case '>':
		return E, true
	case 'v':
		return S, true
	case '<':
		return W, true
	}
	switch unicode.ToUpper(c) {
	case 'N', 'U':
		return N, true
	case 'E', 'R':
		return E, true
	case 'S', 'D':
		return S, true
	case 'W', 'L':
		return W, true
	}
	return 0, false
}

// MustDir is DirFromChar that panics on an invalid character.
func MustDir(c rune) Dir {
	d, ok := DirFromChar(c)
	if !ok {
		panic(fmt.Sprintf("kit.MustDir: %q is not a direction", c))
	}
	return d
}
