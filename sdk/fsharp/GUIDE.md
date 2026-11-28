# sdk/fsharp — guide

**Language version:** F# 10 (FSharp.Core 10.1.403), from the .NET 10 SDK 10.0.403 (runtime
10.0.14), pinned in [`mise.fsharp.toml`](../../mise.fsharp.toml) to the same version as the host's
`mise.csharp.toml`. The .NET 10 SDK is also the minimum, because the host C# SDK targets `net10.0`.

**Purpose / where it fits:** the F# SDK for adv puzzle solutions, tier 3 (`t2 = "full"`: the
protocol, every view kind with the host's verbosity-2 shadows, and the full kit of
[`sdk/spec/KIT.md`](../spec/KIT.md) with its instrumentation). F# is a
*guest* of the C# SDK ([`sdk/csharp/GUIDE.md`](../csharp/GUIDE.md)): the C# library
`sdk/csharp/Adv.csproj` speaks the protocol (invocation, NDJSON, gating, errors, big-stack thread,
UTF-8 console, invariant culture, views, frames, layout) and implements the kit, and this
directory adds an idiomatic F# layer, [`Adv.FSharp.fsproj`](Adv.FSharp.fsproj): `run`, view
helpers and a curried, pipeline-friendly kit facade. Everything is in namespace `Adv`, so
`open Adv` brings in the C# types (`Input`, `Ctx`, `Grid<'T>`, `Point`, `Dir`, ...) and the F#
functions and modules together.
Standard library only (FSharp.Core ships with the .NET SDK, in its offline `library-packs`).

```fsharp
open Adv
open User

let part1 (input: Input) (ctx: Ctx) =
    let ls = lines input
    ctx.Logf "%d lines" ls.Length
    ctx.Value("lines", ls.Length)
    Helpers.sum (ls |> Seq.map String.length)

let part2 (input: Input) (ctx: Ctx) : int = notImplemented ()

run part1 part2
```

Run it by hand from the solution dir with `dotnet run -- --part 1 < input.txt`, which prints just
the answer. adv runs `dotnet run --project solution.fsproj -- --event aoc --year 2025 --day 3
--part 1 --verbosity 1 --format ndjson --input sample`.

## Wiring (how a solution finds the SDK and lib/fsharp)
Each solution has a small project file, `solution.fsproj` (from
[`templates/fsharp/solution.fsproj.tmpl`](../../templates/fsharp/solution.fsproj.tmpl)), with two
`ProjectReference`s: `{{sdk_rel}}/sdk/fsharp/Adv.FSharp.fsproj` (which references
`sdk/csharp/Adv.csproj` in turn) and `{{sdk_rel}}/lib/fsharp/User.fsproj`. `{{sdk_rel}}` is the
solution-to-repo-root relative path, so solutions work at any depth with no environment variables.

