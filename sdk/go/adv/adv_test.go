package adv

import (
	"bytes"
	"errors"
	"strings"
	"testing"

	"adv.local/sdk/kit"
)

func noEnv(string) (string, bool) { return "", false }

func mapEnv(m map[string]string) func(string) (string, bool) {
	return func(k string) (string, bool) { v, ok := m[k]; return v, ok }
}

// ---------------------------------------------------------------- invocation (invocation.rs tests)

func TestArgsRoundtrip(t *testing.T) {
	inv := Invocation{Event: "aoc", Year: 2025, Day: 3, Part: 2, Verbosity: 2, Format: Ndjson, Input: Sample}
	got, err := ParseInvocation(inv.Args(), noEnv)
	if err != nil || got != inv {
		t.Fatalf("got %+v, %v", got, err)
	}
	want := "--event aoc --year 2025 --day 3 --part 2 --verbosity 2 --format ndjson --input sample"
	if s := strings.Join(inv.Args(), " "); s != want {
		t.Fatalf("args %q", s)
	}
	if e := strings.Join(inv.Env(), " "); e != "ADV_EVENT=aoc ADV_YEAR=2025 ADV_DAY=3 ADV_PART=2 ADV_VERBOSITY=2 ADV_FORMAT=ndjson ADV_INPUT=sample" {
		t.Fatalf("env %q", e)
	}
}

func TestEnvFallbackAndEqualsSyntax(t *testing.T) {
	env := mapEnv(map[string]string{"ADV_YEAR": "2024", "ADV_PART": "2"})
	inv, err := ParseInvocation([]string{"--day=7", "--unknown", "x"}, env)
	if err != nil {
		t.Fatal(err)
	}
	if inv.Year != 2024 || inv.Day != 7 || inv.Part != 2 || inv.Verbosity != 0 || inv.Format != Plain || inv.Event != "aoc" || inv.Input != Real {
		t.Fatalf("%+v", inv)
	}
}

func TestFlagsWinOverEnvAndLastWins(t *testing.T) {
	env := mapEnv(map[string]string{"ADV_YEAR": "2024", "ADV_DAY": "1", "ADV_VERBOSITY": "3"})
	inv, err := ParseInvocation([]string{"--year", "2020", "--verbosity=1", "--verbosity", " 2 "}, env)
	if err != nil {
		t.Fatal(err)
	}
	if inv.Year != 2020 || inv.Day != 1 || inv.Verbosity != 2 {
		t.Fatalf("%+v", inv)
	}
	// A trailing flag without a value counts as absent, so the env var applies.
	inv, _ = ParseInvocation([]string{"--year", "2020", "--day", "4", "--verbosity"}, env)
	if inv.Verbosity != 3 {
		t.Fatalf("trailing flag: %+v", inv)
	}
}

func TestInvocationErrors(t *testing.T) {
	manual, err := ParseInvocation([]string{"--part", "2"}, noEnv)
	if err != nil || manual.Year != 0 || manual.Day != 0 || manual.Part != 2 {
		t.Fatalf("manual run: %+v %v", manual, err)
	}
	_, err = ParseInvocation([]string{"--year", "x", "--day", "1"}, noEnv)
	var ie *InvocationError
	if !errors.As(err, &ie) || ie.Flag != "year" || ie.Missing {
		t.Fatalf("%v", err)
	}
	if _, err = ParseInvocation([]string{"--year", "1", "--day", "1", "--part", "256"}, noEnv); err == nil {
		t.Fatal("part 256 must be invalid (u8)")
	}
	if _, err = ParseInvocation([]string{"--year", "1", "--day", "1", "--format", "json"}, noEnv); err == nil {
		t.Fatal("bad format accepted")
	}
}

// ---------------------------------------------------------------- wire format

func runCapture(t *testing.T, args []string, input string, p1, p2 PartFunc) (string, string, int) {
	t.Helper()
	var out, errb bytes.Buffer
	code := RunWith(args, noEnv, strings.NewReader(input), &out, &errb, p1, p2)
	return out.String(), errb.String(), code
}

