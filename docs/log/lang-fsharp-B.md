# lang/fsharp, phase B (views, tier 2, guest of csharp)

## 2026-11-28 · lang/fsharp-B

### What was built
- No emitter of its own: F# uses the C# host's views (tier 2, full shadows), so `lang.toml` now
  says `tier = 2`, `t2 = "full"` (it reflects what the SDK sends).
- `sdk/fsharp/src/Views.fs` (new, `[<AutoOpen>] module Adv.FSharpViews`, compiled after Adv.fs):
  `frame ctx label`, `frameWith ctx (fun () -> label)`, `layout ctx root`, `jsonObj fields`
  (a `Dictionary<string, obj>`), and extension-member overloads taking F# reference tuples /
  arrays / lists where the host takes value tuples or `IEnumerable<IEnumerable<T>>`:
  `ctx.Grid(id, 'T[] seq | 'T list seq)`, `ctx.Map(id, (k * v) seq)`, `ctx.Tree(id, (id * label *
  parent option) seq)`, `ctx.Custom(kind, id, (string * obj) seq, ?data, ?title)`,
  `GridView.Set((x, y), v)`/`SetMany`/`Highlight`/`Palette`/`Snapshot`, `MapView.Update`/`Snapshot`,
  `TreeView.Snapshot`, `GraphView.Highlight`/`HighlightEdges`/`Snapshot`, `SeriesView.Snapshot`,
  `CustomView.Op`.
- `src/Adv.fs`: `SdkName = "fsharp/0.1.0"`; `run`, `run1`, `execute` set the host's
  `Emitter.SdkName` (hook added by csharp-B), so `hello` says `fsharp/0.1.0`.
- Probe: tier 2 step (`ctx.Grid("probe", [ "#.."; "..#" ]).Title("Probe")`, `grid.Set(1, 0, "@")`,
  `frame ctx "f1"`).
- `templates/fsharp/main.fs.tmpl`: three view hint lines.
- GUIDE.md: tier 2, a "Views from F#" section (example + why the overloads), module map rows,
  limitations updated (the SdkName and `(at Solution.cs:154)` limitations are gone with the host
  hooks; new: F# Map/dict/records are not JSON objects in the host encoder).

### Commands and outcomes
- `MISE_ENV=fsharp mise exec -- dotnet build sdk/fsharp/Adv.FSharp.fsproj`: clean.
- `MISE_ENV=fsharp mise exec -- cargo xtask lang-check fsharp`: `16 passed, 0 failed, 0 skipped
  (above tier 2)` on the first run with the probe step, and again at the end.
- Scratch solution `solutions/lang-dev/fsharp/a/b/views` exercising every view kind and overload:
  first build failed with FS0041 twice: `ctx.Grid("g4", char[][])` (F# does not treat `char[][]`
  as `IEnumerable<IEnumerable<char>>`, no variance) and `s.Snapshot [ "c", [ 1.0; 2.0 ] ]` (list
  not `seq<float>` inside a tuple). Added the `'T[] seq` / `'T list seq` grid overloads and made the
  series overload `seq<string * #seq<float>>`. Then: verbosity 3 → every op, coalesced per view,
  correct JSON for all kinds and the layout; verbosity 2 → one snapshot of `map` at the frame plus
  the decorations patch; verbosity 1 → hello + answer only; plain → just `2`.
  `hello` = `{"sdk":"fsharp/0.1.0"}`. A one-line `notImplemented ()` part now reports
  `part 2 is not implemented yet` with no `(at Solution.cs:...)` (exit 3).
- `ctx.Value("m", Map [ "a", 1 ])` and `dict` → `["[a, 1]"]`; `jsonObj [ "a", box 1 ]` → `{"a":1}`.
  Documented as a limitation; request below.

### Catalog corrections
- Effort for phase B: S (matches): ~110 lines of facade, the host API is usable as is.
- F# method calls do no variance or tuple conversion: `(x, y)` lists, `char[][]`, nested lists all
  need facade overloads over a C# host taking value tuples / `IEnumerable<IEnumerable<T>>`.
- Extension members with the same name as the host's methods overload fine (intrinsic wins when
  both apply; the F#-tuple one is picked otherwise).

### Requests for integration
- C# host (`sdk/csharp/src/Json.cs`): encode generic `IDictionary<K,V>` / `IReadOnlyDictionary<K,V>`
  (F# `Map`, `dict`) as objects, and maybe `KeyValuePair` as a pair, so `ctx.Value("m", Map ...)`
  works without `jsonObj`. Not blocking.

### Known limitations
- F# `Map`/`dict`/records/unions are not JSON objects (see above); `runWith` does not set the SDK
  name; everything else is the host's.
