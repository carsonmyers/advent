package kit

import (
	"slices"
	"strings"
	"testing"
)

func TestParsedGetters(t *testing.T) {
	p, ok := Parse("{name:w} at {x:d},{y:f}", "bob at -3,2.5")
	if !ok || p.Str("name") != "bob" || p.Int("x") != -3 || p.Float("y") != 2.5 || !p.IsNamed() {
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

func mustPanic(t *testing.T, name string, f func()) {
	t.Helper()
	defer func() {
		if recover() == nil {
			t.Fatalf("%s: expected a panic", name)
		}
	}()
	f()
}

func TestParsedAnyKeyAndMulti(t *testing.T) {
	p := MustParse("move {n:d} from {a:d} to {b:d}", "move 3 from 1 to 9000000000")
	n, a, b := p.Int3("n", "a", "b")
	if n != 3 || a != 1 || b != 9000000000 {
		t.Fatal(n, a, b)
	}
	if x, y := p.Int2(0, 2); x != 3 || y != 9000000000 {
		t.Fatal(x, y)
	}
	if _, ok := p.Any(0).(int64); !ok {
		t.Fatalf("{:d} capture should be int64, got %T", p.Any(0))
	}
	if got := p.Ints(); !slices.Equal(got, []int64{3, 1, 9000000000}) {
		t.Fatal(got)
	}
	q := MustParse("{:w}-{:w}", "ab-cd")
	if l, r := q.Str2(0, 1); l != "ab" || r != "cd" {
		t.Fatal(l, r)
	}
	mustPanic(t, "float key", func() { p.Int(1.5) })
	mustPanic(t, "bad name", func() { p.Int("zz") })
	mustPanic(t, "bad index", func() { p.Int(7) })
	mustPanic(t, "non-numeric Ints", func() { q.Ints() })
	mustPanic(t, "MustParse no match", func() { MustParse("{:d}", "x") })
}

func TestMustParseLinesAndSeq(t *testing.T) {
	ps := MustParseLines("{:w} {:d}", "R 4\nU 12\n")
	if len(ps) != 2 || ps[1].Str(0) != "U" || ps[1].Int(1) != 12 {
		t.Fatal(ps)
	}
	defer func() {
		r := recover()
		if r == nil || !strings.Contains(r.(string), "line 2") {
			t.Fatalf("want a panic naming line 2, got %v", r)
		}
	}()
	for i, p := range ParseSeq("{:w} {:d}", "R 4\nbad\n") {
		if i == 0 && p.Int(1) != 4 {
			t.Fatal(p)
		}
	}
}

func TestSeqProducersMatchSlices(t *testing.T) {
	texts := []string{"", "\n\n", "a\r\n\nb\n\n\n", "x=-3 5-8\n\n\n1 2\n3", "  p q  r\n"}
	for _, tx := range texts {
		if got, want := slices.Collect(LinesSeq(tx)), Lines(tx); !slices.Equal(got, want) {
			t.Errorf("LinesSeq(%q) = %q, want %q", tx, got, want)
		}
		if got, want := slices.Collect(BlocksSeq(tx)), Blocks(tx); !slices.Equal(got, want) {
			t.Errorf("BlocksSeq(%q) = %q, want %q", tx, got, want)
		}
		if got, want := slices.Collect(WordsSeq(tx)), Words(tx); !slices.Equal(got, want) && len(got)+len(want) > 0 {
			t.Errorf("WordsSeq(%q) = %q, want %q", tx, got, want)
		}
		if got, want := slices.Collect(IntsSeq(tx)), Ints(tx); !slices.Equal(got, want) && len(got)+len(want) > 0 {
			t.Errorf("IntsSeq(%q) = %v, want %v", tx, got, want)
		}
	}
	// early stop
	for n := range IntsSeq("1 2 3") {
		if n != 1 {
			t.Fatal(n)
		}
		break
	}
}

func TestSmallHelpers(t *testing.T) {
	if a, b := Two(Ints("3 4 5")); a != 3 || b != 4 {
		t.Fatal(a, b)
	}
	if a, b := Two(Words("a b c d"), 0, 3); a != "a" || b != "d" {
		t.Fatal(a, b)
	}
	if a, b, c := Three([]int{7, 8, 9}); a+b+c != 24 {
		t.Fatal(a, b, c)
	}
	mustPanic(t, "Two short", func() { Two([]int{1}) })
	mustPanic(t, "Two one index", func() { Two([]int{1, 2}, 1) })
	if Atoi(" 42 ") != 42 || Sum([]int{1, 2, 3}) != 6 || Product([]int{2, 3, 4}) != 24 || Product([]int{}) != 1 {
		t.Fatal("Atoi/Sum/Product")
	}
	if Abs(-3) != 3 || Sign(-7) != -1 || Sign(0.0) != 0 || Sign(uint(5)) != 1 {
		t.Fatal("Abs/Sign")
	}
	mustPanic(t, "Atoi", func() { Atoi("x") })
}

func TestGridIterators(t *testing.T) {
	g := ParseGrid("ab\ncd\n")
	var got []string
	for p, v := range g.All() {
		got = append(got, p.String()+string(v))
	}
	if strings.Join(got, " ") != "(0,0)a (1,0)b (0,1)c (1,1)d" {
		t.Fatal(got)
	}
	if !slices.Equal(slices.Collect(g.Points()), g.Positions()) {
		t.Fatal("Points != Positions")
	}
}

func TestCombinatoricsSeq(t *testing.T) {
	var cs [][]int
	for c := range CombinationsSeq([]int{1, 2, 3}, 2) {
		cs = append(cs, slices.Clone(c))
	}
	if len(cs) != 3 || !slices.Equal(cs[2], []int{2, 3}) {
		t.Fatal(cs)
	}
	n := 0
	for range PermutationsSeq([]int{1, 2, 3, 4}) {
		if n++; n == 5 {
			break
		}
	}
	if n != 5 || len(Permutations([]int{1, 2, 3})) != 6 {
		t.Fatal(n)
	}
}
