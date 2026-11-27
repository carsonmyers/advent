package kit_test

// Kit conformance runner: executes every case in $ADV_SPEC_DIR/*.json (default ../../spec/kit,
// i.e. sdk/spec/kit) through the adapters listed in sdk/spec/GUIDE.md.

import (
	"bytes"
	"encoding/json"
	"fmt"
	"math"
	"os"
	"path/filepath"
	"sort"
	"strings"
	"testing"

	"adv.local/sdk/kit"
)

type specFile struct {
	Suite string     `json:"suite"`
	Cases []specCase `json:"cases"`
}

type specCase struct {
	Name   string          `json:"name"`
	Fn     string          `json:"fn"`
	Input  string          `json:"input"`
	Args   map[string]any  `json:"args"`
	Expect json.RawMessage `json:"expect"`
}

type args map[string]any

func (a args) num(k string) json.Number {
	v, ok := a[k]
	if !ok {
		panic(fmt.Sprintf("missing arg %q", k))
	}
	return v.(json.Number)
}

func (a args) int(k string) int {
	n, err := a.num(k).Int64()
	if err != nil {
		panic(err)
	}
	return int(n)
}

func (a args) str(k string) string { return a[k].(string) }

func (a args) rune(k string) rune { return []rune(a.str(k))[0] }

func toInt(v any) int {
	n, err := v.(json.Number).Int64()
	if err != nil {
		panic(err)
	}
	return int(n)
}

func toInts(v any) []int {
	l := v.([]any)
	out := make([]int, len(l))
	for i, x := range l {
		out[i] = toInt(x)
	}
	return out
}

func toPoint(v any) kit.Point {
	xy := toInts(v)
	return kit.P(xy[0], xy[1])
}

func (a args) point(k string) kit.Point { return toPoint(a[k]) }

func (a args) points(k string) []kit.Point {
	l := a[k].([]any)
	out := make([]kit.Point, len(l))
	for i, x := range l {
		out[i] = toPoint(x)
	}
	return out
}

func (a args) interval(k string) kit.Interval {
	xy := toInts(a[k])
	return kit.Interval{Lo: xy[0], Hi: xy[1]}
}

func (a args) intervals(k string) []kit.Interval {
	l := a[k].([]any)
	out := make([]kit.Interval, len(l))
	for i, x := range l {
		xy := toInts(x)
		out[i] = kit.Interval{Lo: xy[0], Hi: xy[1]}
	}
	return out
}

func (a args) strs(k string) []string {
	l := a[k].([]any)
	out := make([]string, len(l))
	for i, x := range l {
		out[i] = x.(string)
	}
	return out
}

func (a args) strPairs(k string) [][2]string {
	l := a[k].([]any)
	out := make([][2]string, len(l))
	for i, x := range l {
		p := x.([]any)
		out[i] = [2]string{p[0].(string), p[1].(string)}
	}
	return out
}

func pts(ps []kit.Point) [][2]int {
	out := make([][2]int, len(ps))
	for i, p := range ps {
		out[i] = [2]int{p.X, p.Y}
	}
	return out
}

func strRows(rows [][]rune) [][]string {
	out := make([][]string, len(rows))
	for i, r := range rows {
		row := make([]string, len(r))
		for j, c := range r {
			row[j] = string(c)
		}
		out[i] = row
	}
	return out
}

func parsedJSON(p kit.Parsed) any {
	if p.IsNamed() {
		return p.Map()
	}
	return p.Values
}

func adjacency(edges [][2]string) func(string) []string {
	adj := map[string][]string{}
	for _, e := range edges {
		adj[e[0]] = append(adj[e[0]], e[1])
	}
	return func(n string) []string { return adj[n] }
}

func openNeighbors(g *kit.Grid[rune], wall rune) func(kit.Point) []kit.Point {
	return func(p kit.Point) []kit.Point {
		out := []kit.Point{}
		for _, q := range g.Neighbors4(p.X, p.Y) {
			if v, _ := g.At(q); v != wall {
				out = append(out, q)
			}
		}
		return out
	}
}

