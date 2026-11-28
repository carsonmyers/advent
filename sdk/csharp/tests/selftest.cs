#:project ../Adv.csproj
// Unit tests of the C# SDK's protocol layer (no test framework: standard library only).
// Run from the repo root: MISE_ENV=csharp mise exec -- dotnet run sdk/csharp/tests/selftest.cs
using System.Text;
using Adv;

int failures = 0, passed = 0;

void Check(string name, bool ok, string detail = "")
{
    if (ok) passed++;
    else
    {
        failures++;
        Console.WriteLine($"FAIL {name} {detail}");
    }
}

void Eq<T>(string name, T actual, T expected) =>
    Check(name, EqualityComparer<T>.Default.Equals(actual, expected), $"got {actual}, want {expected}");

bool Throws(Action a)
{
    try { a(); return false; }
    catch (InvocationException) { return true; }
}

// ---------------------------------------------------------------- invocation
Func<string, string?> noEnv = _ => null;
var d = Invocation.Parse([], noEnv);
Eq("defaults", d, new Invocation());
Eq("default year", d.Year, 0u);
Eq("default part", d.Part, 1);
Eq("default format", d.Format, "plain");

var full = new Invocation { Event = "ec", Year = 2025, Day = 3, Part = 2, Verbosity = 3, Format = "ndjson", Input = "sample" };
Eq("roundtrip args", Invocation.Parse(full.ToArgs(), noEnv), full);
Eq("roundtrip env", Invocation.Parse([], k => full.ToEnv().GetValueOrDefault(k)), full);
Eq("eq syntax", Invocation.Parse(["--part=2", "--day=+7"], noEnv), new Invocation { Part = 2, Day = 7 });
Eq("last wins", Invocation.Parse(["--part", "1", "--part=2"], noEnv).Part, 2);
Eq("trailing flag absent", Invocation.Parse(["--part"], k => k == "ADV_PART" ? "2" : null).Part, 2);
Eq("flags beat env", Invocation.Parse(["--verbosity", "1"], k => k == "ADV_VERBOSITY" ? "0" : null).Verbosity, 1);
Eq("unknown ignored", Invocation.Parse(["--zzz", "1", "--zzz-unknown=1", "--day", "4"], noEnv).Day, 4u);
Eq("trim", Invocation.Parse(["--day", " 5 "], noEnv).Day, 5u);
Check("bad part", Throws(() => Invocation.Parse(["--part", "x"], noEnv)));
Check("part > 255", Throws(() => Invocation.Parse(["--part", "256"], noEnv)));
Check("negative", Throws(() => Invocation.Parse(["--day", "-1"], noEnv)));
Check("non-ascii digit", Throws(() => Invocation.Parse(["--day", "٣"], noEnv)));
Check("year overflow", Throws(() => Invocation.Parse(["--year", "4294967296"], noEnv)));
Check("bad format", Throws(() => Invocation.Parse(["--format", "json"], noEnv)));
Check("bad input", Throws(() => Invocation.Parse(["--input", "x"], noEnv)));

// ---------------------------------------------------------------- json
Eq("json string", Json.Quote("tab\there \"q\" b\\s ✓ é\n\u0001"), "\"tab\\there \\\"q\\\" b\\\\s ✓ é\\n\\u0001\"");
Eq("json values", Json.Encode(new object?[] { 1, -2L, 1.5, double.PositiveInfinity, true, null, 'c' }), "[1,-2,1.5,null,true,null,\"c\"]");
Eq("json dict", Json.Encode(new Dictionary<string, int> { ["a"] = 1 }), "{\"a\":1}");
Eq("json tuple", Json.Encode((1, "x")), "[1,\"x\"]");
Eq("json node", Json.Encode(System.Text.Json.Nodes.JsonNode.Parse("{\"k\":\"é\"}")), "{\"k\":\"é\"}");

// ---------------------------------------------------------------- lines
Eq("lines lf", Kit.Lines("a\nb\n").Length, 2);
Eq("lines no nl", Kit.Lines("a\nb").Length, 2);
Eq("lines empty", Kit.Lines("").Length, 0);
Eq("lines crlf", string.Join("|", Kit.Lines("a\r\n\r\nb\r\n\n\n")), "a||b");

