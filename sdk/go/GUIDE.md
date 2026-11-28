# sdk/go — guide

**Purpose / where it fits:** this is the Go SDK for adv puzzle solutions (module `adv.local/sdk`,
Go 1.24+, developed on 1.27, standard library only). Package **`adv`** speaks the solution protocol
(`crates/adv-protocol/GUIDE.md`): it parses flags and env vars, reads stdin, dispatches on the part,
and emits NDJSON messages. Package **`kit`** is the utility library defined in `sdk/spec/KIT.md`:
input shaping, `Grid[T]`, geometry, collections, searches, math and combinatorics, plus
self-visualization. Solutions made from `templates/go` reach this module through a `replace`
directive, and the user's own helpers (`lib/go`, module `adv.local/user`) the same way.

```go
package main

import (
	"adv.local/sdk/adv"
	"adv.local/sdk/kit"
)

func part1(in *adv.Input, ctx *adv.Ctx) any {
	g := in.Grid().Show(ctx, "map", "Map")        // grid view; Set() patches it automatically
	start, goal := g.MustFind('S'), g.MustFind('E')
	r := kit.BFS(start, func(p kit.Point) []kit.Point {
		var out []kit.Point
		for _, q := range g.Neighbors4(p.X, p.Y) {
			if v, _ := g.At(q); v != '#' {
				out = append(out, q)
			}
		}
		return out
	}, func(p kit.Point) bool { return p == goal }, kit.WithViz(ctx, "map"))
	ctx.Logf("visited %d cells", len(r.Dist))
	return r.Dist[goal]
}

func part2(in *adv.Input, ctx *adv.Ctx) any {
	for _, p := range in.MustParseLines("{name:w} can fly {speed:d} km/s") {
		ctx.Value(p.Str("name"), p.Int("speed"))
	}
	return kit.LCM(in.Ints()...)
}

func main() { adv.Run(part1, part2) }
```

Run it by hand with `go run . --year 2025 --day 3 < input.txt`, which prints just the answer. adv runs it
as `go run . --event aoc --year 2025 --day 3 --part 1 --verbosity 2 --format ndjson --input sample`.

