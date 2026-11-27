package kit

import (
	"strings"
	"testing"
)

func TestParsedGetters(t *testing.T) {
	p, ok := Parse("{name:w} at {x:d},{y:f}", "bob at -3,2.5")
	if !ok || p.StrOf("name") != "bob" || p.IntOf("x") != -3 || p.FloatOf("y") != 2.5 || !p.IsNamed() {
		t.Fatalf("%+v", p)
	}
	q, ok := Parse("{} = {:d}", "a b = 7")
	if !ok || q.Str(0) != "a b" || q.Int(1) != 7 || q.Float(1) != 7 || q.Len() != 2 {
		t.Fatalf("%+v", q)
	}
	defer func() {
		if recover() == nil {
			t.Fatal("mixing named and unnamed must panic")
		}
	}()
	Parse("{a} {}", "x y")
}

func TestObjEncoding(t *testing.T) {
	got := string(EncodeJSON(Obj{"op", "set", "v", "<&>", "n", nil, "o", Obj{"p", P(1, 2)}}))
	if got != `{"op":"set","v":"<&>","n":null,"o":{"p":[1,2]}}` {
		t.Fatal(got)
	}
}

func TestCRTAndMath(t *testing.T) {
	// Product of the moduli exceeds int64 range only in the intermediate math.
	x, m, ok := CRT([]int{0, 1}, []int{1 << 31, (1 << 31) - 1})
	if !ok || m != (1<<31)*((1<<31)-1) || x%(1<<31) != 0 || x%((1<<31)-1) != 1 {
		t.Fatal(x, m, ok)
	}
	if LCM() != 1 || GCD(0, 0) != 0 || BinarySearch(5, 3, nil) != 3 {
		t.Fatal("edge cases")
	}
}

func TestCollections(t *testing.T) {
	c := NewCounter(3, 1, 3, 2, 1, 3)
	mc := c.MostCommon()
	if mc[0].Key != 3 || mc[1].Key != 1 || mc[2].Key != 2 || c.Total() != 6 {
		t.Fatalf("%v", mc)
	}
	var s IntervalSet
	s.Add(Interval{1, 5})
	s.Add(Interval{7, 9})
	s.Add(Interval{6, 6})
	if len(s.Intervals()) != 1 || !s.Contains(6) || s.Contains(10) {
		t.Fatalf("%v", s.Intervals())
	}
	d := NewDefaultMap[string, *Counter[string]](func() *Counter[string] { return NewCounter[string]() })
	d.Get("a").Add("x")
	d.Get("a").Add("x", 2)
	if d.Get("a").Get("x") != 3 {
		t.Fatal("default map")
	}
}

func TestSearchesAndCycles(t *testing.T) {
	g := ParseGrid("S.#\n..#\n#.E\n")
	start, goal := g.MustFind('S'), g.MustFind('E')
	r := Dijkstra(start, func(p Point) []Edge[Point] {
		var out []Edge[Point]
		for _, q := range g.Neighbors4(p.X, p.Y) {
			if v, _ := g.At(q); v != '#' {
				out = append(out, Edge[Point]{q, 1})
			}
		}
		return out
	}, func(p Point) bool { return p == goal })
	if !r.Found || r.Dist[goal] != 4 || len(r.Path) != 5 || r.Path[0] != start || r.Path[4] != goal {
		t.Fatalf("%+v", r)
	}
	full := BFS(start, func(p Point) []Point { return g.Neighbors4(p.X, p.Y) }, nil)
	if p := full.PathTo(P(2, 2)); len(p) != 5 {
		t.Fatalf("PathTo %v", p)
	}
	if NthState(0, func(x int) int { return (x + 1) % 5 }, 3) != 3 {
		t.Fatal("nth before cycle completes")
	}
	order, ok := TopoSortFunc([]int{3, 1, 2}, nil, func(a, b int) bool { return a > b })
	if !ok || order[0] != 3 {
		t.Fatal(order)
	}
	if n := len(Permutations([]int{1, 2, 3, 4})); n != 24 {
		t.Fatal(n)
	}
	if len(Combinations([]int{1, 2}, 3)) != 0 {
		t.Fatal("k > n")
	}
}

func TestGridTransforms(t *testing.T) {
	g := ParseGrid("ab\ncd\n")
	if g.RotateCW().RotateCW().RotateCW().RotateCW().String() != g.String() || !g.RotateCW().RotateCCW().Equal(g) {
		t.Fatal("rotation")
	}
	m := MapGrid(g, func(r rune) string { return strings.ToUpper(string(r)) + "." })
	if m.String() != "A.B.\nC.D." || GridSnapshot([][]string{{"10", "2"}}).Str("rows") != "" {
		t.Fatal(m.String())
	}
}

type fakeEmitter struct {
	v      int
	frames int
	ops    []Obj
}

func (f *fakeEmitter) Verbosity() int                                      { return f.v }
func (f *fakeEmitter) Frame(string)                                        { f.frames++ }
func (f *fakeEmitter) DeclareView(string, string, string, any, func() any) {}
func (f *fakeEmitter) PatchView(_ string, ops ...Obj)                      { f.ops = append(f.ops, ops...) }

func TestInstrumentationGating(t *testing.T) {
	low := &fakeEmitter{v: 1}
	g := ParseGrid("..\n..\n").Show(low, "g")
	g.Set(0, 0, '#')
	FloodFill(g, P(1, 1), nil, WithViz(low, "g"))
	if low.frames != 0 || len(low.ops) != 0 {
		t.Fatal("instrumentation must be silent below verbosity 2")
	}
	hi := &fakeEmitter{v: 3}
	g = ParseGrid("..\n..\n").Show(hi, "g")
	g.Set(0, 0, '#')
	cells := FloodFill(g, P(1, 1), nil, WithViz(hi, "g"))
	if len(cells) != 3 || hi.frames == 0 || hi.ops[0].Str("op") != "set" {
		t.Fatalf("%d %d %v", len(cells), hi.frames, hi.ops)
	}
}