type adapter func(in string, a args) any

var adapters = map[string]adapter{
	"lines":    func(in string, _ args) any { return kit.Lines(in) },
	"blocks":   func(in string, _ args) any { return kit.Blocks(in) },
	"words":    func(in string, _ args) any { return kit.Words(in) },
	"ints":     func(in string, _ args) any { return kit.Ints(in) },
	"uints":    func(in string, _ args) any { return kit.Uints(in) },
	"floats":   func(in string, _ args) any { return kit.Floats(in) },
	"int_rows": func(in string, _ args) any { return kit.IntRows(in) },
	"chars": func(in string, _ args) any {
		out := []string{}
		for _, r := range kit.Chars(in) {
			out = append(out, string(r))
		}
		return out
	},
	"parse": func(in string, a args) any {
		p, ok := kit.Parse(a.str("pattern"), in)
		if !ok {
			return nil
		}
		return parsedJSON(p)
	},
	"parse_lines": func(in string, a args) any {
		out := []any{}
		for _, p := range kit.ParseLines(a.str("pattern"), in) {
			if p == nil {
				out = append(out, nil)
			} else {
				out = append(out, parsedJSON(*p))
			}
		}
		return out
	},
	"grid_dims":      func(in string, _ args) any { g := kit.ParseGrid(in); return []int{g.Width(), g.Height()} },
	"grid_to_string": func(in string, _ args) any { return kit.ParseGrid(in).String() },
	"grid_get": func(in string, a args) any {
		if v, ok := kit.ParseGrid(in).Get(a.int("x"), a.int("y")); ok {
			return string(v)
		}
		return nil
	},
	"grid_get_wrap": func(in string, a args) any { return string(kit.ParseGrid(in).GetWrap(a.int("x"), a.int("y"))) },
	"grid_find": func(in string, a args) any {
		if p, ok := kit.ParseGrid(in).Find(a.rune("v")); ok {
			return []int{p.X, p.Y}
		}
		return nil
	},
	"grid_find_all":   func(in string, a args) any { return pts(kit.ParseGrid(in).FindAll(a.rune("v"))) },
	"grid_count":      func(in string, a args) any { return kit.ParseGrid(in).Count(a.rune("v")) },
	"grid_neighbors4": func(in string, a args) any { return pts(kit.ParseGrid(in).Neighbors4(a.int("x"), a.int("y"))) },
	"grid_neighbors8": func(in string, a args) any { return pts(kit.ParseGrid(in).Neighbors8(a.int("x"), a.int("y"))) },
	"grid_transpose":  func(in string, _ args) any { return kit.ParseGrid(in).Transpose().String() },
	"grid_rotate_cw":  func(in string, _ args) any { return kit.ParseGrid(in).RotateCW().String() },
	"grid_rotate_ccw": func(in string, _ args) any { return kit.ParseGrid(in).RotateCCW().String() },
	"grid_rows":       func(in string, _ args) any { return strRows(kit.ParseGrid(in).Rows()) },
	"grid_cols":       func(in string, _ args) any { return strRows(kit.ParseGrid(in).Cols()) },
	"grid_set": func(in string, a args) any {
		g := kit.ParseGrid(in)
		g.Set(a.int("x"), a.int("y"), a.rune("v"))
		return g.String()
	},
	"digit_grid": func(in string, _ args) any { return kit.DigitGrid(in).Rows() },
	"manhattan":  func(_ string, a args) any { return kit.Manhattan(a.point("a"), a.point("b")) },
	"dir_delta": func(_ string, a args) any {
		d := kit.MustDir(a.rune("c")).Delta()
		return []int{d.X, d.Y}
	},
	"dir_turn": func(_ string, a args) any {
		d := kit.MustDir(a.rune("c"))
		switch a.str("turn") {
		case "left":
			d = d.TurnLeft()
		case "right":
			d = d.TurnRight()
		case "reverse":
			d = d.Reverse()
		default:
			panic("bad turn " + a.str("turn"))
		}
		return string(d.Char())
	},
	"dir_arrow":        func(_ string, a args) any { return string(kit.MustDir(a.rune("c")).Arrow()) },
	"point_neighbors4": func(_ string, a args) any { return pts(a.point("p").Neighbors4()) },
	"point_sort": func(_ string, a args) any {
		ps := a.points("points")
		kit.SortPoints(ps)
		return pts(ps)
	},
	"counter_most_common": func(in string, _ args) any {
		out := [][]any{}
		for _, e := range kit.NewCounter(kit.Words(in)...).MostCommon() {
			out = append(out, []any{e.Key, e.Count})
		}
		return out
	},
	"interval_merge": func(_ string, a args) any {
		out := [][2]int{}
		for _, iv := range kit.MergeIntervals(a.intervals("intervals")) {
			out = append(out, [2]int{iv.Lo, iv.Hi})
		}
		return out
	},
	"interval_total": func(_ string, a args) any {
		t := 0
		for _, iv := range kit.MergeIntervals(a.intervals("intervals")) {
			t += iv.Len()
		}
		return t
	},
	"interval_intersect": func(_ string, a args) any {
		if iv, ok := a.interval("a").Intersect(a.interval("b")); ok {
			return []int{iv.Lo, iv.Hi}
		}
		return nil
	},
	"interval_len": func(_ string, a args) any { return a.interval("a").Len() },
	"intervalset_ops": func(_ string, a args) any {
		var s kit.IntervalSet
		for _, op := range a["ops"].([]any) {
			o := op.([]any)
			iv := kit.Interval{Lo: toInt(o[1]), Hi: toInt(o[2])}
			switch o[0].(string) {
			case "add":
				s.Add(iv)
			case "remove":
				s.Remove(iv)
			default:
				panic("bad op")
			}
		}
		ivs := [][2]int{}
		for _, iv := range s.Intervals() {
			ivs = append(ivs, [2]int{iv.Lo, iv.Hi})
		}
		return map[string]any{"intervals": ivs, "total": s.Total()}
	},
	"union_find": func(_ string, a args) any {
		u := kit.NewUnionFind(a.int("n"))
		merges := []bool{}
		for _, p := range a["unions"].([]any) {
			ab := toInts(p)
			merges = append(merges, u.Union(ab[0], ab[1]))
		}
		return map[string]any{"groups": u.Groups(), "sizes": u.GroupSizes(), "merges": merges}
	},
	"bfs_grid": func(in string, a args) any {
		g := kit.ParseGrid(in)
		goal := a.rune("goal")
		r := kit.BFS(g.MustFind(a.rune("start")), openNeighbors(g, a.rune("wall")),
			func(p kit.Point) bool { v, _ := g.At(p); return v == goal })
		if !r.Found {
			return nil
		}
		return map[string]any{"dist": r.Dist[r.Goal], "path_len": len(r.Path)}
	},
	"bfs_reachable": func(in string, a args) any {
		g := kit.ParseGrid(in)
		r := kit.BFS(g.MustFind(a.rune("start")), openNeighbors(g, a.rune("wall")), nil)
		return len(r.Dist)
	},
	"dfs_order": func(_ string, a args) any {
		return kit.DFS(a.str("start"), adjacency(a.strPairs("edges")))
	},
	"dijkstra_digits": func(in string, _ args) any {
		g := kit.DigitGrid(in)
		end := kit.P(g.Width()-1, g.Height()-1)
		r := kit.Dijkstra(kit.P(0, 0), func(p kit.Point) []kit.Edge[kit.Point] {
			var out []kit.Edge[kit.Point]
			for _, q := range g.Neighbors4(p.X, p.Y) {
				c, _ := g.At(q)
				out = append(out, kit.Edge[kit.Point]{To: q, Cost: c})
			}
			return out
		}, func(p kit.Point) bool { return p == end })
		if !r.Found {
			return nil
		}
		return r.Dist[end]
	},
	"astar_grid": func(in string, a args) any {
		g := kit.ParseGrid(in)
		goal := g.MustFind(a.rune("goal"))
		open := openNeighbors(g, a.rune("wall"))
		r, ok := kit.AStar(g.MustFind(a.rune("start")), func(p kit.Point) []kit.Edge[kit.Point] {
			var out []kit.Edge[kit.Point]
			for _, q := range open(p) {
				out = append(out, kit.Edge[kit.Point]{To: q, Cost: 1})
			}
			return out
		}, func(p kit.Point) int { return p.Manhattan(goal) }, func(p kit.Point) bool { return p == goal })
		if !ok {
			return nil
		}
		return r.Cost
	},
	"flood_fill_size": func(in string, a args) any {
		return len(kit.FloodFill(kit.ParseGrid(in), kit.P(a.int("x"), a.int("y")), nil))
	},
	"regions_sizes": func(in string, _ args) any {
		sizes := []int{}
		for _, r := range kit.Regions(kit.ParseGrid(in)) {
			sizes = append(sizes, len(r))
		}
		sort.Sort(sort.Reverse(sort.IntSlice(sizes)))
		return sizes
	},
	"topo_sort": func(_ string, a args) any {
		out, ok := kit.TopoSort(a.strs("nodes"), a.strPairs("edges"))
		if !ok {
			return nil
		}
		return out
	},
	"find_cycle_lcg": func(_ string, a args) any {
		mul, add, mod := a.int("mul"), a.int("add"), a.int("mod")
		step := func(x int) int { return (x*mul + add) % mod }
		mu, lambda := kit.FindCycle(a.int("start"), step)
		return map[string]any{"mu": mu, "lambda": lambda, "nth": kit.NthState(a.int("start"), step, a.int("n"))}
	},
	"gcd": func(_ string, a args) any { return kit.GCD(a.int("a"), a.int("b")) },
	"lcm": func(_ string, a args) any { return kit.LCM(toInts(a["values"])...) },
	"crt": func(_ string, a args) any {
		x, m, ok := kit.CRT(toInts(a["residues"]), toInts(a["moduli"]))
		if !ok {
			return nil
		}
		return []int{x, m}
	},
	"shoelace": func(_ string, a args) any { return kit.Shoelace(a.points("points")) },
	"lattice_points": func(_ string, a args) any {
		i, b := kit.LatticePoints(a.points("points"))
		return map[string]any{"interior": i, "boundary": b}
	},
	"combinations": func(_ string, a args) any { return kit.Combinations(a["items"].([]any), a.int("k")) },
	"permutations": func(_ string, a args) any { return kit.Permutations(a["items"].([]any)) },
	"binary_search_square": func(_ string, a args) any {
		t := a.int("threshold")
		return kit.BinarySearch(a.int("lo"), a.int("hi"), func(x int) bool { return x*x >= t })
	},
	"count_paths_dag": func(_ string, a args) any {
		next := adjacency(a.strPairs("edges"))
		to := a.str("to")
		count := kit.Memo(func(rec func(string) int, n string) int {
			if n == to {
				return 1
			}
			s := 0
			for _, m := range next(n) {
				s += rec(m)
			}
			return s
		})
		return count(a.str("from"))
	},
}