## Module map
| file | key items |
|---|---|
| [`adv/run.go`](adv/run.go) | `Run`, `RunWith` (testable, returns the exit code), `PartFunc`, `Input` (kit shaping as methods) |
| [`adv/invocation.go`](adv/invocation.go) | `Invocation`, `Format`, `InputKind`, `ParseInvocation` (an exact port of `invocation.rs`), `Args`, `Env`, `InvocationError` |
| [`adv/ctx.go`](adv/ctx.go) | `Ctx` (`Verbosity`, `Log`/`Logf`/`Debugf`/`Warnf`/`Tracef`/`LogAt`, `Progress`, `Value`, `Frame`/`Framef`, `Layout` + `Leaf`/`HSplit`/`VSplit`), the view registry, `DeclareView`/`PatchView` (kit.Emitter), and the v2 decoration tracker |
| [`adv/views.go`](adv/views.go) | view handles `TextView`, `GridView`, `ArrayView`, `MapView`, `TreeView`, `GraphView`, `CodeView`, `MemoryView`, `SeriesView`, `CustomView`, plus their shadow state; `ViewOpt` (`Title`, `Prop`, `Palette`, `Rulers`, `CellWidth`, `Directed`, `Sorted`, `Radix`, `RowWidth`) |
| [`kit/emitter.go`](kit/emitter.go) | `Emitter` interface, `Obj` (an ordered JSON object), `EncodeJSON` |
| [`kit/input.go`](kit/input.go) | `Lines`, `Blocks`/`Sections`, `Words`, `Chars`, `Ints`, `Uints`, `Floats`, `IntRows`; lazy `LinesSeq`, `BlocksSeq`, `WordsSeq`, `IntsSeq`; `Atoi`, `Two`, `Three` |
| [`kit/parse.go`](kit/parse.go) | `Parse` → `(Parsed, bool)`, `MustParse`, `ParseLines` → `[]*Parsed` (nil = no match), `MustParseLines` → `[]Parsed` (panics with the line number), `ParseSeq`; `Parsed.Int/Float/Str/Any(k)` with `k` an index or a name, `Int2/Int3/Str2/Str3`, `Ints`, `Get`, `Map` |
| [`kit/grid.go`](kit/grid.go) | `Grid[T comparable]`, `NewGrid`, `GridFromRows`, `ParseGrid` (`Grid[rune]`), `DigitGrid`, `ParseGridWith`, `MapGrid`, `All`/`Points` (iterators), `Show`/`ShowWith`/`Highlight`/`Marker`, `GridSnapshot`, `HighlightOp` |
| [`kit/geom.go`](kit/geom.go) | `Point` (`P`, `Add`, `Sub`, `Mul`, `Step`, `Move`, `Manhattan`, `Neighbors4/8`, `Less`, `Compare`; JSON `[x,y]`), `SortPoints`, `Manhattan`, `Dir` (`N E S W`, `Delta`, `TurnLeft/Right`, `Reverse`, `Char`, `Arrow`), `DirFromChar`, `MustDir` |
| [`kit/collections.go`](kit/collections.go) | `Counter[K]`, `CompareAny`, `DefaultMap[K,V]`, `Interval`, `MergeIntervals`, `IntervalSet`, `UnionFind` |
| [`kit/search.go`](kit/search.go) | `BFS`, `BFSOrder`, `DFS`, `Dijkstra`, `AStar`, `Edge[N]`, `SearchResult` (`PathTo`), `FloodFill`, `Regions`, `TopoSort`, `TopoSortFunc`, `FindCycle`, `NthState` |
| [`kit/math.go`](kit/math.go) | `GCD`, `LCM`, `CRT`/`CRTBig` (math/big), `Shoelace`, `LatticePoints`, `BinarySearch`, `Memo`, `Memoize`, `Combinations`, `Permutations`, `CombinationsSeq`, `PermutationsSeq`, `Number`, `Sum`, `Product`, `Abs`, `Sign` |
| [`kit/seq/seq.go`](kit/seq/seq.go) | iterator combinators: `Map`, `Filter`, `Take`, `Skip`, `Enumerate`, `Chunk`, `Window`, `Zip`, `Sum`, `Count`, `CountFunc`, `Reduce` |
| [`kit/viz.go`](kit/viz.go) | `SearchOption`, `WithViz`, `VizEvery`, `Positioned` |
| [`kit/conformance_test.go`](kit/conformance_test.go) | the conformance runner and all adapters from `sdk/spec/GUIDE.md` |
| [`examples/demo/main.go`](examples/demo/main.go) | a demo solution for the e2e tests (sum the ints, plus a grid shown over a few frames) |

