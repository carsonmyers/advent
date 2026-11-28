#:project Adv.csproj
// Kit conformance runner: executes every case in $ADV_SPEC_DIR/*.json (default sdk/spec/kit)
// against the C# kit and prints PASS/FAIL per case plus a summary (sdk/spec/GUIDE.md).
//
// Run from the repo root: dotnet run sdk/csharp/conformance.cs (what `cargo xtask sdk-test csharp`
// does). `-q` prints only failures. Exits 1 on any failure, including an unknown adapter.
// System.Text.Json parses the case files; results are encoded with the SDK's own Json.Encode and
// compared as JSON.
using System.Globalization;
using System.Runtime.CompilerServices;
using System.Text.Json.Nodes;
using Adv;

CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;
Console.OutputEncoding = new System.Text.UTF8Encoding(false);

bool verbose = !args.Contains("-q");
string dir = Environment.GetEnvironmentVariable("ADV_SPEC_DIR") is { Length: > 0 } d
    ? d
    : Path.GetFullPath(Path.Combine(Here(), "..", "spec", "kit"));
var files = Directory.Exists(dir) ? Directory.GetFiles(dir, "*.json").OrderBy(f => f, StringComparer.Ordinal).ToArray() : [];
if (files.Length == 0)
{
    Console.Error.WriteLine($"no spec files in {dir}");
    return 1;
}

int passed = 0, failed = 0;
foreach (var path in files)
{
    var suite = JsonNode.Parse(File.ReadAllText(path))!;
    string name = (string?)suite["suite"] ?? Path.GetFileName(path);
    foreach (var c in suite["cases"]!.AsArray())
    {
        string label = $"{name}/{(string)c!["name"]!}";
        var expect = c["expect"];
        JsonNode? got;
        try
        {
            var a = c["args"] as JsonObject ?? new JsonObject();
            var result = Adapters.Run((string)c["fn"]!, (string?)c["input"] ?? "", a);
            got = JsonNode.Parse(Json.Encode(result));
        }
        catch (UnknownAdapterException e)
        {
            failed++;
            Console.WriteLine($"FAIL {label}: {e.Message}");
            continue;
        }
        catch (Exception e)
        {
            failed++;
            Console.WriteLine($"FAIL {label}: expected {Str(expect)} got exception {e.GetType().Name}: {e.Message}");
            if (Environment.GetEnvironmentVariable("ADV_CONFORMANCE_TRACE") is { Length: > 0 }) Console.Error.WriteLine(e);
            continue;
        }
        if (Same(expect, got))
        {
            passed++;
            if (verbose) Console.WriteLine($"PASS {label}");
        }
        else
        {
            failed++;
            Console.WriteLine($"FAIL {label}: expected {Str(expect)} got {Str(got)}");
        }
    }
}
Console.WriteLine($"csharp kit conformance: {passed} passed, {failed} failed");
return failed == 0 ? 0 : 1;

static string Here([CallerFilePath] string p = "") => Path.GetDirectoryName(p)!;

static string Str(JsonNode? n) => n is null ? "null" : n.ToJsonString();

// Deep equality: numbers numerically (floats within 1e-9 abs/rel), object key order ignored.
static bool Same(JsonNode? a, JsonNode? b)
{
    if (a is null || b is null) return a is null && b is null;
    switch (a)
    {
        case JsonArray xa:
            if (b is not JsonArray xb || xa.Count != xb.Count) return false;
            for (int i = 0; i < xa.Count; i++)
                if (!Same(xa[i], xb[i])) return false;
            return true;
        case JsonObject oa:
            if (b is not JsonObject ob || oa.Count != ob.Count) return false;
            foreach (var (k, v) in oa)
                if (!ob.TryGetPropertyValue(k, out var w) || !Same(v, w)) return false;
            return true;
        case JsonValue va:
            if (b is not JsonValue vb) return false;
            var ka = va.GetValueKind();
            var kb = vb.GetValueKind();
            if (ka == System.Text.Json.JsonValueKind.Number && kb == System.Text.Json.JsonValueKind.Number)
            {
                if (va.TryGetValue(out long la) && vb.TryGetValue(out long lb)) return la == lb;
                double da = va.GetValue<double>(), db = vb.GetValue<double>();
                double diff = Math.Abs(da - db);
                return diff <= 1e-9 || diff <= 1e-9 * Math.Max(Math.Abs(da), Math.Abs(db));
            }
            return ka == kb && va.ToJsonString() == vb.ToJsonString();
    }
    return false;
}

sealed class UnknownAdapterException(string fn) : Exception($"unknown adapter '{fn}'");