// ---------------------------------------------------------------- run
(int code, string output) Run(Invocation inv, string text, Func<Input, Ctx, object?>? p1, Func<Input, Ctx, object?>? p2 = null)
{
    var o = new StringWriter();
    int c = Solution.RunWith(inv, text, p1, p2, o, TextWriter.Null);
    return (c, o.ToString());
}

var nd = new Invocation { Format = "ndjson", Verbosity = 1 };
var (c1, o1) = Run(nd, "a\nb\n", (i, ctx) => { ctx.Log("hi"); ctx.Value("n", 2); return i.Lines().Length; });
Eq("run ok", c1, 0);
Eq("run output", o1,
    "{\"$adv\":\"hello\",\"protocol\":1,\"sdk\":\"csharp/0.1.0\"}\n" +
    "{\"$adv\":\"log\",\"level\":\"info\",\"msg\":\"hi\"}\n" +
    "{\"$adv\":\"value\",\"name\":\"n\",\"value\":2}\n" +
    "{\"$adv\":\"answer\",\"value\":\"2\"}\n");
var (c0, o0) = Run(nd with { Verbosity = 0 }, "", (i, ctx) => { ctx.Log("hi"); return 0; });
Check("verbosity 0 gated", !o0.Contains("\"log\""), o0);
var (cp, op) = Run(new Invocation(), "", (i, ctx) => { ctx.Log("hi"); return 1.5; });
Eq("plain answer", op, "1.5\n");
Eq("throws", Run(nd, "", (i, ctx) => throw new InvalidOperationException("boom")).code, 1);
Check("error msg", Run(nd, "", (i, ctx) => throw new InvalidOperationException("boom")).output.Contains("\"msg\":\"part 1 threw InvalidOperationException: boom"));
Eq("null result", Run(nd, "", (i, ctx) => null).code, 1);
Eq("not implemented", Run(nd, "", (i, ctx) => throw new NotImplementedException()).code, 3);
Eq("missing part", Run(nd with { Part = 2 }, "", (i, ctx) => 1).code, 3);
Eq("unknown part", Run(nd with { Part = 3 }, "", (i, ctx) => 1).code, 2);

// SDK name is settable (for guests), default unchanged.
Eq("sdk name default", Emitter.SdkName, "csharp/0.1.0");
Emitter.SdkName = "fsharp/0.1.0";
Check("sdk name custom", Run(nd, "", (i, ctx) => 1).output.StartsWith("{\"$adv\":\"hello\",\"protocol\":1,\"sdk\":\"fsharp/0.1.0\"}"));
Emitter.SdkName = Emitter.DefaultSdkName;

// The error locator skips the SDK's own frames: user frame if any, else no location.
var cyclic = new List<object>();
cyclic.Add(cyclic);
string sdkThrowMsg = Run(nd, "", (i, ctx) => Json.Encode(cyclic)).output;
Check("locator user frame", sdkThrowMsg.Contains("(at selftest.cs:") && !sdkThrowMsg.Contains("Json.cs"), sdkThrowMsg);
string hiddenMsg = Run(nd, "", HiddenPart).output;
Check("locator no user frame", hiddenMsg.Contains("nested too deeply") && !hiddenMsg.Contains("(at "), hiddenMsg);

// ---------------------------------------------------------------- views
(Ctx ctx, StringWriter o) V(int verbosity)
{
    var o = new StringWriter();
    return (Ctx.ToStream(o, verbosity), o);
}

string[] Out(Ctx c, StringWriter o)
{
    c.Emitter.Finish();
    return o.ToString().Split('\n', StringSplitOptions.RemoveEmptyEntries);
}

void Lines(string name, string[] actual, params string[] expected) =>
    Check(name, actual.SequenceEqual(expected), "\n  got:\n    " + string.Join("\n    ", actual) + "\n  want:\n    " + string.Join("\n    ", expected));