## Data flow & concurrency model
1. `Run` calls `RunWith(os.Args[1:], os.LookupEnv, stdin, stdout, stderr, …)` ([adv/run.go:37](adv/run.go#L37)).
   - `ParseInvocation` ([adv/invocation.go:71](adv/invocation.go#L71)) uses the Rust rules: `--f v` or `--f=v`, last one wins, a trailing `--f` with no value counts as absent, unknown flags are ignored, `ADV_F` is the fallback, and `--year`/`--day` default to 0 (unknown) for manual runs.
   - Bad arguments print `adv: …` to stderr and exit 2.
2. `NewCtx` wraps stdout in a 64 KiB `bufio.Writer`. In ndjson mode, `hello` is sent first. Stdin is read fully, the part function runs, then dirty views and any pending progress are flushed, and finally comes `answer` (`fmt.Sprint(result)`) or plain `answer\n`. The deferred `Flush` always runs.
3. **Errors:** a panic, a returned non-nil `error`, a `nil` result or a missing part produces an `error` message (in plain mode, `error: …` on stderr) and exit 1. Panics also print their stack to stderr.
4. **Buffering:** every message goes through `Ctx.write`, which also flushes when 50 ms have passed since the last flush. `Frame` always flushes, so the companion sees output live without a syscall per message. `Progress` is throttled to one message per 50 ms, but the latest value and `done == total` are always delivered.
5. **Gating** (`Ctx.verb`, the effective verbosity): 0 means nothing but the answer; 1 adds `log`/`progress`/`value`; 2 adds `view`/`snapshot`/`layout`/`frame`; 3 adds every `patch`.
   - **Frames are only sent at ≥ 2.** At verbosity 1 (the default for real input) a hot loop calling `Frame` costs nothing.
   - **Plain format** (a human run) caps the effective verbosity at 1. Logs and values go to stderr, and stdout carries only the answer.
6. **Verbosity 2 and the shadow state.** Patches are not sent at verbosity 2, so each view keeps enough state to re-send a snapshot at the next `Frame`:
   - **Built-in handles** ([adv/views.go](adv/views.go)) keep a *shadow* copy of their snapshot data: grid cells, array items, map entries, tree nodes, graph nodes/edges, code lines + pc, memory cells, series, text. Every data op is applied to the shadow ([`handle.send`, adv/views.go:91](adv/views.go#L91)) and marks the view dirty.
   - **kit structures** are their own shadow. `Grid.Show` registers `g.snapshotData` through `Emitter.DeclareView`, and `Grid.Set` calls `Emitter.PatchView`.
   - **Decorations.** A snapshot clears highlights in the renderer, so non-snapshot "decoration" ops are kept in a generic tracker ([`decorations`, adv/ctx.go:412](adv/ctx.go#L412)) and re-sent as one coalesced `patch` right after each frame snapshot. Decoration ops are `highlight` (per style, an ordered set of the elements of every list field), `clear_highlight`, `marker`/`clear_markers`, `pointer` and `annotate`. Without this, search visualizations would be invisible at verbosity 2.
   - `Frame` ([adv/ctx.go:226](adv/ctx.go#L226)) runs `flushDirty`: for each dirty view, in declaration order, it sends `snapshot` and then the decoration `patch`, and then the `frame` itself.
   - An explicit handle `Snapshot(...)` replaces the shadow and clears its decorations. It is sent immediately at verbosity 3 and at the next frame at verbosity 2.
   - At verbosity 3 no shadow is maintained, since every op goes straight out.
   - Below 2, `ctx.Grid(...)` and the others return an inert handle (`v == nil`), and every method is a single nil check that never copies its arguments.
7. **Dependency direction:** `adv` imports `kit`, and kit never imports adv. Kit declares the small [`kit.Emitter`](kit/emitter.go#L20) interface (`Verbosity`, `Frame`, `DeclareView`, `PatchView`), and `*adv.Ctx` satisfies it (`var _ kit.Emitter = (*Ctx)(nil)`). This keeps `Input` in adv with kit methods, keeps kit usable and testable on its own (a fake emitter in `kit_test.go`), and gives both packages a shared op encoding (`kit.Obj`).
8. **Concurrency:** `Ctx` is safe for concurrent use. One mutex guards the writer, the view registry and the shadows. Kit structures are not synchronized.
9. **JSON:** messages are `kit.Obj` values, which are ordered key/value lists, so key order matches serde's struct order (`{"$adv":"patch","id":…,"ops":[{"op":"set","x":0,"y":0,"v":"."}]}`). HTML escaping is off, and values that cannot be encoded fall back to their `fmt.Sprint` string.

### Search visualization
`kit.WithViz(ctx, "map")` (with `kit.VizEvery(n)` for Dijkstra/A*) works with `BFS`, `BFSOrder`, `Dijkstra`, `AStar` and `FloodFill`.
- Nodes that are a `kit.Point`, or that implement `kit.Positioned` (`Pos() Point`, for state structs like position + direction), are drawn as follows: popped nodes are highlighted `visited`, the open set `frontier`, and the final path `path`.
- There is one `Frame` per BFS layer, or per N pops.
- Below verbosity 2, `newSearchViz` returns nil, and the cost is one nil check per node.

## Extension points
- **Add a kit function:**
  1. Specify it in `sdk/spec/KIT.md` and add cases to `sdk/spec/kit/*.json`. Add an adapter row to `sdk/spec/GUIDE.md` if a new adapter is needed.
  2. Implement it in the matching `kit/*.go` file with a doc comment. Keep it generic where it makes sense, and prefer `int` (64-bit on every supported platform).
  3. Add the adapter to the `adapters` map in [kit/conformance_test.go:171](kit/conformance_test.go#L171). Adapters convert args from JSON (`json.Number`) and return JSON-shaped values; `nil` means null. Unknown adapters fail the run, so steps 1 and 3 go together.
  4. Run `go test ./...` in `sdk/go` and `cargo xtask sdk-test go`.
- **Add a view kind:** add the schema to `crates/adv-protocol/src/views.rs` first. Then add a handle type in `adv/views.go` that embeds `handle`, keeps a shadow, and has a `data()` snapshot func and one method per op that calls `send(op, applyToShadow)`. If the kind has new sticky non-snapshot ops, teach `decorations.apply` about them. Add a shape test to `TestViewShapes`.
- **Visualize your own structure:** call `ctx.DeclareView(id, kind, title, props, snapshotFunc)` and `ctx.PatchView(id, kit.Obj{"op", …})`, or use `ctx.Custom(kind, id, props)` for opaque custom-renderer data.
- **Add a message type:** add a `Ctx` method that builds a `kit.Obj{"$adv", "<type>", …}`, gated on the right verbosity, and writes it under `c.mu`. Add a string test in `adv_test.go`.

## Testing
- `cd sdk/go && go test ./...` (or `cargo xtask sdk-test go` from the repo root, which sets `ADV_SPEC_DIR`):
  - **`kit/conformance_test.go`** runs all 92 cases from `sdk/spec/kit/*.json`, or from `$ADV_SPEC_DIR` (default `../../spec/kit`). Comparison is deep and numeric (int64-exact, floats within 1e-9 abs/rel), ignores key order, and maps null to `nil`. Failures print `FAIL suite/name: expected … got …`, and the summary line is `go kit conformance: N passed, M failed`. Use `-v` to also see `PASS` lines. Unknown adapters and adapter panics count as failures.
  - **`kit/kit_test.go`** covers `Parsed` getters, `Obj` encoding, CRT beyond int32 products, the collections, the searches with paths, transforms, and instrumentation gating with a fake emitter.
  - **`adv/adv_test.go`** covers:
    - invocation parsing, ported from the Rust tests (roundtrip, env fallback + `=` + unknown flags, errors, trailing flag, last-wins)
    - exact wire strings (`{"$adv":"answer","value":"7"}`, `{"$adv":"frame"}`, log/progress/value/layout/error)
    - plain mode, and gating at verbosity 0/1/2/3
    - v2 snapshot + decoration coalescing, and every view kind's op shapes
    - kit `Grid.Show` auto-patching at v2 and v3, search viz frames, and panic/error/missing-part/bad-args exit codes
- `go vet ./...` and `gofmt -l .` are clean.
- The demo runs by hand: `printf '1 2 3\n10 -4\n' | go run ./examples/demo --year 2025 --day 1 --format ndjson --verbosity 2`.

## Known limitations / TODO
- **`--year`/`--day` default to 0**, as in `invocation.rs`, so `go run . < input.txt` works by hand. The companion always passes them.
- **Answers use `fmt.Sprint`**, so floats print in `%v` form (`1e+06`). Return an int or a formatted string.
- **Output from `fmt.Println` in a solution** bypasses the SDK buffer. In ndjson mode it can interleave out of order with SDK messages. It cannot replace the answer, because the explicit `answer` message wins. Prefer `ctx.Log`.
- **The v2 decoration tracker is generic** and does not adjust indices on structural ops: highlights on an array do not shift after `Insert`/`Remove`, and `Resize` keeps out-of-range grid highlights. Styles are re-sent in order of last use. The renderer's handling of overlapping styles decides what is drawn.
- **`CustomView.Patch` is dropped at verbosity 2**, because the data is opaque. Call `Snapshot` when the state changes; the latest snapshot is re-sent at frames.
- **`Grid[rune]` / `Grid[byte]` cells render as characters**, and `rune` is `int32`, so a numeric `Grid[int32]` renders as characters too. Use `int` for numbers.
- **`Counter.MostCommon` ties** are ordered by `CompareAny`: numbers, strings, bools and Points natively, types with `Compare(T) int`, and anything else by its `fmt.Sprint` string.
- **`CRT` panics if the result overflows `int`.** Use `CRTBig` then.
- **Parsed keys are `any`.** `p.Int(0)` and `p.Int("x")` are the same method, so `p.Int(1.5)` compiles and panics at run time. Cost: about +0.5 ns per call over a typed index, no allocation.
- **`{:d}` captures are `int64`**, so `p.Int` returns `int64` even though `kit.Ints` returns `[]int` (ints there are usually indices and lengths). On every platform Go supports here both are 64 bits; cast where you mix them.
- **Iterators cost a little.** A chain of `LinesSeq`/`IntsSeq` and `kit/seq` combinators allocates nothing for the chain and runs about as fast as building slices, but about 20% slower than a hand-written loop (measured: docs/sdk-review/go.md). A sequence can be ranged again, but redoes its work each time. `seq.Zip` uses `iter.Pull` and is slower per element. `CombinationsSeq`, `PermutationsSeq` and `seq.Window` reuse the yielded slice: `slices.Clone` it to keep it.
- **Use the standard library** for what it already does well: `slices.Max/Min/Sort/Index/Collect/Sorted`, `maps.Keys/Collect`, `strings.Cut`.
