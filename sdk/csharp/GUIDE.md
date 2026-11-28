# sdk/csharp — guide

**Language version:** .NET 10 / C# 14, developed and tested with SDK 10.0.403 (runtime 10.0.14),
pinned in [`mise.csharp.toml`](../../mise.csharp.toml). The .NET 10 SDK is also the minimum: the
template is a *file-based app* (`dotnet run main.cs` with `#:project` directives), which older SDKs
cannot run.

**Purpose / where it fits:** the C# SDK for adv puzzle solutions (tier 3, `t2 = "full"`: the
protocol, every view kind with per-kind shadows, and the full kit of
[`sdk/spec/KIT.md`](../spec/KIT.md) with its instrumentation). It is a plain class library, [`Adv.csproj`](Adv.csproj) (assembly and
namespace `Adv`), standard library only, so C# file-based apps reference it directly and the .NET
guest languages (F#, VB.NET) can reference the same project. It speaks the protocol of
[`crates/adv-protocol/GUIDE.md`](../../crates/adv-protocol/GUIDE.md) and behaves like the Python SDK.

```csharp
#:project ../../../sdk/csharp/Adv.csproj
#:project ../../../lib/csharp/User.csproj
using Adv;
using static User.Helpers;

Solution.Run(Part1, Part2);

static object Part1(Input input, Ctx ctx)
{
    var lines = input.Lines();
    ctx.Log($"{lines.Length} lines");
    ctx.Value("lines", lines.Length);
    return Sum(lines.Select(l => l.Length));
}

static object Part2(Input input, Ctx ctx) => throw new NotImplementedException();
```

Run it by hand with `dotnet run main.cs -- --part 1 < input.txt`, which prints just the answer. adv
runs `dotnet run main.cs -- --event aoc --year 2025 --day 3 --part 1 --verbosity 1 --format ndjson
--input sample`.

## Wiring (how a solution finds the SDK and lib/csharp)
- `templates/csharp/main.cs.tmpl` starts with two directives,
  `#:project {{sdk_rel}}/sdk/csharp/Adv.csproj` and `#:project {{sdk_rel}}/lib/csharp/User.csproj`.
  `{{sdk_rel}}` is the solution-to-repo-root relative path, so solutions work at any depth and need
  no environment variables. `#:` directives must come before any code (comments may follow them).
- `dotnet run main.cs` builds a virtual project around main.cs, builds both referenced projects
  (incrementally: an edit to the SDK or to lib/csharp is picked up on the next run), and caches
  the result. A run takes about 1.5–2 s on this machine, recompiles included once
  the compiler server is warm; the very first build after a reboot takes several seconds more.
- **Build output stays out of the solution dir and the source tree.** The app's own output lives
  in dotnet's temp cache (keyed by the main.cs path, so it is unique per solution). The libraries'
  output goes to the gitignored `.adv/csharp/artifacts/` because
  [`Directory.Build.props`](Directory.Build.props) (and `lib/csharp/Directory.Build.props`) set
  `ArtifactsPath`; it has to be there rather than in the .csproj because it must be set before the
  SDK props are imported. Under `sdk/csharp` it is keyed by project name
  (`artifacts/Adv`, `artifacts/selftest.cs`, `artifacts/conformance.cs`): file-based apps in one
  directory tree otherwise share `bin/debug` and `obj/debug`, and `dotnet run` of one ran the
  other's stale build.
- The manifest builds with `[build] ["dotnet", "build", "main.cs", "-v", "q", "-nologo"]` under
  `lock = "dotnet"`, then runs `["dotnet", "run", "main.cs", "--no-build", "--"]`. The lock makes
  adv run one .NET build at a time, across adv processes too, because every C#/F# solution
  compiles the SDK and `lib/csharp` into the same `.adv/csharp/artifacts`. `--no-build` keeps the
  run from rebuilding outside the lock, and saves about 3 s per run. The `--` is essential:
  without it `dotnet run` would consume adv's `--verbosity` flag as its own MSBuild verbosity
  (adv rejects a `dotnet run` command without `--`). The env sets
  `DOTNET_NOLOGO`/`DOTNET_CLI_TELEMETRY_OPTOUT` so no first-run banner lands on stdout.
- Compile errors are printed by the build step (adv shows them as build output) with exit 1.

## Module map
| file | key items |
|---|---|
| [`src/Solution.cs`](src/Solution.cs) | `Solution.Run(part1, part2)` (exits the process), `Execute(args, …)` (returns the exit code), `RunWith(inv, text, …, out, err)` (testable core), `ExitOk/ExitError/ExitUsage/ExitNotImplemented`, `StackSize` |
| [`src/Invocation.cs`](src/Invocation.cs) | `Invocation` record (`Event`, `Year`, `Day`, `Part`, `Verbosity`, `Format`, `Input`, `Ndjson`, `IsSample`, `ToArgs`, `ToEnv`), `Invocation.Parse(args, env?)` (an exact port of `invocation.rs`), `InvocationException` |
| [`src/Ctx.cs`](src/Ctx.cs) | `Ctx`: `Log(msg)`, `Log(level, msg)`, `Trace/Debug/Info/Warn/Error`, `LogsOn`, `Value(name, v)`, `Progress(done, total?, label?)`, `Flush`, `Send(raw)`, `Verbosity`, `Part`, `IsSample`; `Viz`, `VizPatches`, `Frame(label?)`, `Frame(Func<string>)`, `Layout(root)`, view constructors `Grid`, `Array`, `Map`, `Tree`, `Graph`, `Code`, `Memory`, `Series`, `Text`, `Custom`, `FindView(id)`; `Ctx.ToStream`, `Ctx.Silent` |
| [`src/Views.cs`](src/Views.cs) | view handles `GridView`, `ArrayView`, `MapView`, `TreeView`, `GraphView`, `CodeView`, `MemoryView`, `SeriesView`, `TextView`, `CustomView` (one method per op of `views.rs`, plus `Snapshot`), base `View` / `View<TSelf>` (`Enabled`, `Id`, `Kind`, `Title`, `Prop`, `ClearHighlight(style?)`), `Style` (named style constants) |
| [`src/Layout.cs`](src/Layout.cs) | `Layout.View/HSplit/VSplit/Row/Column`, `LayoutNode.WithWeights` |
| [`src/Shadows.cs`](src/Shadows.cs) | internal per-kind mirrors (`GridShadow`, ...) and `Marks<T>` (the verbosity-2 snapshot machinery) |
| [`src/Emitter.cs`](src/Emitter.cs) | `Emitter` (message writing, gating, patch coalescing, lazy declaration, shadows/frames, 50 ms flush, 20 ms progress throttle, broken-pipe handling), `LogLevel`, `ProtocolVersion`, `SdkName` (settable static, default `DefaultSdkName` = `csharp/0.1.0`) |
| [`src/Json.cs`](src/Json.cs) | `Json.Encode(object?)`, `Json.Quote(string)`, `IJsonValue` (custom JSON form), `RawJson` (pre-encoded), `JsonBuilder` (one object written straight to a buffer): a reflection-free compact encoder |
| [`src/Input.cs`](src/Input.cs) | `Input` (`Text`, implicit conversion to `string`, and the kit's input functions as methods: `Lines/Blocks/Sections/Words/Chars/Ints/Uints/Floats/IntRows/Grid/DigitGrid/ParseLines`) |
| [`src/Kit.cs`](src/Kit.cs) | kit §1, `static partial class Kit`: `Lines`, `Blocks`/`Sections`, `Words`, `Chars`, `Ints`, `Uints`, `Floats`, `IntRows`, `Parse`, `ParseLines`; `Pattern` (compiled), `Parsed` (typed results), `PatternException` |
| [`src/Grid.cs`](src/Grid.cs) | `Grid<T>` (indexers, `Get/TryGet/GetWrap/Set/Fill/InBounds/Find/FindAll/Count/Neighbors4/Neighbors8/Positions/Items/Row/Col/Rows/Cols/Map/Transpose/RotateCw/RotateCcw/FlipH/FlipV/Copy/ToString/Show/View/Unlink`), `Kit.Grid`, `Kit.DigitGrid`, `Kit.ParseGrid`, `Kit.NewGrid` |
| [`src/Geom.cs`](src/Geom.cs) | `Point` (record struct, operators, `Manhattan`, `Neighbors4/8`, `Step`), `Dir` (struct `N/E/S/W`, `Delta`, `TurnLeft/TurnRight/Reverse`, `FromChar`, `TryFromChar`, `ToChar`, `Arrow`), `IPositioned`, `Kit.Manhattan`, `Kit.Dirs4/Dirs8` |
| [`src/Collections.cs`](src/Collections.cs) | `Counter<K>`, `DefaultMap<K, V>`, `Interval`, `IntervalSet`, `UnionFind` |
| [`src/Search.cs`](src/Search.cs) | `Kit.Bfs`, `Dfs`, `Dijkstra`, `AStar`, `FloodFill`, `Regions`, `TopoSort`; `SearchResult<T, TDist>`, `AStarResult<T, TCost>` |
| [`src/MathKit.cs`](src/MathKit.cs) | `Kit.Gcd`, `Lcm`, `Egcd`, `ModInv`, `Mod`, `ModPow`, `Crt`, `Shoelace`, `LatticePoints` (`LatticeCount`), `BinarySearch`, `FindCycle`, `NthState`, `Memoize`, `MemoizeRec`, `Combinations`, `Permutations` |
| [`src/Viz.cs`](src/Viz.cs) | `Viz` (search instrumentation, KIT.md §4: `new Viz(ctx, "map", every: 1, pos: null)`, `DefaultPos`) |
| [`conformance.cs`](conformance.cs) | the kit conformance runner (a file-based app, `dotnet run sdk/csharp/conformance.cs`) |
| [`probe/main.cs.tmpl`](probe/main.cs.tmpl) | the protocol probe (`sdk/spec/PROBE.md`) |
| [`tests/selftest.cs`](tests/selftest.cs) | unit tests of invocation parsing, JSON, `Lines`, `RunWith`, views and kit instrumentation (a file-based app) |

## Behavior
- **Invocation:** `--flag value` / `--flag=value`, last wins, a trailing flag without a value is
  absent, unknown flags ignored, `ADV_*` env fallback, `--year`/`--day` default to 0. A bad value
  prints `adv: invalid value 'x' for --part` on stderr and exits 2.
- **I/O:** stdin is read fully as UTF-8 (invalid bytes become U+FFFD, a BOM is dropped). `Run`
  replaces `Console.Out`/`Console.Error` with UTF-8 writers (`\n` newlines; stdout buffered, flushed
  every 50 ms and at the end), so a solution's `Console.WriteLine` interleaves correctly with SDK
  messages and shows up as a log line. The Windows console code page is irrelevant.
- **Culture:** `Run` sets the invariant culture (also as the default for new threads), so
  `$"{1.5}"` is always `1.5` and answers never depend on the machine's locale.
- **Answer:** `Convert.ToString(result, InvariantCulture)`. Return `object` from the part functions
  (a lambda `(input, ctx) => 42` works as is; a method group needs the `object` return type).
- **Errors:** an exception gives an `error` message `part 1 threw InvalidOperationException:
  probe failure (at main.cs:15)` (the innermost frame with source info outside the SDK's own
  `sdk/csharp/src`; no location when there is no such frame), the full stack trace on
  stderr, and exit 1. A `null` result is exit 1 too. `NotImplementedException` (or a missing part)
  is exit 3, an unknown part exit 2. `TargetInvocationException` and single-inner
  `AggregateException` are unwrapped.
- **Gating:** verbosity 0 sends only `hello` and the answer; ≥ 1 adds `log`, `value`, `progress`.
  In plain format logs go to stderr (`[warn] ` prefixes for non-info levels) and values/progress are
  dropped, so stdout carries only the answer.
- **Views (tier 2, full):** a port of `_emit.py`/`_views.py`. `ctx.Grid("map", rows)` etc. return
  a handle; below verbosity 2 (or in plain format) it is an inert shared handle (`Enabled ==
  false`) whose methods return after one null check, so view calls can stay in the solution.
  Builders (`Title`, `Prop`, `Palette`, `CellWidth`, `Rulers`, `Sorted`, `Directed`, `Radix`,
  `Width`) return the handle and are free: views are declared lazily (`view` + `snapshot` right
  before the next output). Consecutive ops of one view are coalesced into one `patch` line (max
  1024 ops); any other message closes it. At verbosity 3 every op is sent; at 2 every op updates
  the view's shadow and `Frame()` sends one snapshot per changed view plus a patch re-applying
  the sticky decorations (highlights, markers, pointers, annotations), or only a decorations
  patch when nothing but decorations changed. The end of the part sends the changed views without
  a frame. Ops: grid `Set/SetMany/Fill/Resize/Highlight/Marker/ClearMarkers`, array
  `Set/Push/Pop/Insert/Remove/Swap/Pointer/Highlight`, map `Set/Delete/Clear/Update/Highlight`,
  tree `AddNode/SetLabel/Remove/Highlight`, graph `AddNode/AddEdge/RemoveNode/RemoveEdge/
  SetLabel/Highlight(Nodes|Edges)`, code `Pc/EditLine/InsertLine/DeleteLine/Annotate/Highlight`,
  memory `Set/Pointer/Highlight`, series `Push/Clear`, text `Set/Append`, custom `Op`; every kind
  has `ClearHighlight(style?)` and `Snapshot(...)`.
  ```csharp
  var g = ctx.Grid("map", input.Lines()).Title("Map").Palette("#", "#666666");
  g.Set(x, y, '@');
  g.Highlight([(x, y)], Style.Frontier);
  ctx.Frame($"step {i}");
  ctx.Layout(Layout.Row("map", Layout.Column("regs", "stack")));
  ```
- **.NET guests (F#, VB.NET):** the view API is plain classes, methods and optional parameters
  (no extension methods, no C#-only syntax needed). Points are `(int X, int Y)` value tuples
  (`struct (x, y)` in F#), edges `(string, string)`; `Layout.Row` takes `params object[]` of view
  ids, handles or nodes. A guest sets `Emitter.SdkName` (e.g. `"fsharp/0.1.0"`) before
  `Solution.Run` to name itself in `hello`.
- **Deep recursion:** the part runs on a thread with a 1 GiB stack (256 MiB on 32-bit), enough for
  about a million frames of a simple recursive function.
- **JSON:** `Value` accepts primitives, `BigInteger`, `Int128`, strings, enums, dictionaries
  (non-generic `IDictionary`, and any generic `IDictionary<K,V>` / `IReadOnlyDictionary<K,V>` such
  as F# `Map` and `dict`: an object in iteration order, keys as invariant strings), tuples, any
  `IEnumerable`, `JsonNode`/`JsonElement` and `IJsonValue`; non-finite floats become `null`;
  anything else is its invariant string. Kit values encode naturally: `Point` → `[x, y]`, `Dir` →
  `"E"`, `Interval` → `[lo, hi]`, `Parsed` → list or object.

## The kit (tier 3)
A PascalCase port of [`sdk/spec/KIT.md`](../spec/KIT.md): plain static methods on
`static partial class Kit` plus ordinary classes and structs, so `using static Adv.Kit;` in C# and
`open type Adv.Kit` in F# bring it all in. Every API has a static or instance form (no
extension-method-only calls); callbacks are `Func<...>`; points are `Point`, which converts
implicitly to and from the `(int X, int Y)` tuples of the view API.
```csharp
var g = input.Grid();                                     // Grid<char>
g.Show(ctx, "map");                                       // view; later g[p] = '#' patches it
var s = g.Find('S')!.Value;
var r = Bfs(s, p => g.Neighbors4(p).Where(q => g[q] != '#'), g.Find('E')!.Value, new Viz(ctx, "map"));
long steps = r.GoalDist ?? -1;                            // r.Path, r.Dist, r.Found
var dg = input.DigitGrid();                               // Grid<int>; Dijkstra infers the cost type (int)
var risk = Dijkstra(Point.Zero, p => dg.Neighbors4(p).Select(q => (q, dg[q])), new Point(dg.Width - 1, dg.Height - 1)).GoalDist;
var count = MemoizeRec<string, long>((self, n) => n == "out" ? 1 : adj[n].Sum(self));
foreach (var rec in input.ParseLines("{name:w} can fly {speed:d}")) Use(rec!.Str("name"), rec.Long("speed"));
```
- **Integers** are `long` (`Ints`, `IntRows`, `{:d}`, `Interval`, `Gcd`/`Lcm`/`Crt`, BFS distances).
  Grid coordinates are `int` (`Point`), like the view API. `Lcm` throws `OverflowException` past
  64 bits; `Crt`, `Shoelace` and `LatticePoints` use 128-bit intermediates.
- **Grids:** `Kit.Grid(text)` is a `Grid<char>` (UTF-16 code units; AoC input is ASCII). Cells
  are stored row-major in one array (`Cells`). `g[x, y]` / `g[p]` throw outside the grid;
  `Get(x, y, fallback = default)` and `TryGet` don't (C# has no `T?` for unconstrained generics, so
  "none outside" is a fallback value or a `bool`).
- **Searches** are generic over the node type (`where T : notnull`, hashed with the default
  equality: `Point`, value tuples like `(Point, Dir)`, records, strings). The goal is a predicate
  or a node (overloads). `Dijkstra`/`AStar` are generic over the cost (`INumber<TCost>`: `int`,
  `long`, `double`, ...), inferred from the neighbors lambda; `GoalDist` is `TDist?` (null when no
  goal). `AStar` returns null when unreachable. `TopoSort` breaks ties by the smallest node
  (ordinal for strings); `Counter.MostCommon` sorts by count, then key (ordinal for strings).
- **Parse** returns `Parsed?`: values are `long` (`{:d}`), `double` (`{:f}`) or `string`, read by
  position (`r.Long(0)`, `r[1]`) or by name for named patterns (`r.Long("speed")`); `null` when the
  line doesn't match. Patterns compile once (cached, or `new Pattern(p).Match(s)`).
- **Memoize:** `Memoize(f)` wraps a `Func<A, R>` (assign the result to a variable the lambda
  recurses through), `MemoizeRec((self, a) => ...)` passes the memoized function in. Use a tuple
  or record for several arguments.
- **Combinations/Permutations** are lazy `IEnumerable<T[]>` in itertools order.
- **Instrumentation (KIT.md §4):** `grid.Show(ctx, id, title)` declares the view and links it, so
  `Set`/`Fill`/indexer writes patch it (an op per write at verbosity 3; at 2 the shadow is
  re-sent at the next `ctx.Frame()`). `Bfs`, `Dijkstra`, `AStar` and `FloodFill` take
  `viz: new Viz(ctx, "map", every: N)`: they highlight `frontier`/`visited`/`path` and end a frame
  per BFS layer or per N pops. Node positions come from `Viz.DefaultPos` (a `Point`, an `(int, int)`,
  an `IPositioned`, or a tuple whose first item is one); pass `pos:` for other node types. Below
  verbosity 2 `Show` returns the inert handle and `Viz` is disabled, so the searches pay one null
  check per step.

## Testing
- `MISE_ENV=csharp mise exec -- cargo xtask lang-check csharp`: the protocol probe through adv's
  real runner, plus the template stub.
- `MISE_ENV=csharp mise exec -- dotnet run sdk/csharp/tests/selftest.cs` (from the repo root):
  unit tests, no test framework (standard library only): invocation, JSON, `Lines`, `RunWith`,
  the settable SDK name, the error locator, and the views (exact NDJSON at verbosity 1/2/3,
  coalescing and the 1024-op limit, verbosity-2 decorations, re-declaration, every kind's
  snapshot, layout, inert handles), generic-dictionary JSON, and the kit API shapes and
  instrumentation (`Show` at verbosity 1/2/3, BFS `Viz` frames and path, missing-view warning).
  Prints `N passed, 0 failed` (93 now).
- `MISE_ENV=csharp mise exec -- cargo xtask sdk-test csharp` (or `dotnet run
  sdk/csharp/conformance.cs`, `-q` for failures only): the kit conformance cases of
  `sdk/spec/kit/*.json` (92 now). `ADV_CONFORMANCE_TRACE=1` prints exception stack traces.

## Known limitations
- A real stack overflow cannot be caught in .NET: the process dies (exit code `0xC00000FD` on
  Windows) without an `error` message. The 1 GiB stack makes this rare.
- Builds through adv are serialized by the `dotnet` lock. Building by hand (`dotnet run main.cs`)
  while adv builds another .NET solution is not covered, and could collide in the shared
  `.adv/csharp/artifacts`. Rerun if that happens.
- `Ctx` is not thread-safe; log from the thread that runs the part.
- Kit grids from `Kit.Grid` hold UTF-16 `char`s: a non-BMP character takes two cells (`Kit.Chars`
  does split per Unicode scalar). `Grid.Get` outside the grid returns a fallback (default
  `default(T)`) instead of null; use `TryGet` to tell the cases apart.
- `Memoize`, `Counter`, `DefaultMap` and the searches are not thread-safe.
- View values (array items, map values, custom data) are kept by reference in the shadows; a
  mutable object changed after it was pushed shows its state at the next snapshot (as in Python).
- Grid rows are split into cells per Unicode scalar (rune), not per grapheme cluster.
- `Emitter.SdkName` is process-wide static state (set once at startup).