// ---------------------------------------------------------------- comparison

func decodeNumbers(b []byte) (any, error) {
	d := json.NewDecoder(bytes.NewReader(b))
	d.UseNumber()
	var v any
	err := d.Decode(&v)
	return v, err
}

func numEqual(a, b json.Number) bool {
	if x, err1 := a.Int64(); err1 == nil {
		if y, err2 := b.Int64(); err2 == nil {
			return x == y
		}
	}
	x, err1 := a.Float64()
	y, err2 := b.Float64()
	if err1 != nil || err2 != nil {
		return false
	}
	diff := math.Abs(x - y)
	return diff <= 1e-9 || diff <= 1e-9*math.Max(math.Abs(x), math.Abs(y))
}

func jsonEqual(a, b any) bool {
	switch x := a.(type) {
	case nil:
		return b == nil
	case json.Number:
		y, ok := b.(json.Number)
		return ok && numEqual(x, y)
	case string:
		y, ok := b.(string)
		return ok && x == y
	case bool:
		y, ok := b.(bool)
		return ok && x == y
	case []any:
		y, ok := b.([]any)
		if !ok || len(x) != len(y) {
			return false
		}
		for i := range x {
			if !jsonEqual(x[i], y[i]) {
				return false
			}
		}
		return true
	case map[string]any:
		y, ok := b.(map[string]any)
		if !ok || len(x) != len(y) {
			return false
		}
		for k, v := range x {
			w, ok := y[k]
			if !ok || !jsonEqual(v, w) {
				return false
			}
		}
		return true
	}
	return false
}