const string ViewDecl = "{\"$adv\":\"view\",\"id\":\"probe\",\"kind\":\"grid\",\"title\":\"Probe\"}";
const string Snap0 = "{\"$adv\":\"snapshot\",\"id\":\"probe\",\"data\":{\"rows\":[\"#..\",\"..#\"]}}";

// The probe scenario at every verbosity.
foreach (int vb in new[] { 1, 2, 3 })
{
    var (c, o) = V(vb);
    var g = c.Grid("probe", ["#..", "..#"]).Title("Probe");
    g.Set(1, 0, "@");
    c.Frame("f1");
    var lines = Out(c, o);
    if (vb == 1) Lines("probe v1", lines);
    if (vb == 2)
        Lines("probe v2", lines, ViewDecl, Snap0,
            "{\"$adv\":\"snapshot\",\"id\":\"probe\",\"data\":{\"rows\":[\"#@.\",\"..#\"]}}",
            "{\"$adv\":\"frame\",\"label\":\"f1\"}");
    if (vb == 3)
        Lines("probe v3", lines, ViewDecl, Snap0,
            "{\"$adv\":\"patch\",\"id\":\"probe\",\"ops\":[{\"op\":\"set\",\"x\":1,\"y\":0,\"v\":\"@\"}]}",
            "{\"$adv\":\"frame\",\"label\":\"f1\"}");
    Eq($"enabled v{vb}", g.Enabled, vb >= 2);
}

// Plain format never sends views.
{
    var o = new StringWriter();
    var c = new Ctx(new Invocation { Verbosity = 3 }, new Emitter(3, false, o, TextWriter.Null));
    c.Grid("g", "ab\ncd\n").Set(0, 0, 'x');
    c.Frame();
    Eq("plain no views", o.ToString(), "");
}

// Coalescing: consecutive ops share a line; another message or view closes it; 1024 max.
{
    var (c, o) = V(3);
    var a = c.Array("a", new[] { 1, 2 });
    var b = c.Array("b");
    a.Push(3); a.Swap(0, 1); a.Pointer("lo", 0);
    b.Push("x");
    c.Log("hi");
    a.Pop(); a.Pointer("lo", null);
    var lines = Out(c, o);
    Lines("coalesce", lines,
        "{\"$adv\":\"view\",\"id\":\"a\",\"kind\":\"array\"}",
        "{\"$adv\":\"snapshot\",\"id\":\"a\",\"data\":{\"items\":[1,2]}}",
        "{\"$adv\":\"view\",\"id\":\"b\",\"kind\":\"array\"}",
        "{\"$adv\":\"snapshot\",\"id\":\"b\",\"data\":{\"items\":[]}}",
        "{\"$adv\":\"patch\",\"id\":\"a\",\"ops\":[{\"op\":\"push\",\"v\":3},{\"op\":\"swap\",\"i\":0,\"j\":1},{\"op\":\"pointer\",\"name\":\"lo\",\"i\":0}]}",
        "{\"$adv\":\"patch\",\"id\":\"b\",\"ops\":[{\"op\":\"push\",\"v\":\"x\"}]}",
        "{\"$adv\":\"log\",\"level\":\"info\",\"msg\":\"hi\"}",
        "{\"$adv\":\"patch\",\"id\":\"a\",\"ops\":[{\"op\":\"pop\"},{\"op\":\"pointer\",\"name\":\"lo\",\"i\":null}]}");
}
{
    var (c, o) = V(3);
    var g = c.Grid("g", 2000, 1);
    for (int x = 0; x < 2000; x++) g.Set(x, 0, "#");
    var patches = Out(c, o).Where(l => l.StartsWith("{\"$adv\":\"patch\"")).ToArray();
    Eq("max ops lines", patches.Length, 2);
    Eq("max ops first", patches[0].Split("{\"op\"").Length - 1, 1024);
}