static class Adapters
{
    static long L(JsonObject a, string k) => (long)a[k]!;
    static int I(JsonObject a, string k) => (int)a[k]!;
    static string S(JsonObject a, string k) => (string)a[k]!;
    static char C(JsonObject a, string k) => S(a, k)[0];
    static Point P(JsonNode n) => new((int)n[0]!, (int)n[1]!);
    static Interval Iv(JsonNode n) => new((long)n[0]!, (long)n[1]!);
    static List<long> Longs(JsonNode n) => n.AsArray().Select(x => (long)x!).ToList();
    static List<(long X, long Y)> LPoints(JsonNode n) => n.AsArray().Select(x => ((long)x![0]!, (long)x[1]!)).ToList();
    static List<(string, string)> Edges(JsonNode n) => n.AsArray().Select(e => ((string)e![0]!, (string)e[1]!)).ToList();

    static Dictionary<string, List<string>> Adjacency(JsonNode edges)
    {
        var adj = new DefaultMap<string, List<string>>(() => []);
        foreach (var (a, b) in Edges(edges)) adj[a].Add(b);
        return adj;
    }

    // The JSON scalar of a case arg (a number, string, bool or null), for heterogeneous item lists.
    static object? Scalar(JsonNode? n) => n switch
    {
        null => null,
        JsonValue v when v.TryGetValue(out long l) => l,
        JsonValue v when v.TryGetValue(out double f) => f,
        JsonValue v when v.TryGetValue(out bool b) => b,
        JsonValue v => (string)v!,
        _ => throw new ArgumentException("not a scalar"),
    };

    static (Grid<char> G, Point Start, Point? Goal, Func<Point, IEnumerable<Point>> Nbrs) GridSearch(string inp, JsonObject a)
    {
        var g = Kit.Grid(inp);
        var start = g.Find(C(a, "start")) ?? throw new ArgumentException("no start");
        Point? goal = a.ContainsKey("goal") ? g.Find(C(a, "goal")) : null;
        char wall = C(a, "wall");
        return (g, start, goal, p => g.Neighbors4(p).Where(q => g[q] != wall));
    }