func ndjson(v int, part int) []string {
	return []string{"--year", "2025", "--day", "1", "--part", string(rune('0' + part)), "--format", "ndjson", "--verbosity", string(rune('0' + v))}
}

func sumInts(in *Input, _ *Ctx) any {
	s := 0
	for _, n := range in.Ints() {
		s += n
	}
	return s
}

func TestAnswerWireFormat(t *testing.T) {
	out, _, code := runCapture(t, ndjson(0, 1), "3 4\n", sumInts, nil)
	want := `{"$adv":"hello","protocol":1,"sdk":"go/0.1"}` + "\n" + `{"$adv":"answer","value":"7"}` + "\n"
	if code != 0 || out != want {
		t.Fatalf("code %d out %q", code, out)
	}
}

func TestPlainPrintsOnlyAnswer(t *testing.T) {
	out, errOut, code := runCapture(t, []string{"--year", "2025", "--day", "1", "--verbosity", "3"}, "3 4\n",
		func(in *Input, ctx *Ctx) any {
			ctx.Log("hello", 1)
			ctx.Grid("g", []string{"ab"}).Set(0, 0, "x")
			ctx.Frame("f")
			return sumInts(in, ctx)
		}, nil)
	if code != 0 || out != "7\n" {
		t.Fatalf("code %d out %q", code, out)
	}
	if errOut != "hello 1\n" {
		t.Fatalf("stderr %q", errOut)
	}
}

func TestEncodings(t *testing.T) {
	var out bytes.Buffer
	c := NewCtx(Invocation{Year: 1, Day: 1, Part: 1, Verbosity: 3, Format: Ndjson}, &out, &out)
	c.Frame("")
	c.LogAt(LevelInfo, "x")
	c.Progress(3, 10)
	c.Value("steps", 5)
	c.Layout(HSplit(Leaf("g"), Leaf("a")).Weights(2, 1))
	c.reportError("boom")
	c.Flush()
	want := []string{
		`{"$adv":"frame"}`,
		`{"$adv":"log","level":"info","msg":"x"}`,
		`{"$adv":"progress","done":3,"total":10}`,
		`{"$adv":"value","name":"steps","value":5}`,
		`{"$adv":"layout","root":{"split":"h","children":[{"view":"g"},{"view":"a"}],"weights":[2,1]}}`,
		`{"$adv":"error","msg":"boom"}`,
	}
	if got := strings.Split(strings.TrimSpace(out.String()), "\n"); strings.Join(got, "\n") != strings.Join(want, "\n") {
		t.Fatalf("got\n%s", out.String())
	}
}

// ---------------------------------------------------------------- gating

func collect(v int, f func(c *Ctx)) []string {
	var out bytes.Buffer
	c := NewCtx(Invocation{Year: 1, Day: 1, Part: 1, Verbosity: v, Format: Ndjson}, &out, &out)
	f(c)
	c.finish()
	c.Flush()
	s := strings.TrimSpace(out.String())
	if s == "" {
		return nil
	}
	return strings.Split(s, "\n")
}

func scenario(c *Ctx) {
	c.Log("l")
	g := c.Grid("g", []string{"#.", ".#"}, Title("Map"), Palette(map[string]string{"#": "#666666"}))
	g.Set(0, 0, ".")
	g.Highlight([]kit.Point{kit.P(1, 0)}, "frontier")
	c.Frame("step 1")
}

func TestVerbosity0And1(t *testing.T) {
	if got := collect(0, scenario); got != nil {
		t.Fatalf("v0 emitted %v", got)
	}
	got := collect(1, scenario)
	if len(got) != 1 || got[0] != `{"$adv":"log","level":"info","msg":"l"}` {
		t.Fatalf("v1 emitted %v", got)
	}
}