func specDir() string {
	if d := os.Getenv("ADV_SPEC_DIR"); d != "" {
		return d
	}
	return filepath.Join("..", "..", "spec", "kit")
}

func runCase(c specCase) (got any, err error) {
	defer func() {
		if r := recover(); r != nil {
			err = fmt.Errorf("panic: %v", r)
		}
	}()
	ad, ok := adapters[c.Fn]
	if !ok {
		return nil, fmt.Errorf("unknown adapter %q", c.Fn)
	}
	raw := c.Args
	if raw == nil {
		raw = map[string]any{}
	}
	res := ad(c.Input, args(raw))
	b, err := json.Marshal(res)
	if err != nil {
		return nil, err
	}
	return decodeNumbers(b)
}

func TestConformance(t *testing.T) {
	dir := specDir()
	files, err := filepath.Glob(filepath.Join(dir, "*.json"))
	if err != nil || len(files) == 0 {
		t.Fatalf("no spec files in %s (err=%v)", dir, err)
	}
	sort.Strings(files)
	pass, fail := 0, 0
	for _, f := range files {
		raw, err := os.ReadFile(f)
		if err != nil {
			t.Fatal(err)
		}
		dec := json.NewDecoder(bytes.NewReader(raw))
		dec.UseNumber()
		var sf specFile
		if err := dec.Decode(&sf); err != nil {
			t.Fatalf("%s: %v", f, err)
		}
		for _, c := range sf.Cases {
			id := sf.Suite + "/" + c.Name
			want, err := decodeNumbers(c.Expect)
			if err != nil {
				t.Errorf("FAIL %s: bad expect: %v", id, err)
				fail++
				continue
			}
			got, err := runCase(c)
			switch {
			case err != nil:
				fmt.Printf("FAIL %s: %v\n", id, err)
				t.Errorf("FAIL %s: %v", id, err)
				fail++
			case !jsonEqual(want, got):
				msg := fmt.Sprintf("FAIL %s: expected %s got %s", id, compact(c.Expect), mustJSON(got))
				fmt.Println(msg)
				t.Error(msg)
				fail++
			default:
				if testing.Verbose() {
					fmt.Printf("PASS %s\n", id)
				}
				pass++
			}
		}
	}
	summary := fmt.Sprintf("go kit conformance: %d passed, %d failed", pass, fail)
	fmt.Println(summary)
	t.Log(summary)
}

func compact(b []byte) string {
	var buf bytes.Buffer
	if json.Compact(&buf, b) != nil {
		return string(b)
	}
	return buf.String()
}

func mustJSON(v any) string {
	b, _ := json.Marshal(v)
	return strings.TrimSpace(string(b))
}