// Verbosity 2: decoration-only changes re-send decorations; data changes re-snapshot.
{
    var (c, o) = V(2);
    var g = c.Grid("m", ["ab", "cd"]).Palette(new Dictionary<string, string> { ["#"] = "#666666" });
    g.Highlight([(1, 1), (0, 0)], Style.Path);
    g.Marker(1, 0, "S");
    c.Frame();
    g.Set(0, 1, '#');
    c.Frame("2");
    c.Frame("3"); // nothing changed
    var lines = Out(c, o);
    Lines("v2 decorations", lines,
        "{\"$adv\":\"view\",\"id\":\"m\",\"kind\":\"grid\",\"props\":{\"palette\":{\"#\":\"#666666\"}}}",
        "{\"$adv\":\"snapshot\",\"id\":\"m\",\"data\":{\"rows\":[\"ab\",\"cd\"]}}",
        "{\"$adv\":\"patch\",\"id\":\"m\",\"ops\":[{\"op\":\"clear_highlight\"},{\"op\":\"clear_markers\"},{\"op\":\"highlight\",\"cells\":[[0,0],[1,1]],\"style\":\"path\"},{\"op\":\"marker\",\"x\":1,\"y\":0,\"label\":\"S\"}]}",
        "{\"$adv\":\"frame\"}",
        "{\"$adv\":\"snapshot\",\"id\":\"m\",\"data\":{\"rows\":[\"ab\",\"#d\"]}}",
        "{\"$adv\":\"patch\",\"id\":\"m\",\"ops\":[{\"op\":\"highlight\",\"cells\":[[0,0],[1,1]],\"style\":\"path\"},{\"op\":\"marker\",\"x\":1,\"y\":0,\"label\":\"S\"}]}",
        "{\"$adv\":\"frame\",\"label\":\"2\"}",
        "{\"$adv\":\"frame\",\"label\":\"3\"}");
}

// Title after ops re-declares the view with a snapshot of the mirror.
{
    var (c, o) = V(3);
    var t = c.Text("t", "a");
    t.Append("b");
    t.Title("T");
    c.Frame();
    Lines("redeclare", Out(c, o),
        "{\"$adv\":\"view\",\"id\":\"t\",\"kind\":\"text\"}",
        "{\"$adv\":\"snapshot\",\"id\":\"t\",\"data\":{\"text\":\"a\"}}",
        "{\"$adv\":\"patch\",\"id\":\"t\",\"ops\":[{\"op\":\"append\",\"text\":\"b\"}]}",
        "{\"$adv\":\"view\",\"id\":\"t\",\"kind\":\"text\",\"title\":\"T\"}",
        "{\"$adv\":\"snapshot\",\"id\":\"t\",\"data\":{\"text\":\"ab\"}}",
        "{\"$adv\":\"frame\"}");
}

