# lang/csharp, phase C (kit, tier 3)

## 2026-11-28 · lang/csharp-C

### What was built
- The full KIT.md kit, PascalCase, as plain static methods on `static partial class Kit` plus
  ordinary types (callable from F# with `open type Adv.Kit`; no extension-method-only APIs):
  - `src/Kit.cs`: `Lines`, `Blocks`/`Sections`, `Words`, `Chars`, `Ints`, `Uints`, `Floats`,
    `IntRows` (hand-written scanners, no regex), `Parse`/`ParseLines` → `Parsed?` (typed accessors
    `Long/Int/Double/Str` by position or name, `IJsonValue`), `Pattern` (compiled, cached 256),
    `PatternException`.
  - `src/Grid.cs`: `Grid<T>` (flat row-major array; indexers throw outside, `Get(x, y, fallback)`,
    `TryGet`, `GetWrap`, `Find/FindAll/Count` by value or predicate, `Neighbors4/8`, `Positions`,
    `Items`, `Rows/Cols/Row/Col`, `Map`, `Transpose`, `RotateCw/Ccw`, `FlipH/V`, `Copy`, `ToString`,
    `Show(ctx, id, title)` linking writes to the view), `Kit.Grid` → `Grid<char>`, `Kit.DigitGrid`,
    `Kit.ParseGrid<T>`, `Kit.NewGrid<T>`.
  - `src/Geom.cs`: `Point` record struct (operators, row-major `IComparable`, implicit to/from
    `(int X, int Y)`), `Dir` struct (N/E/S/W statics, methods on the value), `IPositioned`,
    `Kit.Manhattan`, `Kit.Dirs4/Dirs8`.
  - `src/Collections.cs`: `Counter<K>`, `DefaultMap<K, V>`, `Interval` (record struct), `IntervalSet`,
    `UnionFind`.
  - `src/Search.cs`: `Bfs`, `Dfs`, `Dijkstra`, `AStar` (generic node type; cost generic over
    `INumber<TCost>`, inferred from the lambda), `FloodFill`, `Regions`, `TopoSort`;
    `SearchResult<T, TDist>`, `AStarResult<T, TCost>`.
  - `src/MathKit.cs`: `Gcd`, `Lcm`, `Egcd`, `ModInv`, `Mod`, `ModPow`, `Crt` (Int128), `Shoelace`,
    `LatticePoints`, `BinarySearch`, `FindCycle`, `NthState`, `Memoize`, `MemoizeRec`,
    `Combinations`, `Permutations` (itertools order, lazy).
  - `src/Viz.cs`: `Viz(ctx, viewId, every, pos)` for §4 instrumentation of Bfs/Dijkstra/AStar/FloodFill.
- `src/Input.cs`: the input functions as `Input` methods.
- `src/Json.cs` (coordinator request for the F# guest): generic `IDictionary<K,V>` /
  `IReadOnlyDictionary<K,V>` encode as JSON objects, keys as invariant strings, iteration order.
  Reflection is cached per type, without `MakeGenericType` (no AOT warning).
- `conformance.cs`: file-based runner (`#:project Adv.csproj`), System.Text.Json for the case
  files, results encoded with `Json.Encode` and compared as JSON; all adapters of sdk/spec/GUIDE.md.
  `Adv.csproj` excludes it from Compile/None.
- `Directory.Build.props`: `ArtifactsPath` keyed by `$(MSBuildProjectName)` (see below).
- `lang.toml`: `tier = 3`, `[conformance] cmd = ["dotnet", "run", "sdk/csharp/conformance.cs"]`.
- Template cheat-sheet with real kit calls and `using static Adv.Kit;`. GUIDE: kit section, module
  map, testing, limitations. Selftest: 21 new checks (93).

### Commands and outcomes
- `dotnet build sdk/csharp/Adv.csproj`: first one IL3050 warning (`MakeGenericType` in the
  generic-dictionary encoder); reworked to read `Key`/`Value` off the boxed item type. Then 0/0.
- `dotnet run sdk/csharp/conformance.cs -- -q`: `92 passed, 0 failed` on the first run.
- `dotnet run sdk/csharp/tests/selftest.cs`: `93 passed, 0 failed`.
- `cargo xtask sdk-test csharp` first printed `93 passed, 0 failed`: that was the **selftest**
  output. Both file-based apps under `sdk/csharp` built into the same
  `.adv/csharp/artifacts/bin/debug` and `obj/debug`, so `dotnet run conformance.cs` ran the
  selftest build. Fixed by keying `ArtifactsPath` per project; after deleting the shared dirs both
  apps run their own code in either order.
- Final: `cargo xtask sdk-test csharp` → `csharp kit conformance: 92 passed, 0 failed`, `[ ok ]
  csharp`. `cargo xtask lang-check csharp` → `16 passed, 0 failed, 0 skipped`.
- Scratch solution `solutions/lang-dev/csharp/kit` (verbosity 2 ndjson): Show + Bfs with Viz
  (frames per layer, path), collection expressions `Lcm([4, 6, 10])`, `Shoelace([(0, 0), ...])`,
  `Crt([..], [..])` resolve without ambiguity; Dijkstra with an `int` grid cost, AStar with `long`,
  Memoize recursion, Counter, ParseLines, `(Point, Dir)` and `Dictionary<Point, int>` values encode.

### Catalog corrections
- Effort for phase C: M (catalog M).
- Two file-based apps in one directory tree share bin/obj under a common `ArtifactsPath`: key it
  by `$(MSBuildProjectName)` or `dotnet run` silently runs the other app.
- Generic math (`INumber<TCost>`) lets the Dijkstra cost type be inferred from the lambda, so
  `(q, grid[q])` with an `int` grid works without casts; constrain to `struct` so `TDist?` is
  really nullable.
- Unconstrained generic `T?` is not nullable for value types: `Grid.Get` uses a fallback and
  `TryGet`; searches expose `Found` plus `Goal`.
- `Comparer<string>.Default` is culture-sensitive: use `StringComparer.Ordinal` for the spec's
  "natural order" (TopoSort ties, Counter keys).
- Overloads `Highlight(T)` vs `Highlight(IEnumerable<T>)` bind a `List<T>` to the single-item one;
  give them different names.

### Requests for integration
- None required. The F# guest can build its facade on `Kit`/`Grid<T>`/`Viz`; note that the cost
  type of `Dijkstra`/`AStar` carries an `INumber<T>` constraint (F# 7+ can call it).

### Known limitations / deviations
- `Kit.Grid` is `Grid<char>` (UTF-16 code units); `Kit.Chars` is per Unicode scalar.
- `Grid.Get` outside returns a fallback rather than null (`TryGet` for the distinction).
- `UnionFind.Groups` is a property; `Interval.Len` a property (spec: methods).
- Not thread-safe: Memoize, Counter, DefaultMap, Viz.