func TestVerbosity2SnapshotsAtFrames(t *testing.T) {
	got := collect(2, scenario)
	want := []string{
		`{"$adv":"log","level":"info","msg":"l"}`,
		`{"$adv":"view","id":"g","kind":"grid","title":"Map","props":{"palette":{"#":"#666666"}}}`,
		`{"$adv":"snapshot","id":"g","data":{"rows":["#.",".#"]}}`,
		`{"$adv":"snapshot","id":"g","data":{"rows":["..",".#"]}}`,
		`{"$adv":"patch","id":"g","ops":[{"op":"highlight","cells":[[1,0]],"style":"frontier"}]}`,
		`{"$adv":"frame","label":"step 1"}`,
	}
	if strings.Join(got, "\n") != strings.Join(want, "\n") {
		t.Fatalf("got\n%s", strings.Join(got, "\n"))
	}
}

func TestVerbosity3EmitsPatches(t *testing.T) {
	got := collect(3, scenario)
	want := []string{
		`{"$adv":"log","level":"info","msg":"l"}`,
		`{"$adv":"view","id":"g","kind":"grid","title":"Map","props":{"palette":{"#":"#666666"}}}`,
		`{"$adv":"snapshot","id":"g","data":{"rows":["#.",".#"]}}`,
		`{"$adv":"patch","id":"g","ops":[{"op":"set","x":0,"y":0,"v":"."}]}`,
		`{"$adv":"patch","id":"g","ops":[{"op":"highlight","cells":[[1,0]],"style":"frontier"}]}`,
		`{"$adv":"frame","label":"step 1"}`,
	}
	if strings.Join(got, "\n") != strings.Join(want, "\n") {
		t.Fatalf("got\n%s", strings.Join(got, "\n"))
	}
}

func TestDecorationsCoalesceAndClear(t *testing.T) {
	got := collect(2, func(c *Ctx) {
		a := c.Array("a", ArrayOf([]int{1, 2, 3}))
		a.Highlight([]int{0}, "visited")
		a.Highlight([]int{1, 0}, "visited")
		a.Highlight([]int{2}, "bad")
		a.Pointer("lo", 0)
		a.Pointer("hi", 2)
		a.ClearPointer("lo")
		a.ClearHighlight("bad")
		a.Swap(0, 2)
		c.Frame("")
		c.Frame("") // nothing dirty: no snapshot
	})
	want := []string{
		`{"$adv":"view","id":"a","kind":"array"}`,
		`{"$adv":"snapshot","id":"a","data":{"items":[1,2,3]}}`,
		`{"$adv":"snapshot","id":"a","data":{"items":[3,2,1]}}`,
		`{"$adv":"patch","id":"a","ops":[{"op":"highlight","indices":[0,1],"style":"visited"},{"op":"pointer","name":"hi","i":2}]}`,
		`{"$adv":"frame"}`,
		`{"$adv":"frame"}`,
	}
	if strings.Join(got, "\n") != strings.Join(want, "\n") {
		t.Fatalf("got\n%s", strings.Join(got, "\n"))
	}
}

