# lang/fsharp, phase C (kit, tier 3, guest of csharp)

## 2026-11-28 · lang/fsharp-C

### What was built
- `sdk/fsharp/src/Kit.fs` (new, compiled after Views.fs): an idiomatic F# facade over the C#
  host's tier-3 kit. Curried, data argument last, F# functions instead of `Func`, `option` instead
  of null / `Nullable` / `TryGet`, F# tuples instead of value tuples, F# lists for small results.
  - `[<AutoOpen>] module Adv.FSharpKit`: `lines`, `blocks`/`sections`, `words`, `chars`, `ints`,
    `uints`, `floats`, `intRows`, `grid`, `digitGrid`, `parseGrid`, `parse`, `parseLines` (all
    `inline`, accepting an `Input` or a `string` through an SRTP witness type `TextOf`), active
    patterns `Parse pattern` and `XY`; `manhattan`, `dirs4/8`; `bfs`/`bfsTo`/`bfsUntil`, `dfs`,
    `dijkstra`/`dijkstraTo`/`dijkstraUntil` (cost type inferred, any `INumber`), `astar`/`astarUntil`
    (`Some (cost, path)`), `floodFill`/`floodFillBy`, `regions`, `topoSort edges nodes`,
    `findCycle`, `nthState`, `binarySearch`, `memoize`, `memoizeRec`, `combinations k`,
    `permutations`, `gcd`, `lcm`, `egcd`, `modInv`, `modulo`, `modPow`, `crt`, `shoelace` and
    `latticePoints` (inline over int or int64 tuples).
  - Record `Search<'T, 'D>` (`Start`, `Dist`, `Prev`, `Goal`, `GoalDist`, `Path` as options) plus
    module `Search` (`distTo`, `pathTo`).
  - Modules beside the host types (ModuleSuffix, like FSharp.Core's `String`): `Grid`, `Point`,
    `Dir`, `Counter`, `DefaultMap`, `Interval`, `IntervalSet`, `UnionFind`, and `Viz` (the
    instrumented searches taking a `Viz` first; `Viz.create ctx id`, `Viz.every n ctx id`).
    `Grid.show ctx id g` links the grid to a view and returns the grid (pipes).
- `src/Adv.fs`: `lines` moved to Kit.fs (now generic over Input/string); `text` stays.
- `sdk/fsharp/conformance/Conformance.fsproj` + `Conformance.fs`: the F# runner. System.Text.Json
  parses the cases, every adapter of sdk/spec/GUIDE.md calls the F# facade (not `Kit.*`), results
  are encoded with the host `Json.Encode` (F# `Map` for objects, options unwrapped) and compared
  as JSON (numbers numerically, 1e-9, key order ignored). `-q`, `ADV_SPEC_DIR`,
  `ADV_CONFORMANCE_TRACE`. Spec dir defaults to `__SOURCE_DIRECTORY__/../../spec/kit`.
- `sdk/fsharp/Directory.Build.props`: `ArtifactsPath` keyed by `$(MSBuildProjectName)`
  (`.adv/fsharp/artifacts/Adv.FSharp`, `.../Conformance`).
- `lang.toml`: `tier = 3`, `[conformance] cmd = ["dotnet", "run", "--project",
  "sdk/fsharp/conformance/Conformance.fsproj", "--"]`.
- `templates/fsharp/main.fs.tmpl`: cheat-sheet with real F# kit calls per parse hint, searches,
  Viz hints.
- GUIDE.md: tier 3, module map (Kit.fs, conformance/), new "The kit from F#" section, `jsonObj`
  paragraph updated (F# `Map`/`dict` now encode as objects through the host), testing, limitations.

### Commands and outcomes
- `dotnet build sdk/fsharp/Adv.FSharp.fsproj`: 0 warnings, 0 errors on the first build of Kit.fs
  (modules named like host types resolve fine; constraints of the host's `INumber<TCost>` generic
  methods are inferred by F#).
- `dotnet run --project sdk/fsharp/conformance/Conformance.fsproj -- -q`: first build failed with
  FS0041 (`JsonObject.TryGetPropertyValue` has two out-param overloads; F#'s tuple-return form is
  ambiguous) → explicit `byref` call. Then `fsharp kit conformance: 92 passed, 0 failed` on the
  first run.
- Negative check with `ADV_SPEC_DIR` = a scratch dir (wrong expectation, unknown adapter, float
  tolerance, object key order): 2 PASS, 2 FAIL (`unknown adapter 'nope'`), exit 1.
- Scratch solution `solutions/lang-dev/fsharp/a/b/kit` (template `solution.fsproj`), using the
  facade as a user: `grid input |> Grid.show`, `Viz.bfsTo`, `lines input |> Array.map (chars ...)`,
  `Counter.mostCommon`, `memoizeRec` with bigint, `dijkstraTo` with int costs, `bfsUntil` over
  `(Point * Dir)` states, `Parse` active pattern, `shoelace`/`latticePoints`, `ctx.Value` of an F#
  `Map`. Verbosity 1: correct values (`{"a":1,"b":2}` for the Map), answer 5. Verbosity 2: view +
  snapshot, one highlight patch + frame per BFS layer (`bfs depth 0..5`), `path` frame, then the
  grid write `g[s] <- 'o'` re-sent as a snapshot at the next frame. Plain: `5`.
- `cargo xtask sdk-test fsharp`: `fsharp kit conformance: 92 passed, 0 failed`, `[ ok ] fsharp`.
- `cargo xtask lang-check fsharp` (with the new template): `16 passed, 0 failed, 0 skipped
  (above tier 3)`.
- GUIDE snippets checked in the scratch solution's part 2 (`(s, Dir.E) |> bfsUntil ...` with
  `p + d`, `lines input |> Array.map ints`, `let f = ints` resolved by a later use, `shoelace`
  over int64 tuples): compile and run.

### Catalog corrections
- Effort for phase C: S (catalog S). ~400 lines of facade + ~250 of runner; the host kit was
  directly callable from F#.
- F# modules may share a name with a C# type from another assembly (`Grid` / `Grid<T>`, `Point`,
  `Dir`, `Viz`): `Viz(ctx, "map")` still constructs, `Dir.N` still reads the static. Add
  `ModuleSuffix` to keep the IL names distinct.
- To accept both `Input` and `string` in let-bound functions, use an inline SRTP witness
  (`(^w or ^a): (static member Get: ^a -> string)`); F# applies no implicit conversions to
  let-bound function arguments.
- Use `'T -> #seq<'T>` for neighbor callbacks: F# function types are not covariant, so a function
  returning a list would not fit `'T -> seq<'T>`.
- `JsonObject.TryGetPropertyValue` needs an explicit byref call from F# (overloaded out params).

### Requests for integration
- None required.

### Known limitations / deviations
- Host deviations carry over (`grid` cells are UTF-16 `char`s; get-with-fallback is `Grid.getOr`,
  the option form `Grid.tryGet`; `UnionFind.groups`/`Interval.len` are functions here).
- The facade converts neighbor lists and paths to F# lists and maps `(node, cost)` tuples to value
  tuples: a little allocation per node over calling `Kit.*` directly.
- F# records, unions and options are not JSON-encoded structurally by the host (`Some(3)`).
- Input functions are `inline` (SRTP); `let f = ints` without context needs a type annotation.