// Every kind's snapshot data at verbosity 2 (mirrors applied correctly).
{
    var (c, o) = V(2);
    var m = c.Map("regs", new Dictionary<string, int> { ["b"] = 1, ["a"] = 2 }).Sorted();
    m.Set("c", 3); m.Set("b", 9); m.Delete("a"); m.Highlight(["c"], Style.Good);
    var tr = c.Tree("t");
    tr.AddNode("r"); tr.AddNode("x", "X", "r"); tr.AddNode("y", null, "x"); tr.AddNode("z", "Z", "r"); tr.Remove("x"); tr.SetLabel("r", "root");
    var gr = c.Graph("g").Directed();
    gr.AddNode("a", "A", 1.5, 2); gr.AddNode("b"); gr.AddNode("c"); gr.AddEdge("a", "b", "w"); gr.AddEdge("b", "c"); gr.RemoveNode("c");
    gr.Highlight(["a"], [("a", "b")], Style.Current);
    var cd = c.Code("code", ["inc a", "jmp 0"], 0);
    cd.Pc(1); cd.InsertLine(1, "nop"); cd.Annotate(0, "a=1"); cd.EditLine(2, "jmp -2");
    var mem = c.Memory("mem", new[] { 5, 6 }, 10).Radix(16);
    mem.Set(8, 1); mem.Set(13, 2); mem.Pointer("ip", 10);
    var se = c.Series("s");
    se.Push("y", 1); se.Push("x", 2.5); se.Push("y", 3);
    var cu = c.Custom("hex", "cu", new Dictionary<string, object> { ["r"] = 2 }, new Dictionary<string, object>());
    cu.Op(new Dictionary<string, object> { ["op"] = "paint", ["at"] = new[] { 1, 2 } });
    c.Frame();
    var lines = Out(c, o);
    string Line(string prefix) => lines.FirstOrDefault(l => l.StartsWith(prefix)) ?? "(missing)";
    string Last(string prefix) => lines.LastOrDefault(l => l.StartsWith(prefix)) ?? "(missing)";
    Eq("map snap", Last("{\"$adv\":\"snapshot\",\"id\":\"regs\""), "{\"$adv\":\"snapshot\",\"id\":\"regs\",\"data\":{\"entries\":[[\"b\",9],[\"c\",3]]}}");
    Eq("map view", Line("{\"$adv\":\"view\",\"id\":\"regs\""), "{\"$adv\":\"view\",\"id\":\"regs\",\"kind\":\"map\",\"props\":{\"sorted\":true}}");
    Eq("tree snap", Last("{\"$adv\":\"snapshot\",\"id\":\"t\""), "{\"$adv\":\"snapshot\",\"id\":\"t\",\"data\":{\"nodes\":[{\"id\":\"r\",\"label\":\"root\"},{\"id\":\"z\",\"label\":\"Z\",\"parent\":\"r\"}]}}");
    Eq("graph snap", Last("{\"$adv\":\"snapshot\",\"id\":\"g\""), "{\"$adv\":\"snapshot\",\"id\":\"g\",\"data\":{\"nodes\":[{\"id\":\"a\",\"label\":\"A\",\"x\":1.5,\"y\":2},{\"id\":\"b\"}],\"edges\":[{\"from\":\"a\",\"to\":\"b\",\"label\":\"w\"}]}}");
    Eq("graph deco", Last("{\"$adv\":\"patch\",\"id\":\"g\""), "{\"$adv\":\"patch\",\"id\":\"g\",\"ops\":[{\"op\":\"highlight\",\"nodes\":[\"a\"],\"edges\":[[\"a\",\"b\"]],\"style\":\"current\"}]}");
    Eq("code snap", Last("{\"$adv\":\"snapshot\",\"id\":\"code\""), "{\"$adv\":\"snapshot\",\"id\":\"code\",\"data\":{\"lines\":[\"inc a\",\"nop\",\"jmp -2\"],\"pc\":1}}");
    Eq("code deco", Last("{\"$adv\":\"patch\",\"id\":\"code\""), "{\"$adv\":\"patch\",\"id\":\"code\",\"ops\":[{\"op\":\"annotate\",\"line\":0,\"text\":\"a=1\"}]}");
    Eq("mem snap", Last("{\"$adv\":\"snapshot\",\"id\":\"mem\""), "{\"$adv\":\"snapshot\",\"id\":\"mem\",\"data\":{\"cells\":[1,0,5,6,0,2],\"base\":8}}");
    Eq("mem deco", Last("{\"$adv\":\"patch\",\"id\":\"mem\""), "{\"$adv\":\"patch\",\"id\":\"mem\",\"ops\":[{\"op\":\"pointer\",\"name\":\"ip\",\"addr\":10}]}");
    Eq("series snap", Last("{\"$adv\":\"snapshot\",\"id\":\"s\""), "{\"$adv\":\"snapshot\",\"id\":\"s\",\"data\":{\"series\":{\"x\":[2.5],\"y\":[1,3]}}}");
    Eq("custom view", Line("{\"$adv\":\"view\",\"id\":\"cu\""), "{\"$adv\":\"view\",\"id\":\"cu\",\"kind\":\"hex\",\"props\":{\"r\":2}}");
    Eq("custom pending", Last("{\"$adv\":\"patch\",\"id\":\"cu\""), "{\"$adv\":\"patch\",\"id\":\"cu\",\"ops\":[{\"op\":\"paint\",\"at\":[1,2]}]}");
}

