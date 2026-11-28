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

Console.WriteLine($"{passed} passed, {failures} failed");
return failures == 0 ? 0 : 1;