func TestViewShapes(t *testing.T) {
	got := collect(3, func(c *Ctx) {
		c.Text("t", "hi").Append("!")
		m := c.Map("m", []Entry{{K: "a", V: 1}}, Sorted())
		m.Set("b", "x")
		m.Del("a")
		tr := c.Tree("tr", []TreeNode{{ID: "r", Label: "root"}})
		tr.AddNode("c", "child", "r")
		g := c.Graph("gr", []GraphNode{{ID: "a"}, NodeAt("b", "B", 1, 2)}, []GraphEdge{{From: "a", To: "b"}}, Directed())
		g.Highlight(nil, [][2]string{{"a", "b"}}, "path")
		cv := c.Code("c", []string{"inc a", "jmp 0"})
		cv.Pc(3)
		cv.ClearPc()
		mem := c.Memory("mem", []int64{1, 2}, 100, Radix(16))
		mem.Pointer("ip", 101)
		s := c.Series("s")
		s.Push("dist", 1.5)
		c.Grid("g", nil).SetMany([]Cell{{X: 1, Y: 2, V: "#"}})
		c.Grid("g2", nil).Resize(3, 2)
		cu := c.Custom("asm-vm", "vm", map[string]any{"regs": 4})
		cu.Snapshot(map[string]any{"pc": 0})
		cu.Patch(map[string]any{"op": "step"})
	})
	want := []string{
		`{"$adv":"view","id":"t","kind":"text"}`,
		`{"$adv":"snapshot","id":"t","data":{"text":"hi"}}`,
		`{"$adv":"patch","id":"t","ops":[{"op":"append","text":"!"}]}`,
		`{"$adv":"view","id":"m","kind":"map","props":{"sorted":true}}`,
		`{"$adv":"snapshot","id":"m","data":{"entries":[["a",1]]}}`,
		`{"$adv":"patch","id":"m","ops":[{"op":"set","k":"b","v":"x"}]}`,
		`{"$adv":"patch","id":"m","ops":[{"op":"del","k":"a"}]}`,
		`{"$adv":"view","id":"tr","kind":"tree"}`,
		`{"$adv":"snapshot","id":"tr","data":{"nodes":[{"id":"r","label":"root"}]}}`,
		`{"$adv":"patch","id":"tr","ops":[{"op":"add_node","id":"c","label":"child","parent":"r"}]}`,
		`{"$adv":"view","id":"gr","kind":"graph","props":{"directed":true}}`,
		`{"$adv":"snapshot","id":"gr","data":{"nodes":[{"id":"a"},{"id":"b","label":"B","x":1,"y":2}],"edges":[{"from":"a","to":"b"}]}}`,
		`{"$adv":"patch","id":"gr","ops":[{"op":"highlight","nodes":[],"edges":[["a","b"]],"style":"path"}]}`,
		`{"$adv":"view","id":"c","kind":"code"}`,
		`{"$adv":"snapshot","id":"c","data":{"lines":["inc a","jmp 0"]}}`,
		`{"$adv":"patch","id":"c","ops":[{"op":"pc","line":3}]}`,
		`{"$adv":"patch","id":"c","ops":[{"op":"pc","line":null}]}`,
		`{"$adv":"view","id":"mem","kind":"memory","props":{"radix":16}}`,
		`{"$adv":"snapshot","id":"mem","data":{"cells":[1,2],"base":100}}`,
		`{"$adv":"patch","id":"mem","ops":[{"op":"pointer","name":"ip","addr":101}]}`,
		`{"$adv":"view","id":"s","kind":"series"}`,
		`{"$adv":"snapshot","id":"s","data":{"series":{}}}`,
		`{"$adv":"patch","id":"s","ops":[{"op":"push","name":"dist","v":1.5}]}`,
		`{"$adv":"view","id":"g","kind":"grid"}`,
		`{"$adv":"snapshot","id":"g","data":{"rows":[]}}`,
		`{"$adv":"patch","id":"g","ops":[{"op":"set_many","cells":[[1,2,"#"]]}]}`,
		`{"$adv":"view","id":"g2","kind":"grid"}`,
		`{"$adv":"snapshot","id":"g2","data":{"rows":[]}}`,
		`{"$adv":"patch","id":"g2","ops":[{"op":"resize","width":3,"height":2}]}`,
		`{"$adv":"view","id":"vm","kind":"asm-vm","props":{"regs":4}}`,
		`{"$adv":"snapshot","id":"vm","data":{"pc":0}}`,
		`{"$adv":"patch","id":"vm","ops":[{"op":"step"}]}`,
	}
	if strings.Join(got, "\n") != strings.Join(want, "\n") {
		t.Fatalf("got\n%s", strings.Join(got, "\n"))
	}
}

// ---------------------------------------------------------------- kit instrumentation through Ctx