// End of the part flushes dirty views without a frame; layout; lazy frame label; FindView.
{
    var (c, o) = V(2);
    var g = c.Grid("g", "ab");
    c.Layout(Layout.Row("g", Layout.Column(g, "x")).WithWeights(2, 1));
    g.Fill('.');
    bool called = false;
    var (cv1, _) = V(1);
    cv1.Frame(() => { called = true; return "x"; });
    Check("lazy label", !called);
    Check("find view", c.FindView("g") is GridView { Enabled: true } && c.FindView("nope") is null);
    var lines = Out(c, o);
    Lines("finish + layout", lines,
        "{\"$adv\":\"view\",\"id\":\"g\",\"kind\":\"grid\"}",
        "{\"$adv\":\"snapshot\",\"id\":\"g\",\"data\":{\"rows\":[\"ab\"]}}",
        "{\"$adv\":\"layout\",\"root\":{\"split\":\"h\",\"children\":[{\"view\":\"g\"},{\"split\":\"v\",\"children\":[{\"view\":\"g\"},{\"view\":\"x\"}]}],\"weights\":[2,1]}}",
        "{\"$adv\":\"snapshot\",\"id\":\"g\",\"data\":{\"rows\":[\"..\"]}}");
}

// Multi-character cells switch the snapshot to "cells"; resize keeps the overlap.
{
    var (c, o) = V(2);
    var g = c.Grid("g", new[] { new[] { 1, 23 } });
    g.Resize(3, 2, "-");
    var lines = Out(c, o);
    Eq("cells snap", lines[^1], "{\"$adv\":\"snapshot\",\"id\":\"g\",\"data\":{\"cells\":[[\"1\",\"23\",\"-\"],[\"-\",\"-\",\"-\"]]}}");
}

// A disabled handle is inert.
{
    var (c, o) = V(1);
    var g = c.Grid("g", "ab").Title("x").Palette("#", "red");
    g.Set(0, 0, "x"); g.Highlight(0, 0, Style.Bad); g.ClearHighlight(); g.Snapshot("zz");
    c.Array("a").Push(1); c.Map("m").Set(1, 2); c.Custom("k", "c").Op(new Dictionary<string, object>()); c.Layout("g");
    Eq("disabled", o.ToString(), "");
    Check("disabled id", g.Id is null && !g.Enabled);
}

// ---------------------------------------------------------------- json: generic dictionaries
// (F# Map / dict implement only IDictionary<K,V> / IReadOnlyDictionary<K,V>.)
Eq("json readonly dict", Json.Encode(new RoDict(new() { [2] = "b", [1] = "a" })), "{\"2\":\"b\",\"1\":\"a\"}");
Eq("json readonly dict nested", Json.Encode(new object[] { new RoDict(new() { [1] = "x" }) }), "[{\"1\":\"x\"}]");
Eq("json kit values", Json.Encode(new object[] { new Point(1, -2), Dir.E, new Interval(3, 5), Kit.Parse("{a:d}-{b:w}", "7-x")! }), "[[1,-2],\"E\",[3,5],{\"a\":7,\"b\":\"x\"}]");

