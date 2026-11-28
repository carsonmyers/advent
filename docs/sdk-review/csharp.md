# C# and F# SDK review
Toolchain: .NET SDK 10.0.403 (C# 14, F# 10, FSharp.Core 10.1.403), runtime 10.0.14. Reviewed: 2026-11-28.
Measurements: Apple M1 Pro (darwin/arm64). These use a Stopwatch harness, not BenchmarkDotNet,
because the SDK takes no NuGet packages. Each figure is the median of 7 batches of about 100 ms
after a 300 ms warm-up. Allocations come from `GC.GetAllocatedBytesForCurrentThread`. The scratch
code is in `solutions/lang-dev/csharp-review/{bench,fsbench}` (gitignored). Unless a row says
"Debug", the numbers are for optimized builds (`-c Release`). Finding 1 explains why that matters.

F# is a guest of the C# SDK. `sdk/fsharp` is a curried facade over `sdk/csharp/Adv.csproj`.
Both are reviewed here: Part A covers C#, Part B covers F#, and the cross-language section covers
both. The finding numbers run on across both parts.

## Summary
- **Biggest single win: every C# and F# solution runs with JIT optimizations disabled.** The
  template builds `main.cs`, `Adv.csproj`, `Adv.FSharp.fsproj` and `lib/*` in the Debug
  configuration. The F# template sets `Optimize` only for the solution project, not for the SDK
  it links. The cost: kit BFS is 2.1× slower, `Ints` per line 3.1× slower, and a hand-written BFS
  3.6× slower. The fix is one property in each project.
- C# 14 has the features that remove most of the remaining boilerplate:
  - `Deconstruct` on arrays: `var (a, b) = Ints(line)`, `var (rules, updates) = input.Blocks()`.
  - Typed tuples from `Parsed`: `var (name, speed) = r.As<string, long>()`.
  - `Dir` as an `enum` with extension members, so it works in `switch`. Today `Dir.N` is not a
    constant: CS9135.
  - A generic `Solution.Run<T1, T2>`, so parts can return `long` and need not be declared
    `object`.

  All four are idiom-level: they add names and change no semantics.
- The generic searches are 6–8× slower than a grid-specialised BFS (1.7–2.2 ms against 0.29 ms
  on 141×141). The two dictionaries account for most of the gap, not the `IEnumerable` callback.
  A grid overload is worth adding, and it applies in every language.
- **F#:** the facade is close to idiomatic: data last, `option`, `Parse` active pattern, `bfsTo`
  pipelines. It still has three gaps:
  - Its F# lists cost 1.75× in BFS.
  - `Dir` cannot be matched.
  - `{:d}` captures stay boxed behind `r.Long "n"`. A printf-typed `sscanf` (prototyped) gives
    real typed tuples.

## Part A: C#

### First ten lines (SDK as it is today)
```csharp
// 1. numbers per line ("3 4", "x=-1, y=7")
foreach (var row in input.IntRows())
{
    var (a, b) = (row[0], row[1]);          // index juggling: arrays don't deconstruct
    sum += a * b;
}

// 2. pattern per line, named locals
foreach (var r in input.ParseLines("move {n:d} from {a:d} to {b:d}"))
{
    long n = r!.Long("n"), a = r.Long("a"), b = r.Long("b");   // `!` for the null case, 3 lookups
}

// 3. grid + BFS
var g = input.Grid();
var s = g.Find('S')!.Value;                  // Point? -> `!.Value`
var e = g.Find('E')!.Value;
var r = Bfs(s, p => g.Neighbors4(p).Where(q => g[q] != '#'), e);
return r.GoalDist ?? -1;

// 4. blocks, each parsed differently
var blocks = input.Blocks();                 // can't deconstruct into two names
var rules = Lines(blocks[0]).Select(l => Ints(l)).Select(x => (x[0], x[1])).ToHashSet();
var updates = IntRows(blocks[1]);
return updates.Count(u => u.Zip(u.Skip(1)).All(rules.Contains));
```
On top of these, each part must be declared `static object Part1(Input input, Ctx ctx)`, because
a method returning `long` does not convert to `Func<Input, Ctx, object?>`.

What is left over: `!` and `!.Value` for the null cases, indexing in place of destructuring,
`Long("n")` written three times, and the `object` return type. All four shapes compiled and ran
(`solutions/lang-dev/csharp-review/shapes/main.cs`).

With findings 2–6 below, the same four shapes become:
```csharp
static long Part1(Input input, Ctx ctx)
{
    foreach (var line in input.Lines()) { var (a, b) = Ints(line); ... }                 // 1
    foreach (var line in input.Lines()) { var (n, from, to) = Ints(line); ... }          // 2 (all ints)
    foreach (var r in input.ParseAll("{name:w} can fly {speed:d}"))                      // 2 (mixed)
    { var (name, speed) = r.As<string, long>(); ... }
    var g = input.Grid(); var (s, e) = (g.Find('S'), g.Find('E'));                       // 3: Find throws
    var (rulesText, updatesText) = input.Blocks();                                       // 4
}
```

### Findings

### 1. Build solutions and the SDK optimized  [fix] · S
Today: `[build] dotnet build main.cs` and `dotnet run main.cs --no-build` both use the Debug
configuration, and so does every referenced project. None of `Adv.csproj`,
`sdk/csharp/Directory.Build.props`, `lib/csharp`, `Adv.FSharp.fsproj` or `lib/fsharp` sets
`Optimize`. The F# `solution.fsproj` sets `Optimize=true`, but only for itself. The benchmark
checks `DebuggableAttribute.IsJITOptimizerDisabled`: it is **true** for `Adv`, and in F#
solutions also for `Adv.FSharp`.

Proposed:
- Set `<Optimize>true</Optimize>` in `sdk/csharp/Directory.Build.props`,
  `sdk/fsharp/Directory.Build.props`, `lib/csharp/Directory.Build.props` and
  `lib/fsharp/Directory.Build.props`.
- Add `#:property Optimize=true` to `templates/csharp/main.cs.tmpl`, below the `#:project` lines.

Keep the portable PDBs so that `(at main.cs:12)` still resolves, and add a selftest case that
checks the error locator still names the user's line under optimization.

Why: puzzles are CPU-bound, and nobody expects a Debug JIT by default. `#:property` on its own is
not enough. With only that line, the hand-written BFS gets fast (230 µs) but kit BFS stays at
4.2 ms, because the kit assembly is still unoptimized.

Cost (measured, Debug → optimized):

| case | Debug | optimized |
|---|---|---|
| kit `Bfs` + `Neighbors4().Where` (141×141) | 4.58 ms | 2.18 ms |
| `Lines` + `Ints`, 1000 lines | 188.6 µs | 60.3 µs |
| hand-written BFS (`int[]` dist) | 855.6 µs | 240.4 µs |
| F# facade `bfs` | 6.26 ms | 3.52 ms |
| F# `Parse` active pattern, 1000 lines | 420.5 µs | 314.8 µs |

The build time is unchanged within noise. Guess: under 0.2 s, because Roslyn does very little
optimization work.

### 2. `Deconstruct` for arrays  [idiom] · S
Today: `var (a, b) = (row[0], row[1]);` and `var blocks = input.Blocks(); ... blocks[0]`.

Proposed: generic extension methods in namespace `Adv` (verified working in
`csharp-review/proto`):
```csharp
public static class ArrayDeconstruct
{
    public static void Deconstruct<T>(this T[] a, out T a0, out T a1) { a0 = a[0]; a1 = a[1]; }
    public static void Deconstruct<T>(this T[] a, out T a0, out T a1, out T a2) { ... }
    public static void Deconstruct<T>(this T[] a, out T a0, out T a1, out T a2, out T a3) { ... }
}
var (a, b) = Ints("x=-1, y=7");                // -1, 7
var (w, h, d) = Ints("2x3x4");
var (rules, updates) = input.Blocks();
```
They take the first N items and ignore the rest, which matches the answer to the Go review's
question 1. Arities 2–4 are enough. List patterns (`if (Ints(l) is [var a, var b])`) already work
on the kit's arrays. The GUIDE should show them for the "exactly N" case.

Why: "two numbers on a line" is the most common shape. This is C#'s own destructuring syntax, so
nothing new has to be learned. The cost is visibility: the methods apply to every array in a file
that has `using Adv;`. No BCL type defines a conflicting `Deconstruct`.

Cost: guess, the same as indexing (the methods are small and inlined).

### 3. Typed values from `Parsed`  [idiom] · S
Today: `Parsed.Deconstruct(out object, ...)` exists, but `var (n, a, b) = r` produces three
`object`s, and `(long n, long a, long b) = r` does not compile (CS0266). C# binds deconstruction
with `out var` placeholders. I checked whether a generic `Deconstruct<T1, T2>` could work instead:
it cannot be inferred (CS0411).

Proposed:
```csharp
var (name, speed) = r.As<string, long>();      // (T1, T2) via the invariant culture
var (n, from, to) = r.Longs();                  // long[], then finding 2
```
Also `As<T1, T2, T3>` and `As<T1, T2, T3, T4>`. Remove the `object` `Deconstruct`, because it
looks typed and is not.

Why: today the only typed paths are one accessor call per capture. Accessing by name costs
something too: `Parsed.Long(name)` does `Array.IndexOf` on every call.

Cost: the `Convert` path is the same as `r.Long(i)`. Parse itself is the expensive part (finding 8).

### 4. Strict `Find`, `ParseAll`, and messages that name the text  [fix/spec] · S
Today:
- `g.Find('S')!.Value` gives a `Point?`. An absent value turns into an
  `InvalidOperationException` with no context.
- `ParseLines` returns `Parsed?[]`, so every use needs `!`.
- An overflowing `Ints("1234567890123456789012")` throws `OverflowException: Value was either too
  large or too small for an Int64.`, which names neither the text nor the line.

Proposed:
- `Find(v)` returns `Point` and throws `KeyNotFoundException("'S' is not in the 141x141 grid")`.
  `TryFind(v, out Point p)` and `FindOrNull(v)` keep the soft forms. This follows LINQ's
  `First`/`FirstOrDefault` and F#'s `find`/`tryFind`, which the F# facade already does. The
  conformance adapter `grid_find` calls `FindOrNull`.
- `ParseAll(pattern)` returns `Parsed[]` and throws `FormatException("line 7 does not match
  \"move {n:d} ...\": \"mvoe 3 from 1 to 2\"")`. This is the KIT.md `parse_all` from the Go review,
  pending the conformance error-case type.
- `Ints` overflow is rethrown with the number's text.

Why: input that doesn't match is almost always a bug. The SDK should fail at the line where it
happens, not at a later `!`.

### 5. `Solution.Run<T1, T2>`  [idiom] · S
Today: `static object Part1(...)`. `static long Part1(...)` fails to convert to
`Func<Input, Ctx, object?>`, because variance does not cover value types.

Proposed: `public static void Run<T1, T2>(Func<Input, Ctx, T1>? part1, Func<Input, Ctx, T2>? part2)`.
The `object` overload is dropped. C# infers `T` from a method group's return type: prototyped,
`Run(P1, P2)` with `long P1` and `int P2` gives `T1 = Int64`, `T2 = Int32`. `throw new
NotImplementedException()` parts still need a declared return type. Use the answer's type; that
is better documentation than `object` anyway.

Why: the return type becomes real (`long`, `string`). The template and GUIDE drop the
"a method group needs the object return type" caveat. The F# `toPart` passes `obj`, which still
binds.

### 6. `Dir` as an `enum` with C# 14 extension members  [idiom] · M
Today: `Dir` is a struct with `static readonly` fields, chosen "so the methods live on the value".
In consequence, `d switch { Dir.N => ... }` fails with CS9135: "A constant value of type 'Dir' is
expected". Matching has to use `d.Index` or `when d == Dir.N` guards.

Proposed:
```csharp
public enum Dir { N, E, S, W }
public static class DirExtensions
{
    extension(Dir d)
    {
        public Point Delta => ...;   public int Dx => ...;   public int Dy => ...;
        public Dir TurnLeft() => (Dir)(((int)d + 3) & 3);
        public Dir TurnRight() => ...; public Dir Reverse() => ...;
        public char ToChar() => "NESW"[(int)d]; public char Arrow() => "^>v<"[(int)d];
    }
    extension(Dir)
    {
        public static Dir FromChar(char c) => ...;  public static Dir? TryFromChar(char c) => ...;
        public static IReadOnlyList<Dir> All => ...;
    }
}
var turn = d switch { Dir.N or Dir.S => "vertical", _ => "horizontal" };
```
I prototyped this (`csharp-review/proto`, `extlib`). `Dir.N.TurnRight()`, `p + d` (an operator on
`Point`) and `Dir.FromChar` all read as they do today.

Measured from F# with `open`: C# 14 extension-block **methods** are visible to F# as extension
methods, and F# can match on the enum (`match d with Dir.N -> ...`). Extension **properties**
(`Delta`, `Dx`) are not visible to F# (FS0039), so the F# facade's `Dir.delta` keeps covering them.

Costs:
- JSON encoding has to special-case the enum, sending `"E"` as today.
- `Dir` loses `IComparable`, but enums compare by value anyway.
- An enum admits values outside N–W, such as `(Dir)7`. `FromIndex` stays the safe constructor.

### 7. A grid-specialised search  [spec] · M
Today: `Bfs(s, p => g.Neighbors4(p).Where(q => g[q] != '#'))` takes 2.2 ms on a 141×141 grid
with 20% walls.

Proposed:
```csharp
var r = g.Bfs(s, c => c != '#');          // GridSearch: r.Dist is a Grid<int> (-1 unreached),
long d = r.DistTo(e); var path = r.PathTo(e);   // prev kept as an int[]
```
Also `g.Dijkstra(s, (from, to) => cost)`. The generic `Bfs` stays for state searches such as
`(Point, Dir)`.

Cost (measured, explore every cell):

| version | time | alloc |
|---|---|---|
| kit `Bfs` + `Neighbors4().Where` | 2.23 ms | 5.2 MB |
| kit `Bfs` + `yield` iterator | 1.67 ms | 4.3 MB |
| hand-written BFS, two `Dictionary`s, no neighbor allocs | 1.45 ms | 2.8 MB |
| grid-specialised prototype (`int[]` dist + prev) | 0.29 ms | 0.3 MB |
| hand-written, `int[]` dist only | 0.24 ms | 0.08 MB |

So the `IEnumerable` callback accounts for about 0.2–0.8 ms. Most of the generic search's cost is
the dictionaries, which every language's generic BFS has too. That is why this is tagged spec
(`Grid.bfs(start, passable)`) rather than a C# idiom. Changing the callback to a span or a
push-style API would save at most about a third, so I do not propose it.

### 8. Say what `Parse` costs  [idiom] · S
Measured on 1000 `move n from a to b` lines:

| version | time | alloc |
|---|---|---|
| `ParseLines` + `Long(name)` | 305.6 µs | 950 KB |
| `ParseLines` + `Long(i)` | 302.9 µs | 950 KB |
| `Lines` + `Ints` | 60.3 µs | 232 KB |

One `Parse` call plus a lookup costs 215 ns and 672 B (a regex match, a cache lock, and
`object[]` boxing).

Proposed: the GUIDE says "`Ints` is 5× faster than `Parse` when the line is all numbers; use
`Parse` for words." Parsing is not on the hot path of most puzzles, so this should be a sentence
in the GUIDE, not a rewrite. The 256-entry cache clears itself completely when full, which is
harmless.

### 9. Span-based input shaping: no new API, a GUIDE paragraph  [idiom] · S
Measured on 1000 lines (first int, keep evens, sum):

| version | time | alloc |
|---|---|---|
| LINQ over `Lines()` + `Ints` | 68.0 µs | 222 KB |
| `foreach` over `Lines()` + `Ints` | 63.3 µs | 222 KB |
| `text.AsSpan().EnumerateLines()` + span scan | 16.8 µs | 0 B |

The checklist asks about laziness. LINQ over the kit's arrays already composes lazily and costs
about 7% over a plain loop, so a `LinesSeq` would buy nothing in C#. Spans are 4× faster but cannot
cross a lambda or a `yield`, which makes them awkward for puzzle code.

Proposed: no `ReadOnlySpan<char>` kit overloads. The GUIDE gets one paragraph that points at
`MemoryExtensions.EnumerateLines`, `Split` and `long.Parse(span)` for the rare hot parse.

### 10. Smaller items
- [fix] `Grid.Neighbors8` loops with `foreach` over `IReadOnlyList<Point> Kit.Dirs8`, which boxes
  the enumerator: 44.5 ns and 152 B, against 15.4 ns and 88 B for `Neighbors4`. Index a private
  array instead.
- [idiom] Generic-math `Ints<T>() where T : IBinaryInteger<T>`, so that
  `Ints<int>(l)` gives indices and `Ints<BigInteger>(l)` handles over-wide values. Prototyped; it
  works. This closes the number-width gap (item 3 of the checklist) without a separate `Big` family.
- [idiom] String extension members (C# 14), `line.Ints()` and `block.Lines()`, would make strings
  read like `input.Ints()`. Low value, because `using static Adv.Kit` already gives `Ints(line)`.
  Leave this out unless finding 2 lands and people ask for it.
- [fix, docs] The GUIDE says `Kit.Grid` holds UTF-16 code units (line 167). Known limitations says
  grid rows are split "per Unicode scalar (rune)". The second statement is about view grids. Say
  so explicitly.
- [idiom] The template cheat-sheet should show the shortcuts from findings 2–5 once they exist,
  plus list patterns. It shows none of them today.

### Checklist notes (1–8)
- **Destructuring (2):** today there are tuples only for kit results (`Items()`, `MostCommon()`,
  `Egcd`), and none for input. Findings 2 and 3 fix that. Accessors by index and by name are
  already one family, through overloading (`Long(int)` and `Long(string)`); C# does not need Go's
  `any` workaround.
- **Number widths (3):** `long` everywhere. `Crt`, `Shoelace` and `LatticePoints` use `Int128`
  internally. `Lcm` throws `OverflowException` past 64 bits, and the GUIDE documents that. `Ints`
  overflow throws without context (finding 4), and the GUIDE doesn't mention it. `Point` is `int`,
  so large-coordinate puzzles fall back to `(long, long)` tuples, which `Shoelace` accepts.
- **Laziness (4):** `Items()`, `Combinations` and `Permutations` are lazy. `Positions()`,
  `FindAll` and `Neighbors*` return `List<Point>`, which is fine (see finding 9).
- **Idioms (5):** PascalCase, `TryGet(out)`, properties for `Len` and `Groups`, records, and
  `INumber` costs in the searches are all good. `Counter` and `DefaultMap` duplicate little of the
  BCL. The GUIDE should point at LINQ's `CountBy`/`GroupBy` (.NET 9+), `Chunk`, `Zip`, `Order`,
  `MaxBy`, and `PriorityQueue`.
- **Strictness (6):** finding 4.
- **Discoverability (7):** the cheat-sheet is good and accurate. It has no "shape" examples beyond
  one line each.
- **Performance honesty (8):** the GUIDE's only performance claim is the start time (1.5–2 s), and
  it does not mention the Debug configuration. Findings 1, 7 and 8 add the numbers.

## Part B: F#

### First ten lines (SDK as it is today)
```fsharp
// 1. numbers per line
intRows input |> Array.sumBy (fun row -> row[0] * row[1])
lines input |> Array.sumBy (fun l -> let [| a; b |] = ints l in a * b)   // FS0025 warning

// 2. pattern per line
lines input |> Array.sumBy (fun l ->
    match l with
    | Parse "move {n:d} from {a:d} to {b:d}" r ->
        let n, a, b = r.Long "n", r.Long "a", r.Long "b"     // boxed lookups again
        n * 100L + a * 10L + b
    | _ -> failwithf "bad line %s" l)

// 3. grid + BFS
let g = grid input
let s, e = Grid.find 'S' g, Grid.find 'E' g
let nbrs p = g |> Grid.neighbors4 p |> List.filter (fun q -> g[q] <> '#')
(s |> bfsTo e nbrs).GoalDist |> Option.get

// 4. blocks
let [| rulesText; updatesText |] = blocks input                  // FS0025 warning
let rules = lines rulesText |> Array.map (fun l -> let [| a; b |] = ints l in a, b) |> set
intRows updatesText |> Array.filter (Array.pairwise >> Array.forall rules.Contains) |> Array.length
```
All four compiled and ran (`csharp-review/fs`). F# is already shorter than C#, thanks to array
patterns, `Array.pairwise`, `set`, pipelines and `option`.

What is left over:
- FS0025 warnings on array patterns. The idiom is fine, but the warning is noise.
- `r.Long "n"` written per capture.
- `Option.get` in place of a strict search.

### 11. Matching on `Dir`  [idiom] · S
Today: `match d with Dir.N -> ...` does not compile, because `Dir.N` is a static field, not a
literal or a union case.

Proposed: if finding 6 lands, F# matches the enum directly (verified). If it does not, the facade
adds a total active pattern:
```fsharp
let (|N|E|S|W|) (d: Dir) = match d.Index with 0 -> N | 1 -> E | 2 -> S | _ -> W
match d with N | S -> "vertical" | E | W -> "horizontal"
```
I prototyped the active pattern and it works. It is complete, so it gives no FS0025 warning,
which the enum does: an F# match on an enum is never complete without `| _`.

Why: direction logic is the place where F# users reach for `match` first.

### 12. A typed `sscanf` over printf formats  [idiom] · M
Today: `Parse "{n:d} ..." r` gives `Parsed`, and the values come out through boxed accessors.

Proposed (prototyped in `csharp-review/fs/main.fs`, about 40 lines using FSharp.Core reflection):
```fsharp
let n, a, b = sscanf "move %d from %d to %d" line           // int * int * int, checked by the compiler
let (n: int64), a, b = sscanf "move %d from %d to %d" line  // annotate for int64 (%d is any integer)
let name, speed = sscanf "%s can fly %d km/s" line          // string * int
match line with
| Scan "turn on %d,%d through %d,%d" (x1, y1, x2, y2) -> ...
| Scan "toggle %d,%d through %d,%d" (x1, y1, x2, y2) -> ...
| _ -> failwithf "bad %s" line
```
`sscanf` throws on a mismatch, so it is strict. `Scan` is the option form.

Why: this is the most F#-native destructuring available, because the format string fixes the
tuple type at compile time.

Costs:
- It is a second pattern language next to the kit's `{:d}`, with different meanings: `%s` here
  means `\S+`, like `{:w}`.
- Unannotated `%d` defaults to `int` and overflows above 2³¹. The GUIDE must say so, because AoC
  numbers often pass 2³¹.
- Reflection: `FSharpValue.MakeTuple` and `Convert.ChangeType` per call. Guess: 2–3× `Parse`, so
  about 600 ns per line. Not yet measured.

Keep `parse`/`Parse` as the cross-language spelling.

### 13. Neighbor results as arrays, not F# lists  [idiom] · S
Today: `Grid.neighbors4` and `neighbors8` call `List.ofSeq` on the host's `List<Point>`.

Cost (measured, optimized, explore every cell):

| version | time | alloc |
|---|---|---|
| facade `Grid.neighbors4` + `List.filter` | 3.22 ms | 8.5 MB |
| host `Kit.Bfs` + LINQ `Where` | 2.12 ms | 5.8 MB |
| facade with `seq { }` neighbors | 2.77 ms | 4.9 MB |
| facade `p.Neighbors4()` + `Array.filter` | 1.82 ms | 4.4 MB |

The facade's own wrapping is free (1.82 ms against 1.96 ms through the host directly). The whole
cost is the list conversion.

Proposed: `Grid.neighbors4/8`, `Point.neighbors4/8` and `dirs4/8` return `Point[]`. `Array.filter`
is just as idiomatic, and these results are tiny and never consed onto. Paths, regions and
`findAll` can stay lists: they are built once.

Dijkstra pays a similar cost: 4.08 ms for the facade against 2.86 ms for the host. The cause is
`Seq.map` turning reference tuples into struct tuples. Matching on list and array inputs and
mapping them with `Array.map` would save most of that.

### 14. Smaller items
- [idiom] The GUIDE should point at FSharp.Core instead of the kit where FSharp.Core is better:
  `Seq.countBy` (vs `Counter`), `Array.pairwise`, `Seq.windowed`, `Array.chunkBySize`,
  `Array.transpose`, `Map`/`Set`, and `List.allPairs`. `Counter` stays for `mostCommon`'s tie
  order.
- [idiom] An F#-only `ints2`/`ints3` (`let a, b = ints2 line`), returning tuples and taking the
  first N items, would remove the FS0025 noise of `let [| a; b |] = ...`.
- [fix] `parseLines` returns `Parsed option[]`. Add the strict `parseAll` from finding 4 next to
  it.
- [fix] Finding 1 applies here too. `sdk/fsharp/Directory.Build.props` needs `Optimize`, and
  without it the facade and the host are both unoptimized even though `solution.fsproj` says
  otherwise.
- Computation expressions: I looked for a fit and found none worth adding. An `option { }` builder
  would help in `Parse` chains, but FSharp.Core does not ship one, and writing a builder is a
  line-count win for maybe one puzzle in twenty. Not proposed.

## Cross-language notes

### Convention vs. consistency (9)
| KIT.md shape | C#/F# practice | which should win |
|---|---|---|
| `find` returns null | .NET `First` throws, `FirstOrDefault`/`TryX` are soft; F# `find`/`tryFind` | **idiom** (surface). C#: finding 4. F# already does this. The adapter normalizes. |
| `grid.get` outside the grid gives none | C# cannot express `T?` for unconstrained `T`. `TryGet(out)` / `Get(p, fallback)` | **idiom**, as today. F# `tryGet` returns an option. |
| `parse` → null or a list/map | C#: `Parsed?`. F#: `option`, active pattern | **idiom** for the wrapper, **uniform** for what matches (whole string, the regexes per placeholder). |
| snake_case names, methods `len()`, `groups()` | PascalCase, properties (`Len`, `Groups`) | **idiom**, as today. |
| `Dir` as a value type with methods | C#: an `enum` + extension members. F#: union-like matching | **idiom** (finding 6/11). Uniform: the order N,E,S,W, the deltas, `from_char`'s accepted characters. |
| results by tuple `(x, M)`, `(mu, lambda)` | named value tuples (C#), F# tuples | **idiom**, as today. |
| mutable structures (`Counter`, `IntervalSet`) | C#: fine. F#: users expect immutable `Map`/`Set` | keep the mutable host types, and point F# at `Seq.countBy`. No immutable twin: it doubles the API for little gain. |
| integers are 64-bit | `long` (C#), `int64` (F#) | **uniform** semantics. Generic `Ints<T>` is an extra entry point, not a change. |
| `(x, y)` order, row-major `Point` comparison, neighbor order | the same | **uniform** (conformance pins it). |

### Strengths left unused (10)
Ordered by value. "Divergence" means how far a reader moving between SDKs would notice the
difference.

1. **C# deconstruction of arrays** (finding 2). Divergence: low. The kit functions are unchanged.
   C# gains syntax similar to Python's `a, b = ints(l)` and Go's `kit.Two`.
2. **Typed tuples from `Parsed`** (finding 3, `As<T1, T2>`) and **F# `sscanf`** (finding 12).
   Divergence: low for `As`, which is an accessor. Medium for `sscanf`, which is a second pattern
   syntax and the largest deviation proposed here. It is still worth it for F#, because it is the
   language's best feature for this exact job.
3. **Pattern matching on `Dir`** (C# `enum` + extension members, F# matching). Divergence: low on
   the surface, because the same names remain. It is an internal representation change, plus JSON
   special-casing.
4. **Generic math** (`Ints<T>`, already used for `Dijkstra` costs). Divergence: low, one extra
   overload.
5. **LINQ**: already usable, because the kit returns arrays and `IEnumerable`. Nothing to add; the
   GUIDE should name `CountBy`, `Chunk`, `Zip` and `Window`-like idioms.
6. **List patterns** (`is [var a, var b]`) and **records** for search state: they work today.
   Documenting them is enough.
7. **`Span`**: measured 4× faster for parsing, but not usable through lambdas. GUIDE only
   (finding 9).
8. **F# active patterns** beyond `Parse`/`XY`: `Dir` (finding 11), and `Scan` (finding 12).
   Divergence: low, because they sit on the F# side only.
9. **Generic `Solution.Run<T1, T2>`** (finding 5). Divergence: none visible.

Not worth it:
- An `IEnumerable` "Seq" family in C#: LINQ over arrays already composes, at +7% over a loop.
- Span kit overloads.
- F# computation expressions.
- Typed `Point<T>`: it would double the geometry API for the few puzzles that need long
  coordinates, which tuples already handle.

### Weaknesses accommodated (11)
- **"No extension-method-only APIs" in C#** (log, phase C) existed so that F# could call
  everything. F# now has its own facade, which calls the static forms. I also checked that C# 14
  extension-block methods are visible to F# when the namespace is open; only extension properties
  are not. **Drop the rule.** C# can use extension members (findings 2, 3, 6) as long as each
  extension property has a method or static that the facade can wrap.
- **`Dir` as a struct rather than an enum** came from the same pre-C# 14 thinking ("so the methods
  live on the value"). Drop it (finding 6).
- **`Parsed.Deconstruct(out object …)`** imitates dynamic languages' unpacking without the types.
  Drop it (finding 3).
- **`Find` returning null.** The kit spec's null-returning shape comes from Python and TS. In C#
  it costs `!.Value` on every call. Make the throwing form the default (finding 4).
- **The separate index and name accessor families** that Go needed were never copied: C#
  overloads. Nothing to drop.
- **F# lists for every small result.** This is the facade copying the common "list" shape, not
  F# practice, which is happy with arrays. It is also the facade's only measurable cost
  (finding 13).

### Must stay uniform (12)
- **Conformance semantics:** what `lines` drops, the `ints` sign rule, `blocks` splitting, `parse`
  placeholder regexes and whole-string matching, neighbor and `positions` order, the `(x, y)`
  convention, row-major ordering, `most_common` and `topo_sort` tie-breaks, the `crt` and `lcm`
  results, and inclusive intervals.
- **Names users carry between languages**, modulo case: `Lines`/`lines`, `Ints`, `Grid`, `Bfs`,
  `Dijkstra`, `FloodFill`, `Counter`, `Interval`, `memoize`. Extra idioms (`As`, `sscanf`,
  `Deconstruct`) are additions and must never rename these.
- **The kit pattern syntax `{name:d}`.** It must mean the same everywhere, even if F# adds
  `sscanf` on the side.
- **View and protocol messages**: the shape of what `Show`/`Viz` send, `Dir` encoded as `"E"`,
  `Point` as `[x, y]`. Finding 6 must keep `Dir`'s JSON as it is.
- **The host/guest split.** F# must stay a facade over the C# semantics: no second kit
  implementation, because conformance only proves the host plus adapter. The F# conformance
  runner going through the facade is the right check.
- **Docs layout**: the GUIDE sections that every SDK has, so a reader can compare SDKs.

### Host and guest: how to divide the idioms
The facade is mostly F#-shaped and not C#-shaped. It puts data last, curries, uses `option`
instead of null and `TryGet`, puts `Grid`/`Point`/`Counter` modules next to the types (like
FSharp.Core's `String` next to `System.String`), offers `bfsTo` / `bfsUntil` in place of
overloads, the `Parse` active pattern, and `Logf`.

Two parts remain C#-shaped:
- Values come out of `Parsed` through `r.Long "n"`. Findings 12 and 14 address that.
- The mutable `Counter`/`IntervalSet`/`UnionFind` handles, with `unit`-returning module functions.
  That is acceptable: F# users know `ResizeArray` and `Dictionary`.

The division I'd recommend:
- **C# host:** owns semantics, performance (finding 7 and the optimized build) and every
  C#-surface idiom (extension members, deconstruction, a generic `Run`), as long as each one has a
  plain static or method form the facade can call.
- **F# facade:** owns curried, data-last functions, options, active patterns, `sscanf`, and the
  choice of collection type (arrays for small hot results).
- **Neither** reimplements kit semantics.

## Open questions
1. Should `Find` (C#) throw by default, with `FindOrNull`/`TryFind` as the soft forms? That makes
   C# disagree with KIT.md's null in name but not in conformance, which the adapter covers. F#
   already works this way.
2. Should `Dir` become an enum (finding 6)? It is source-compatible for the common calls. It
   breaks `Dir.N.Index` (that becomes `(int)Dir.N`) and the `IEquatable`/`IComparable` interfaces.
3. Should F# get `sscanf`, given that it is a second pattern language? Or only `ints2`/`ints3`
   plus `parseAll`?
4. Should the grid-specialised search (finding 7) go to KIT.md as `Grid.bfs(start, passable)` for
   every SDK, or stay a C# idiom first?
5. Optimizing the build (finding 1): should it be `Optimize=true` in each project (proposed), or
   a `-c Release` in the manifests? The second keeps Debug for IDE debugging, but it splits the
   artifacts between `debug/` and `release/` and needs the change in two templates.