func TestKitGridShowAutoPatch(t *testing.T) {
	scen := func(c *Ctx) {
		g := kit.ParseGrid("ab\ncd\n").Show(c, "map", "Map")
		g.Set(1, 1, 'X')
		c.Frame("")
	}
	got3 := collect(3, scen)
	if len(got3) != 4 || got3[2] != `{"$adv":"patch","id":"map","ops":[{"op":"set","x":1,"y":1,"v":"X"}]}` {
		t.Fatalf("v3 %v", got3)
	}
	got2 := collect(2, scen)
	want2 := []string{
		`{"$adv":"view","id":"map","kind":"grid","title":"Map"}`,
		`{"$adv":"snapshot","id":"map","data":{"rows":["ab","cd"]}}`,
		`{"$adv":"snapshot","id":"map","data":{"rows":["ab","cX"]}}`,
		`{"$adv":"frame"}`,
	}
	if strings.Join(got2, "\n") != strings.Join(want2, "\n") {
		t.Fatalf("v2\n%s", strings.Join(got2, "\n"))
	}
	if got := collect(1, scen); got != nil {
		t.Fatalf("v1 %v", got)
	}
}

func TestSearchViz(t *testing.T) {
	got := collect(2, func(c *Ctx) {
		g := kit.ParseGrid("S..\n.#.\n..E\n").Show(c, "map")
		start, goal := g.MustFind('S'), g.MustFind('E')
		r := kit.BFS(start, func(p kit.Point) []kit.Point {
			var out []kit.Point
			for _, q := range g.Neighbors4(p.X, p.Y) {
				if v, _ := g.At(q); v != '#' {
					out = append(out, q)
				}
			}
			return out
		}, func(p kit.Point) bool { return p == goal }, kit.WithViz(c, "map"))
		if r.Dist[goal] != 4 {
			t.Errorf("dist %d", r.Dist[goal])
		}
	})
	frames, last := 0, ""
	for _, l := range got {
		if strings.Contains(l, `"$adv":"frame"`) {
			frames++
		}
		if strings.Contains(l, `"style":"path"`) {
			last = l
		}
	}
	if frames < 4 || !strings.Contains(last, `"cells":[[0,0],`) {
		t.Fatalf("frames=%d\n%s", frames, strings.Join(got, "\n"))
	}
}

// ---------------------------------------------------------------- errors

func TestPanicBecomesError(t *testing.T) {
	out, errOut, code := runCapture(t, ndjson(0, 1), "", func(*Input, *Ctx) any { panic("kaboom") }, nil)
	if code != 1 || !strings.Contains(out, `{"$adv":"error","msg":"panic: kaboom"}`) || strings.Contains(out, "answer") {
		t.Fatalf("code %d out %q", code, out)
	}
	if !strings.Contains(errOut, "goroutine") {
		t.Fatalf("no stack on stderr: %q", errOut)
	}
}

func TestErrorsAndMissingParts(t *testing.T) {
	out, _, code := runCapture(t, ndjson(0, 2), "", sumInts, nil)
	if code != 1 || !strings.Contains(out, `"msg":"part 2 is not implemented"`) {
		t.Fatalf("%d %q", code, out)
	}
	out, _, code = runCapture(t, ndjson(0, 1), "", func(*Input, *Ctx) any { return errors.New("bad input") }, nil)
	if code != 1 || !strings.Contains(out, `{"$adv":"error","msg":"bad input"}`) {
		t.Fatalf("%d %q", code, out)
	}
	_, errOut, code := runCapture(t, []string{"--year", "x"}, "", sumInts, nil)
	if code != 2 || !strings.Contains(errOut, "--year") {
		t.Fatalf("%d %q", code, errOut)
	}
}

func TestPart2Dispatch(t *testing.T) {
	out, _, code := runCapture(t, ndjson(0, 2), "a b c", sumInts, func(in *Input, _ *Ctx) any { return strings.ToUpper(in.Words()[1]) })
	if code != 0 || !strings.HasSuffix(out, `{"$adv":"answer","value":"B"}`+"\n") {
		t.Fatalf("%d %q", code, out)
	}
}