// ---------------------------------------------------------------- kit: API shapes and instrumentation
Eq("kit lcm params", Kit.Lcm(4, 6, 10), 60L);
Eq("kit lcm list int", Kit.Lcm(new List<int> { 4, 6 }), 12L);
Eq("kit shoelace points", Kit.Shoelace(new List<Point> { new(0, 0), new(2, 0), new(2, 2) }), 2.0);
Eq("kit dijkstra double", Kit.Dijkstra(0, n => n < 3 ? new[] { (n + 1, 0.5) } : [], 3).GoalDist, 1.5);
Eq("kit bfs not found", Kit.Bfs(0, n => n < 3 ? new[] { n + 1 } : [], n => n == 9).GoalDist, null);
Eq("kit memoize", Kit.MemoizeRec<int, long>((f, n) => n < 2 ? n : f(n - 1) + f(n - 2))(90), 2880067194370816120L);
Eq("kit grid get fallback", Kit.Grid("ab\n").Get(5, 5, '?'), '?');
Eq("kit point ops", (new Point(1, 2) + Dir.N) * 2, new Point(2, 2));
Eq("kit parse typed", Kit.Parse("{:d},{:w}", "-4,hi")!.Long(0) + Kit.Parse("{n:f}", "2.5")!.Double("n"), -1.5);
{
    var dm = new DefaultMap<string, List<int>>(() => []);
    dm["a"].Add(1); dm["a"].Add(2);
    Eq("kit defaultmap", dm["a"].Count, 2);
}
{
    var (c, o) = V(3);
    var g = Kit.Grid("ab\ncd\n");
    g.Show(c, "m", "Map");
    g[1, 0] = '#';
    Lines("kit show v3", Out(c, o),
        "{\"$adv\":\"view\",\"id\":\"m\",\"kind\":\"grid\",\"title\":\"Map\"}",
        "{\"$adv\":\"snapshot\",\"id\":\"m\",\"data\":{\"rows\":[\"ab\",\"cd\"]}}",
        "{\"$adv\":\"patch\",\"id\":\"m\",\"ops\":[{\"op\":\"set\",\"x\":1,\"y\":0,\"v\":\"#\"}]}");
}
{
    var (c, o) = V(2);
    var g = Kit.DigitGrid("12\n34\n");
    g.Show(c, "d");
    g.Set(0, 0, 9);
    c.Frame("f");
    var lines = Out(c, o);
    Check("kit show v2 snapshot at frame", lines.Length == 4 && lines[2] == "{\"$adv\":\"snapshot\",\"id\":\"d\",\"data\":{\"rows\":[\"92\",\"34\"]}}" && lines[3] == "{\"$adv\":\"frame\",\"label\":\"f\"}", string.Join("\n", lines));
}
{
    var (c, o) = V(1);
    var g = Kit.Grid("ab\n");
    Check("kit show v1 inert", !g.Show(c, "m").Enabled && g.View is null);
    var viz = new Viz(c, "m");
    Kit.Bfs(Point.Zero, p => g.Neighbors4(p), viz: viz);
    Eq("kit viz v1 silent", o.ToString(), "");
}
{
    var (c, o) = V(2);
    var g = Kit.Grid("S..\n.#.\n..E\n");
    g.Show(c, "m");
    var r = Kit.Bfs(g.Find('S')!.Value, p => g.Neighbors4(p).Where(q => g[q] != '#'), g.Find('E')!.Value, new Viz(c, "m"));
    var lines = Out(c, o);
    var frames = lines.Where(l => l.Contains("\"$adv\":\"frame\"")).ToArray();
    Eq("kit viz bfs dist", r.GoalDist, 4L);
    Check("kit viz bfs frames", frames.Length == 6 && frames[0].Contains("bfs depth 0") && frames[^1].Contains("\"path\""), string.Join("\n", frames));
    Check("kit viz path highlight", lines.Any(l => l.Contains("\"style\":\"path\"")), string.Join("\n", lines));
}
{
    var (c, o) = V(2);
    var viz = new Viz(c, "nope");
    Check("kit viz missing view warns", !viz.Enabled && Out(c, o).Any(l => l.Contains("no grid view")));
}

Console.WriteLine($"{passed} passed, {failures} failed");
return failures == 0 ? 0 : 1;

// A part whose own frame has no source line (like user code built without a PDB), throwing inside the SDK.
#line hidden
static object? HiddenPart(Input i, Ctx ctx)
{
    var l = new List<object>();
    l.Add(l);
    return Json.Encode(l);
}
#line default

// A dictionary that implements only the generic read-only interface (like F#'s Map).
sealed class RoDict(OrderedDictionary<int, string> d) : IReadOnlyDictionary<int, string>
{
    public string this[int key] => d[key];
    public IEnumerable<int> Keys => d.Keys;
    public IEnumerable<string> Values => d.Values;
    public int Count => d.Count;
    public bool ContainsKey(int key) => d.ContainsKey(key);
    public bool TryGetValue(int key, out string value) => d.TryGetValue(key, out value!);
    public IEnumerator<KeyValuePair<int, string>> GetEnumerator() => d.GetEnumerator();
    System.Collections.IEnumerator System.Collections.IEnumerable.GetEnumerator() => GetEnumerator();
}