Why a project and not `dotnet fsi main.fsx` with `#r` on the built DLL (the catalog's other option):
- **It rebuilds when the SDK or lib changes.** `dotnet run` builds the project graph
  incrementally, so an edit to `sdk/fsharp`, `sdk/csharp` or `lib/fsharp` is picked up on the next
  run (checked: editing `lib/fsharp/Helpers.fs` changed the probe's `lib=` on the next run).
  `#r` only loads a DLL that something else must have built and kept current; fsi cannot
  reference a project, so it would need a separate `[build]` step running `dotnet build` on
  the SDK every run (about as slow as `dotnet run` itself) plus fsi's own startup and compile.
- **Same speed or faster.** An unchanged solution starts in about 2 s (MSBuild's up-to-date check
  plus the run); after an edit, about 4 s. fsi recompiles the script on every run.
- **Real compiled code** (optimized, with tail calls), not a script, for CPU-heavy puzzles.

**Build output stays out of the solution dir and the source tree.** `solution.fsproj` sets
`ArtifactsPath` to `{{sdk_rel}}/.adv/fsharp/solutions/<event>_<year>_<day2>_<name_snake>` (unique
per solution, so solutions build in parallel). ArtifactsPath must be set before `Microsoft.NET.Sdk`
is imported, so the template imports `Sdk.props`/`Sdk.targets` explicitly instead of
`<Project Sdk="...">`; that keeps the solution dir free of a `Directory.Build.props`. The SDK and
lib build into the shared `.adv/fsharp/artifacts` through their own `Directory.Build.props` (and
the C# SDK into `.adv/csharp/artifacts`). The solution dir holds only `adv.toml`, `solution.fsproj`
and `main.fs`. [`Directory.Build.props`](Directory.Build.props) keys the output by project name
(`.adv/fsharp/artifacts/Adv.FSharp`, `.adv/fsharp/artifacts/Conformance`), so the SDK and the
conformance runner never share `bin`/`obj` (the C# SDK hit a real collision there).

The manifest builds with `[build] ["dotnet", "build", "solution.fsproj", "-v", "q", "-nologo"]`
under `lock = "dotnet"`, the same lock as C#, because both compile `sdk/csharp` into one shared
output folder. It then runs `["dotnet", "run", "--project", "solution.fsproj", "--no-build", "--"]`.
The `--` is essential: without it `dotnet run` would take adv's `--verbosity` flag for its own
(adv rejects a `dotnet run` command without `--`). The env sets
`DOTNET_NOLOGO`/`DOTNET_CLI_TELEMETRY_OPTOUT` so no first-run banner lands on stdout. A compile
error is printed by the build step (adv shows it as build output) with exit 1. More source
files go into `solution.fsproj` *above* `main.fs` (F# compiles in order).

## Module map
| file | key items |
|---|---|
| [`src/Adv.fs`](src/Adv.fs) | `[<AutoOpen>] module Adv.FSharp`: `run part1 part2` (exits), `run1 part1`, `execute args part1 part2` (returns the exit code), `runWith inv text part1 part2 out err` (testable core), `text`, `notImplemented ()`, `todo msg`, `toPart`; `Ctx` extensions `Logf`/`Debugf`/`Warnf`; `NoAnswerException`; `Version`, `SdkName` (`fsharp/0.1.0`, set on the host's `Emitter.SdkName` by `run`/`run1`/`execute`) |
| [`src/Views.fs`](src/Views.fs) | `[<AutoOpen>] module Adv.FSharpViews`: `frame ctx label`, `frameWith ctx (fun () -> label)`, `layout ctx root`, `jsonObj fields`; F#-tuple overloads (extension members) `ctx.Grid(id, 'T[] seq / 'T list seq)`, `ctx.Map(id, (k * v) seq)`, `ctx.Tree(id, (id * label * parent option) seq)`, `ctx.Custom(kind, id, (string * obj) seq, ?data, ?title)`, `GridView.Set((x, y), v)/SetMany/Highlight/Palette/Snapshot`, `MapView.Update/Snapshot`, `TreeView.Snapshot`, `GraphView.Highlight/HighlightEdges/Snapshot`, `SeriesView.Snapshot`, `CustomView.Op` |
| [`src/Kit.fs`](src/Kit.fs) | the kit facade. `[<AutoOpen>] module Adv.FSharpKit`: input `lines`, `blocks`/`sections`, `words`, `chars`, `ints`, `uints`, `floats`, `intRows`, `grid`, `digitGrid`, `parseGrid f`, `parse pattern`, `parseLines pattern` (each on an `Input` or a `string`), active patterns `(\|Parse\|_\|) pattern` and `(\|XY\|)`; `manhattan`, `dirs4`, `dirs8`; searches `bfs`/`bfsTo goal`/`bfsUntil pred`, `dfs`, `dijkstra`/`dijkstraTo`/`dijkstraUntil`, `astar h goal`/`astarUntil h pred`, `floodFill`/`floodFillBy same`, `regions`, `topoSort edges`; `findCycle`, `nthState`, `binarySearch`, `memoize`, `memoizeRec`, `combinations k`, `permutations`; `gcd`, `lcm`, `egcd`, `modInv`, `modulo`, `modPow`, `crt`, `shoelace`, `latticePoints`. Record `Search<'T, 'D>` (`Start`, `Dist`, `Prev`, `Goal`, `GoalDist`, `Path`) and module `Search` (`distTo`, `pathTo`). Modules `Grid` (`ofText`, `digits`, `parse`, `create`, `init`, `width`, `height`, `inBounds`, `get`, `tryGet`, `getOr`, `getWrap`, `set`, `fill`, `find`, `tryFind`, `tryFindBy`, `findAll`, `findAllBy`, `count`, `countBy`, `neighbors4`, `neighbors8`, `positions`, `items`, `row`, `col`, `rows`, `cols`, `map`, `mapi`, `transpose`, `rotateCw`, `rotateCcw`, `flipH`, `flipV`, `copy`, `toString`, `show`), `Point` (`zero`, `create`, `ofTuple`, `toTuple`, `x`, `y`, `manhattan`, `neighbors4`, `neighbors8`, `step`, `stepN`), `Dir` (`all`, `ofChar`, `tryOfChar`, `delta`, `turnLeft`, `turnRight`, `reverse`, `toChar`, `arrow`), `Counter` (`empty`, `ofSeq`, `add`, `addN`, `get`, `total`, `mostCommon`), `DefaultMap` (`create`, `createBy`), `Interval` (`create`, `ofTuple`, `toTuple`, `len`, `contains`, `intersect`, `merge`), `IntervalSet` (`empty`, `ofSeq`, `add`, `remove`, `contains`, `total`, `intervals`), `UnionFind` (`create`, `find`, `union`, `same`, `size`, `groups`, `groupSizes`, `members`), `Viz` (`create`, `every`, and the instrumented `bfs`/`bfsTo`/`bfsUntil`/`dijkstra*`/`astar*`/`floodFill*` taking the `Viz` first) |
| [`Adv.FSharp.fsproj`](Adv.FSharp.fsproj) | the library project (references `../csharp/Adv.csproj`) |
| [`conformance/`](conformance/Conformance.fs) | the kit conformance runner, an F# console project (`Conformance.fsproj`) that calls the kit through the facade |
| [`probe/main.fs.tmpl`](probe/main.fs.tmpl) | the protocol probe (`sdk/spec/PROBE.md`) |
| C# host: `Input`, `Ctx`, `Solution`, `Invocation`, `Json`, the view handles (`GridView`, ...), `Style`, `Layout`, `Emitter`; kit types `Kit`, `Grid<T>`, `Point`, `Dir`, `Counter<K>`, `DefaultMap<K, V>`, `Interval`, `IntervalSet`, `UnionFind`, `Parsed`, `Pattern`, `Viz` | see [`sdk/csharp/GUIDE.md`](../csharp/GUIDE.md) |

## Behavior (on top of the C# SDK's)
- **Parts** are curried F# functions `Input -> Ctx -> 'a`, with any result type (the two parts may
  differ). The answer is the result formatted with the invariant culture (`int`, `int64`, `bigint`,
  `float`, `string` all work).
- **Option / Result:** `Some v`, `ValueSome v` and `Ok v` are unwrapped. `None`, `ValueNone`, `()`
  and `null` raise `NoAnswerException` ("returned None", ...), and `Error e` raises
  `NoAnswerException("returned Error <e>")`, or re-raises `e` itself when it is an exception. All
  are `error` messages with exit 1.
- **Exceptions:** `failwith "x"` → `part 1 threw Exception: x (at main.fs:11)`; an F# `exception
  Foo of string * int` → `part 1 threw Foo: Foo ("bad", 7) (at main.fs:10)`; `invalidArg` etc.
  likewise, with the full stack on stderr. `notImplemented ()` / `todo "msg"` raise
  `NotImplementedException` (exit 3); they are `inline`, and the wrapper is built without a PDB, so
  the reported location is the solution's line, not the wrapper's. When no solution frame has
  source info (a `NoAnswerException`, or a one-line `notImplemented ()` part folded into its
  closure) the message simply has no location: the host's locator skips its own frames.
- **Logging:** `ctx.Logf "x=%d" x` (printf-style, F#-checked format strings), `Debugf`, `Warnf`, plus
  the C# `ctx.Log`, `ctx.Value(name, v)`, `ctx.Progress(done, total)`. `printfn` output becomes a
  plain log line.
- **Deep recursion:** the C# host runs the part on a 1 GiB-stack thread (a 1,000,000-deep non-tail
  recursion works), and the template builds with `Tailcalls` on.
- **`hello`** names the SDK `fsharp/0.1.0` (`run` sets the host's `Emitter.SdkName`).

## Views from F#
The F# SDK has no emitter of its own: views are the C# host's (`t2 = "full"`, with its per-kind
shadows, coalescing, lazy declaration, 50 ms flush; see the host GUIDE's *Views* section). Below
verbosity 2 (and in plain format) every view constructor returns an inert handle, so view code can
stay in a solution for free. The host API works from F# as it is: C# optional parameters become
F# optional arguments (`title = "Map"`, `pc = 0`, `fill = " "`), builders chain with `.`, and the
point type `(int X, int Y)` is an F# struct tuple `struct (x, y)`. [`src/Views.fs`](src/Views.fs)
adds only what is awkward from F#:

```fsharp
let g = ctx.Grid("map", lines input).Title("Map").Palette([ "#", "#666666"; "@", Style.Current ])
g.Set(x, y, "@")                                   // or g.Set((x, y), '@')
g.SetMany [ (0, 0, "a"); (1, 0, "b") ]
g.Highlight([ (1, 0); (2, 0) ], Style.Path)        // the host's [ struct (1, 0) ] works too
g.Marker(1, 1, "S", Style.Good)
frame ctx $"step {i}"                              // = ctx.Frame $"step {i}"
frameWith ctx (fun () -> expensiveLabel ())        // label built only at verbosity >= 2

let cells = ctx.Grid("heights", [| [| 1; 2 |]; [| 3; 4 |] |])   // 'T[][] or 'T list list
let regs = ctx.Map("regs", [ "a", 1; "b", 2 ]).Sorted()          // or an F# Map
regs.Update [ "c", 3 ]
let tree = ctx.Tree("t", [ "r", "root", None; "c", "child", Some "r" ])
let gr = ctx.Graph("g").Directed()
gr.AddNode("a"); gr.AddNode("b", x = 1.0, y = 2.0); gr.AddEdge("a", "b")
gr.HighlightEdges([ "a", "b" ], Style.Path)
let code = ctx.Code("prog", program, pc = 0)
let mem = ctx.Memory("ram", [ 0L; 1L ]).Radix(16)
let cv = ctx.Custom("board", "b", [ "zoom", box 2 ], data = box (jsonObj [ "n", box 1 ]))
cv.Op [ "op", box "move"; "x", box 3 ]
layout ctx (Layout.Row("map", Layout.Column("regs", "prog"), gr))  // ids, handles or nodes
```

Why the overloads: F# applies no variance or tuple conversion in method calls, so an F# list of
`(x, y)` reference tuples is not the host's `IEnumerable<(int X, int Y)>`, a `char[][]` is not an
`IEnumerable<IEnumerable<char>>`, and a `(string * float list) list` is not a sequence of
`KeyValuePair`s. The extension members convert and forward; the host overloads remain available.
JSON objects: the host encoder writes generic dictionaries as objects, so an F# `Map` or `dict`
works directly (`ctx.Value("m", Map [ "a", 1 ])` sends `{"a":1}`; custom view data likewise).
`jsonObj` (a `Dictionary<string, obj>`) is still there for mixed-type fields in insertion order,
but is no longer needed for `Map`s.

## The kit from F#
[`src/Kit.fs`](src/Kit.fs) wraps the host kit (see the host GUIDE's *The kit*) in F# style:
curried functions with the data argument last, F# functions instead of `Func`, `option` instead
of null / `Nullable` / `TryGet`, F# tuples instead of value tuples, and F# lists for small results
(neighbors, positions, paths); input functions keep the host's arrays. The host types are used as
they are (`Grid<'T>` with `g[p]` / `g[p] <- v`, `Point` with `+`, `-`, `*`, row-major comparison,
`Dir.N`/`E`/`S`/`W`, `Counter<'K>`, `Interval`, `Parsed` with `r.Long 0` / `r.Str "name"`), with
F# modules of the same names next to them (like FSharp.Core's `String` module beside
`System.String`).

```fsharp
let part1 (input: Input) (ctx: Ctx) =
    let g = grid input |> Grid.show ctx "map"          // Grid<char>; shown at verbosity >= 2
    let s, e = Grid.find 'S' g, Grid.find 'E' g
    let nbrs p = g |> Grid.neighbors4 p |> List.filter (fun q -> g[q] <> '#')
    let r = s |> Viz.bfsTo (Viz.create ctx "map") e nbrs   // or plain: s |> bfsTo e nbrs
    r.GoalDist |> Option.get                           // int64; r.Path : Point list option

let rows = lines input |> Array.map ints               // input functions take Input or string
let risk = Point.zero |> dijkstraTo goal (fun p -> dg |> Grid.neighbors4 p |> List.map (fun q -> q, dg[q]))
let st = (s, Dir.E) |> bfsUntil (fun (p, _) -> p = e) (fun (p, d) -> [ (p + d, d); (p, Dir.turnLeft d) ])
let count = memoizeRec (fun self n -> if n = "out" then 1L else adj n |> List.sumBy self)
match line with
| Parse "{name:w} can fly {speed:d}" r -> r.Str "name", r.Long "speed"
| _ -> failwith "bad line"
let (XY (x, y)) = p                                    // Point deconstruction
let area = shoelace [ (0L, 0L); (4L, 0L); (4L, 3L) ]  // int or int64 tuples
```
- **Input functions** (`lines`, `ints`, `grid`, `parse`, ...) accept an `Input` or a `string`,
  resolved at compile time (inline, with the hidden witness type `TextOf`), so they work on the
  whole input and on a line or block alike. Integers are `int64`, grid coordinates `int`.
- **Searches** take `neighbors: 'T -> #seq<'T>` (a list, array or seq) and the start last, so
  `start |> bfsTo goal nbrs` reads left to right. The goal is a node (`...To`), a predicate
  (`...Until`) or absent (explore everything). `bfs`/`dijkstra` return the record
  `Search<'T, 'D>` (`Dist` is the host dictionary; `Goal`, `GoalDist`, `Path` are options);
  `astar` returns `Some (cost, path)`. Dijkstra/A* costs are any numeric type, inferred from the
  `(node, cost)` tuples (`int`, `int64`, `float`).
- **Instrumentation (KIT.md §4):** `Grid.show ctx id g` declares the view, links the grid (later
  `set`s patch it) and returns `g`. The searches in module `Viz` take a `Viz` first
  (`Viz.create ctx "map"`, `Viz.every 50 ctx "map"`, or the host `Viz(ctx, "map", every = 50)`)
  and draw frontier/visited/path with a frame per layer or per N pops. Below verbosity 2 they
  cost what the plain ones do.
- **Mutable structures** (`Counter`, `IntervalSet`, `UnionFind`, `Grid`) are the host's mutable
  objects; their module functions return `unit` (or the query result) and take the structure
  last: `c |> Counter.add k`.
- The host API stays available for anything the facade does not cover (`Kit.Egcd`,
  `g.Show(ctx, id, title)` for the view handle, `Viz(..., pos = ...)` for custom node positions).

## Testing
- `MISE_ENV=fsharp mise exec -- cargo xtask lang-check fsharp`: the protocol probe through adv's
  real runner, plus the template stub.
- `MISE_ENV=fsharp mise exec -- cargo xtask sdk-test fsharp` (or, from the repo root,
  `dotnet run --project sdk/fsharp/conformance/Conformance.fsproj -- [-q]`): the kit conformance
  cases of `sdk/spec/kit/*.json` (92 now), run by an F# runner that goes through the F# facade,
  not the host API. `ADV_SPEC_DIR` overrides the case directory; `ADV_CONFORMANCE_TRACE=1` prints
  exception stack traces.
- The C# host's unit tests (`sdk/csharp/tests/selftest.cs`) cover invocation parsing, JSON,
  `RunWith` and the host kit's instrumentation. The F# layer is exercised by the probe and the
  runner; scratch checks of the Option/Result/exception mapping are recorded in
  `docs/log/lang-fsharp-A.md`, of every view kind and facade overload (NDJSON at verbosity 1/2/3)
  in `docs/log/lang-fsharp-B.md`, and of the kit facade from a solution (SRTP input functions,
  `Viz` frames, `Map` values) in `docs/log/lang-fsharp-C.md`.

## Known limitations
- `ctx.Logf` formats its string even at verbosity 0; guard hot loops with `if ctx.LogsOn then`.
- Stack overflow kills the process without an `error` message (.NET cannot catch it); builds through
  adv are serialized by the `dotnet` lock, but a build by hand during one is not; `Ctx` is
  not thread-safe. All inherited from the host.
- An F# record, union or `option` passed as a JSON value (`ctx.Value`, array items, custom data)
  is not encoded structurally: the host writes its invariant string (`Some(3)`). `Map`, `dict`,
  lists, arrays and tuples are fine.
- `runWith` does not set `Emitter.SdkName` (it is the testable core; set it yourself if needed).
- View limitations are the host's (values kept by reference in shadows, grid cells per rune).
- Kit deviations are the host's (`grid` cells are UTF-16 `char`s; `Grid.getOr` takes a fallback,
  `Grid.tryGet` gives the option). The facade adds small conversions: neighbor lists and search
  paths become F# lists, and a `(node, cost)` neighbor sequence is mapped to value tuples per
  node, so the hottest loops pay an allocation or two per node over calling `Kit.Bfs` /
  `Kit.Dijkstra` directly (still available).
- `memoize`, `Counter`, `DefaultMap` and the searches are not thread-safe (the host's).
- The input functions are `inline` (to accept `Input` or `string`); used as a first-class value
  whose argument type cannot be inferred (`let f = ints`), F# asks for a type annotation.