    public static object? Run(string fn, string inp, JsonObject a)
    {
        Grid<char> G() => Kit.Grid(inp);
        switch (fn)
        {
            case "lines": return Kit.Lines(inp);
            case "blocks": return Kit.Blocks(inp);
            case "words": return Kit.Words(inp);
            case "chars": return Kit.Chars(inp);
            case "ints": return Kit.Ints(inp);
            case "uints": return Kit.Uints(inp);
            case "floats": return Kit.Floats(inp);
            case "int_rows": return Kit.IntRows(inp);
            case "parse": return Kit.Parse(S(a, "pattern"), inp);
            case "parse_lines": return Kit.ParseLines(S(a, "pattern"), inp);
            case "grid_dims": { var g = G(); return new[] { g.Width, g.Height }; }
            case "grid_to_string": return G().ToString();
            case "grid_get": return G().TryGet(I(a, "x"), I(a, "y"), out var c) ? c : null;
            case "grid_get_wrap": return G().GetWrap(I(a, "x"), I(a, "y"));
            case "grid_find": return G().Find(C(a, "v"));
            case "grid_find_all": return G().FindAll(C(a, "v"));
            case "grid_count": return G().Count(C(a, "v"));
            case "grid_neighbors4": return G().Neighbors4(I(a, "x"), I(a, "y"));
            case "grid_neighbors8": return G().Neighbors8(I(a, "x"), I(a, "y"));
            case "grid_transpose": return G().Transpose().ToString();
            case "grid_rotate_cw": return G().RotateCw().ToString();
            case "grid_rotate_ccw": return G().RotateCcw().ToString();
            case "grid_rows": return G().Rows();
            case "grid_cols": return G().Cols();
            case "grid_set": { var g = G(); g.Set(I(a, "x"), I(a, "y"), C(a, "v")); return g.ToString(); }
            case "digit_grid": return Kit.DigitGrid(inp).Rows();
            case "manhattan": return Kit.Manhattan(P(a["a"]!), P(a["b"]!));
            case "dir_delta": return Dir.FromChar(S(a, "c")).Delta;
            case "dir_turn":
            {
                var d = Dir.FromChar(S(a, "c"));
                d = S(a, "turn") switch
                {
                    "left" => d.TurnLeft(),
                    "right" => d.TurnRight(),
                    "reverse" => d.Reverse(),
                    var t => throw new ArgumentException($"bad turn '{t}'"),
                };
                return d.ToChar();
            }
            case "dir_arrow": return Dir.FromChar(S(a, "c")).Arrow();
            case "point_neighbors4": return P(a["p"]!).Neighbors4();
            case "point_sort": { var ps = a["points"]!.AsArray().Select(p => P(p!)).ToList(); ps.Sort(); return ps; }
            case "counter_most_common": return new Counter<string>(Kit.Words(inp)).MostCommon();
            case "interval_merge": return Interval.Merge(LPoints(a["intervals"]!).Select(t => (Interval)t));
            case "interval_total": return Interval.Merge(LPoints(a["intervals"]!).Select(t => (Interval)t)).Sum(i => i.Len);
            case "interval_intersect": return Iv(a["a"]!).Intersect(Iv(a["b"]!));
            case "interval_len": return Iv(a["a"]!).Len;
            case "intervalset_ops":
            {
                var s = new IntervalSet();
                foreach (var op in a["ops"]!.AsArray())
                {
                    long lo = (long)op![1]!, hi = (long)op[2]!;
                    switch ((string)op[0]!)
                    {
                        case "add": s.Add(lo, hi); break;
                        case "remove": s.Remove(lo, hi); break;
                        case var o: throw new ArgumentException($"bad op '{o}'");
                    }
                }
                return new Dictionary<string, object> { ["intervals"] = s.Intervals, ["total"] = s.Total() };
            }
            case "union_find":
            {
                var uf = new UnionFind(I(a, "n"));
                var merges = a["unions"]!.AsArray().Select(u => uf.Union((int)u![0]!, (int)u[1]!)).ToList();
                return new Dictionary<string, object> { ["groups"] = uf.Groups, ["sizes"] = uf.GroupSizes(), ["merges"] = merges };
            }
            case "bfs_grid":
            {
                var (_, start, goal, nbrs) = GridSearch(inp, a);
                if (goal is not Point gp) throw new ArgumentException("no goal");
                var r = Kit.Bfs(start, nbrs, gp);
                return r.Found ? new Dictionary<string, object> { ["dist"] = r.GoalDist!, ["path_len"] = r.Path!.Count } : null;
            }
            case "bfs_reachable":
            {
                var (_, start, _, nbrs) = GridSearch(inp, a);
                return Kit.Bfs(start, nbrs).Dist.Count;
            }
            case "dfs_order":
            {
                var adj = Adjacency(a["edges"]!);
                return Kit.Dfs(S(a, "start"), n => adj.GetValueOrDefault(n) ?? []);
            }
            case "dijkstra_digits":
            {
                var g = Kit.DigitGrid(inp);
                var goal = new Point(g.Width - 1, g.Height - 1);
                return Kit.Dijkstra(Point.Zero, p => g.Neighbors4(p).Select(q => (q, g[q])), goal).GoalDist;
            }
            case "astar_grid":
            {
                var (_, start, goal, nbrs) = GridSearch(inp, a);
                if (goal is not Point gp) throw new ArgumentException("no goal");
                return Kit.AStar(start, p => nbrs(p).Select(q => (q, 1)), p => p.Manhattan(gp), gp)?.Cost;
            }
            case "flood_fill_size": return Kit.FloodFill(G(), new Point(I(a, "x"), I(a, "y"))).Count;
            case "regions_sizes": return Kit.Regions(G()).Select(r => r.Count).OrderByDescending(n => n).ToList();
            case "topo_sort":
                return Kit.TopoSort(a["nodes"]!.AsArray().Select(n => (string)n!), Edges(a["edges"]!));
            case "find_cycle_lcg":
            {
                long mul = L(a, "mul"), add = L(a, "add"), mod = L(a, "mod");
                Func<long, long> step = x => (x * mul + add) % mod;
                var (mu, lam) = Kit.FindCycle(L(a, "start"), step);
                return new Dictionary<string, object> { ["mu"] = mu, ["lambda"] = lam, ["nth"] = Kit.NthState(L(a, "start"), step, L(a, "n")) };
            }
            case "gcd": return Kit.Gcd(L(a, "a"), L(a, "b"));
            case "lcm": return Kit.Lcm(Longs(a["values"]!));
            case "crt":
            {
                var r = Kit.Crt(Longs(a["residues"]!), Longs(a["moduli"]!));
                return r is { } t ? new[] { t.X, t.M } : null;
            }
            case "shoelace": return Kit.Shoelace(LPoints(a["points"]!));
            case "lattice_points":
            {
                var r = Kit.LatticePoints(LPoints(a["points"]!));
                return new Dictionary<string, object> { ["interior"] = r.Interior, ["boundary"] = r.Boundary };
            }
            case "combinations": return Kit.Combinations(a["items"]!.AsArray().Select(Scalar), I(a, "k")).ToList();
            case "permutations": return Kit.Permutations(a["items"]!.AsArray().Select(Scalar)).ToList();
            case "binary_search_square":
            {
                long t = L(a, "threshold");
                return Kit.BinarySearch(L(a, "lo"), L(a, "hi"), x => x * x >= t);
            }
            case "count_paths_dag":
            {
                var adj = Adjacency(a["edges"]!);
                string to = S(a, "to");
                var count = Kit.MemoizeRec<string, long>((self, n) =>
                    n == to ? 1 : (adj.GetValueOrDefault(n) ?? []).Sum(self));
                return count(S(a, "from"));
            }
            default:
                throw new UnknownAdapterException(fn);
        }
    }
}
