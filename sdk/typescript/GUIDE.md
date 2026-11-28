# sdk/typescript — guide
**Purpose / where it fits:** this is the TypeScript SDK for adv puzzle solutions. It has no
dependencies and no build step: Node ≥ 23.6 runs `.ts` files directly through native type
stripping, so everything here is *erasable* TypeScript. That means no `enum`, `namespace` or
parameter properties, `import type` for types, and `.ts` extensions on relative imports.
[`adv.ts`](adv.ts) speaks the solution protocol ([adv-protocol GUIDE](../../crates/adv-protocol/GUIDE.md)).
[`kit.ts`](kit.ts) is the utility library defined in [`sdk/spec/KIT.md`](../spec/KIT.md).
Solutions are scaffolded from [`templates/typescript`](../../templates/typescript) and import
both files by relative path (`{{sdk_rel}}/sdk/typescript/adv.ts`), plus the user's own
[`lib/typescript/user.ts`](../../lib/typescript/user.ts). The design mirrors the Rust SDK
([crates/adv-sdk/GUIDE.md](../../crates/adv-sdk/GUIDE.md)) and the Go SDK ([sdk/go/GUIDE.md](../go/GUIDE.md)).

## Using it
```ts
import { run, layout, todo, type Ctx, type Input } from "../../../../sdk/typescript/adv.ts";
import { bfs, dijkstra, HashMap, Point, lcm, memoize } from "../../../../sdk/typescript/kit.ts";

function part1(input: Input, ctx: Ctx) {
  const g = input.grid();                                  // Grid<string>
  g.show(ctx, "map", { title: "Map", palette: { "#": "#666666" } });
  const start = g.find("S")!, goal = g.find("E")!;
  // draws frontier/visited/path on "map", one frame per BFS layer
  const r = bfs(start, (p) => g.neighbors4(p).filter((q) => g.get(q) !== "#"), (p) => p.equals(goal),
                { viz: [ctx, "map"] });
  g.set(goal, "X");                                        // patches the shown view
  ctx.frame("done");
  return r.goalDist;
}

async function part2(input: Input, ctx: Ctx) {             // async parts are awaited
  const regs = ctx.map("regs", {}, { sorted: true });
  const code = ctx.code("prog", input.lines());
  ctx.layout(layout.row("prog", "regs"));
  input.parseLines<{ op: string; arg: number }>("{op:w} {arg:d}").forEach((p, pc) => {
    code.pc(pc);
    regs.set(p!.op, p!.arg);
    ctx.frame(() => `pc ${pc}`);                          // label only built when frames are on
    ctx.progress(pc + 1, input.lines().length);
  });
  ctx.log("ran", input.lines().length, "instructions");   // formatted like console.log
  return lcm(input.ints());                                // number, or bigint beyond 2^53
}

run(part1, part2);                                         // a part may be null (or `return todo()`)
```
Run it by hand with `node main.ts --part 2 < input.txt`. This uses plain format and verbosity 0,
so it prints only the answer, and `--year`/`--day` default to 0. The companion runs
`node main.ts --event aoc --year 2025 --day 3 --part 1 --verbosity 2 --format ndjson --input sample`.
The demo is [`examples/demo.ts`](examples/demo.ts); try
`printf '1 2 3\n10 -4\n' | node sdk/typescript/examples/demo.ts --format ndjson --verbosity 2`.

### Hashing (Points in Maps and Sets)
JavaScript has no value hashing: `new Map().set(new Point(1, 2), 1).get(new Point(1, 2))` is
`undefined`. The kit uses one rule throughout, `keyOf(v)`:
- **Primitives** are their own key.
- **`Point`** uses `p.key()`. For integer |x|, |y| < 2^25 this is the number `(y+2^25)·2^26 + (x+2^25)`; otherwise it is the string `"x,y"`. Both forms are injective, and `Point.fromKey(k)` inverts them.
- **Objects with a `key()` method** use it. `Dir` has one.
- **Other objects and arrays** use their JSON text, so `[Point, Dir]` states work. Object key order matters, though.

`HashMap<K, V>`, `HashSet<T>`, `Counter`, `DefaultMap`, every search result (`r.dist.get(p)`),
`memoize`, `findCycle`/`nthState` and `topoSort` all key by `keyOf`. You can also do it by hand
with `new Map<number | string, V>()` and `p.key()`. For hot loops over composite states, pass a
numeric key function, for example `{ key: (s) => s.p.key() * 4 + s.d.index }`.

## Module map
| file | key items |
|---|---|
| [`adv.ts`](adv.ts) | `run`, `runWith` (testable, resolves to the exit code), `Part`, `RunOptions`, `EXIT`, `todo`/`NotImplementedError`, `parseInvocation`/`Invocation`/`InvocationError`, `Input` (kit shaping as methods), `Ctx` (`verbosity`, `viz`, `vizPatches`, `part`, `isSample`, `log`/`trace`/`debug`/`warn`/`error`/`logAt`, `progress`, `value`, `frame`, `layout`, `flush`, view constructors `grid`/`gridCells`/`array`/`map`/`tree`/`graph`/`code`/`memory`/`series`/`text`/`custom`, `findGrid`, `Ctx.toWriter`/`Ctx.silent`), `layout` builders, view handles (`GridView` … `CustomView`), `ViewOptions`, `Emitter` (output core), per-kind `*Shadow` mirrors, `encodeJSON`, `writeFdSync` |
| [`kit.ts`](kit.ts) | input: `lines`, `blocks`/`sections`, `words`, `chars`, `ints`, `bigInts`, `uints`, `floats`, `intRows`, `grid`, `digitGrid`, `parse`, `parseLines`. Hashing: `keyOf`, `compareNatural`, `HashMap`, `HashSet`. Geometry: `Point` (`pt`), `Dir`, `manhattan`, `Pos`. `Grid<T>` (with `show`). Collections: `Counter`, `DefaultMap`, `Interval`, `IntervalSet`, `UnionFind`, `Heap`. Viz: `Viz`, `VizTarget`, `SearchOptions`. Algorithms: `bfs`, `dfs`, `dijkstra`, `astar`, `floodFill`, `regions`, `topoSort`, `findCycle`, `nthState`, `memoize`, `gcd`, `lcm`, `egcd`, `modInv`, `modPow`, `crt`, `toSafe`, `shoelace`, `latticePoints`, `combinations`, `permutations` (generators), `binarySearch` |
| [`conformance.ts`](conformance.ts) | the kit conformance runner, with every adapter of [`sdk/spec/GUIDE.md`](../spec/GUIDE.md) |
| [`tests/protocol.test.ts`](tests/protocol.test.ts) | `node:test` protocol tests |
| [`examples/demo.ts`](examples/demo.ts) | the e2e demo (same puzzle as the Go demo) |
| `package.json`, `tsconfig.json` | `"type": "module"`; editor-only TS settings (`erasableSyntaxOnly`, `allowImportingTsExtensions`, `noEmit`). tsc is never required. |

## Data flow & concurrency model
1. **Start-up.** `run(part1, part2, options?)` calls `runWith(options, …)` and then `process.exit(code)`.
   - `hello` sends `typescript/0.1`, or `javascript/0.1.0` when the main script is `.js`/`.mjs`/`.cjs` (the javascript guest); `options.sdk` overrides both.
   - `parseInvocation` is an exact port of `invocation.rs`: `--f v` / `--f=v`, last one wins, a trailing `--f` counts as absent, unknown flags are ignored, `ADV_F` is the fallback, and `--year`/`--day` default to 0.
   - Bad flags print `adv-sdk: …` to stderr and exit 2.
   - Stdin is read with `fs.readFileSync(0)`, decoded as lossy UTF-8, and a leading BOM is dropped. This helps with PowerShell pipes.
2. **The part.** `hello` is sent in ndjson mode, and then the part runs.
   - A returned Promise is awaited.
   - `em.finish()` flushes pending progress, declares any pending views, and (at v2) syncs dirty views. Then comes `answer` (`String(result)`), or `answer\n` in plain format.
   - Everything is single-threaded. `Ctx`, the view handles, a shown `Grid` and a `Viz` share one `Emitter`.
3. **Output.** Output goes into an in-memory string buffer and is written with synchronous `fs.writeSync(1, …)` calls.
   - Async stdout writes on pipes can be lost at `process.exit`, so the SDK never uses them.
   - The buffer is written when it reaches 64 KiB, at most every 50 ms when a message completes, and at exit.
   - `EAGAIN` on non-blocking pipes is retried, and partial writes are continued. `EPIPE` (the companion killed the run) silently stops output.
   - Consecutive ops on the same view are coalesced into one `patch` line of up to 1024 ops. Any other message closes the line first, so ordering is exact.
   - Progress is throttled to one message per 20 ms. The latest value is held and sent at the next frame or at exit, and `done >= total` is sent immediately.
   - In a micro-benchmark, 1M `Grid.set` calls take about 0.24 s at v3 (35 MB of output) and about 0.09 s at v2.
4. **Gating** (effective verbosity = clamp(0..3), capped at 1 in plain format):
   - 0: answer only.
   - 1: adds `log`, `progress` and `value`.
   - 2: adds `view`, `snapshot`, `layout` and `frame`.
   - 3: adds every `patch`.

   In plain format, logs (and `name = value` lines) go to stderr. Below 2, view constructors return inert handles whose methods return after one null check, and `ctx.frame(() => …)` never calls its label function.
5. **Lazy declaration.** `ctx.grid(…)` records the view. The `view` and initial `snapshot` lines are written just before the next output (or at `flush`), so chained builders such as `.title()` and `.palette()` are free. Calling a builder after the view was sent re-declares it with a snapshot of the mirror.
6. **Verbosity 2 and the shadow state** (same model as Rust). Every declared view keeps a per-kind mirror (`*Shadow` in adv.ts), and every op updates it.
   - **Data ops** mark the view data-dirty. At the next `frame()` the SDK sends a `snapshot`, followed by one `patch` that re-applies the sticky decorations:
     - highlights, grouped by style and sorted
     - grid markers
     - array/memory pointers
     - code annotations
   - **Decoration-only changes** send a single patch: `clear_highlight` (plus `clear_markers` for grids), then every current highlight and marker. Pointer and annotation changes count as data changes.
   - **Highlight model:** the latest style per target. `clear_highlight(style)` drops the targets with that style.
   - **Explicit snapshots:** `view.snapshot(…)` replaces the mirror and drops its decorations. It is sent immediately at v3, or at the next frame at v2.
   - **Custom kinds** are opaque: ops are queued and sent as one patch at the frame, after the latest snapshot if it changed.
   - At the end of a run, dirty views are synced before the `answer`, without a frame.
7. **`console.*` capture.** While a part runs, `console.log/info/debug/trace/warn/error` are redirected; pass `captureConsole: false` to `runWith` to disable this. In ndjson they become ungated `log` messages at the matching level and go through the same buffer, so their ordering is exact. In plain format they go to stderr, so stdout carries only the answer. They are restored afterwards.
8. **Exit codes** (`EXIT`):
   - **0:** success.
   - **1:** the part threw or rejected, or returned `undefined`/`null`. The `error` message includes the first non-SDK stack location, and the stack also goes to stderr.
   - **2:** usage: a bad flag value, or a part other than 1/2.
   - **3:** the part is `null`/missing, or it threw `NotImplementedError` (`return todo()`).

   These match the Rust SDK's meanings. Rust uses 101 for panics; this SDK uses 1, the Node convention and Go's choice.
9. **Kit ↔ protocol dependency.** `adv.ts` imports `kit.ts` (for `Input`). `kit.ts` imports only *types* from `adv.ts` (`import type`, erased at run time), so there is no runtime import cycle. `Grid.show` and `Viz` drive the context through its public methods (`ctx.gridCells`, `ctx.findGrid`, `ctx.frame`).

### Search visualization
`bfs`, `dijkstra`, `astar` and `floodFill` accept `{ viz }`. The target is `[ctx, "viewId"]`,
`{ ctx, view, every }` or `new Viz(ctx, id, every)`, and it must name a grid view, usually from
`grid.show(ctx, id)`; otherwise a warning is logged and the search stays inert.
- Expanded nodes are drawn as `visited`, the open set as `frontier`, and the final path as `path` (frames labelled `path`, or `done` when there is no path).
- There is one frame per BFS or fill layer (`bfs depth N`, `fill N`), and one per `every` pops for Dijkstra/A* (`pop N`). These are the same labels as Rust.
- Nodes are drawn when they are a `Point`, `{x, y}`, `[x, y]`, an object with a `pos` Point (or a `pos()` method), or an array starting with a Point (`[Point, Dir]`).

## Extension points
- **Add a kit function (spec-first):**
  1. Document it in `sdk/spec/KIT.md`, add cases to `sdk/spec/kit/*.json`, and add an adapter row to `sdk/spec/GUIDE.md`.
  2. Implement it in [`kit.ts`](kit.ts) with a doc comment. Use camelCase, accept `Pos` for coordinates, key by `keyOf` (with an optional `key` parameter), and return `number` (or `toSafe(bigint)` where results can exceed 2^53).
  3. Add the adapter to the `adapters` table in [`conformance.ts`](conformance.ts). Adapters return JSON-shaped values; `undefined` becomes `null`, Points become `[x, y]` and bigints become numbers. Unknown adapters fail the run.
  4. Run `node sdk/typescript/conformance.ts` and `cargo xtask sdk-test typescript`.
- **Instrument a kit structure:** give it `show(ctx, id, opts)`. It should build a view through `ctx` (only when `ctx.viz`), keep the handle when `handle.enabled`, and have its mutators call the handle's typed methods (see `Grid.show`/`Grid.set`).
- **Add a view kind / op** after `adv-protocol` gains it:
  1. Add a `*Shadow` class (`apply` → `DATA`/`DECO`, `data`, `decorations`, `reset`) in [`adv.ts`](adv.ts).
  2. Add a handle class extending `View`, with one method per op that starts with `if (this.slot !== null)`.
  3. Add a `Ctx` constructor, and a shape test.
- **Host a guest language** (JS today; deno/bun later): it imports this SDK as is and sets `RunOptions.sdk` (or extend `defaultSdkName`) so `hello` names the guest; `lang-check` requires `<id>/…`.
- **Add a message type:** add an `Emitter` method that writes the exact JSON (keys in serde field order) through `line()`, gate it in a `Ctx` method, and add a wire-string test.

## Testing
- `node sdk/typescript/conformance.ts [-v]` (or `cargo xtask sdk-test typescript`, which sets `ADV_SPEC_DIR`) runs all 92 cases. Comparison is deep, numeric, floats within 1e-9 abs/rel, and key order is ignored. The output is `FAIL suite/name: expected … got …` per failure, `PASS` lines with `-v`, and a summary line.
- `node --test "sdk/typescript/tests/*.test.ts"` (Node 25 needs a file or glob, not a bare directory) runs 27 protocol tests:
  - invocation parsing: roundtrip, `--f=v`, unknown flags, env fallback, last-wins, trailing flag, year/day default 0, errors
  - exact wire strings (`{"$adv":"answer","value":"7"}`, log/progress/value/frame/layout/error, bigint values and answers)
  - gating at 0–3, and plain mode
  - v2 snapshot + decoration re-send, latest-style highlights, end-of-run sync, custom op queueing, every kind's snapshot shape
  - v3 coalescing (200k ops, 1024 per line)
  - `Grid.show` auto-patching, BFS/Dijkstra viz frames, a missing viz view
  - async parts, every exit code, `console.*` capture, BOM stripping
- The template was verified by rendering it into `solutions/_tmp_check/2025/01` (with `sdk_rel = ../../../..`). It ran in plain and ndjson mode with flags and a sample on stdin, and `part2` reported "not implemented yet … at main.ts:32" with exit 3. The render was then deleted.

## Known limitations / TODO
- **Stack depth.** Node's default stack (~10k frames) can overflow in deep recursion such as a memoized DFS. Rust runs parts on a 256 MiB thread; this SDK does not (yet). Workarounds are to write the recursion iteratively or run `node --stack-size=…` (which can segfault if set beyond the OS thread stack). A future option could run the part in a `Worker` with `resourceLimits.stackSizeMb`.
- **Precision.** `ints`/`parse` return `number`, which is exact only up to 2^53; use `bigInts` for larger values. `crt`/`lcm`/`modPow` return a `bigint` when the result is unsafe, so the type is `number | bigint`.
- **`keyOf` for plain objects** uses JSON text, so key order matters and it is slower than a custom numeric key.
- **Mirrors do not shift decorations** on structural ops: array insert/remove, code insert/delete line, and grid resize keep their highlight indices.
- **Writes to `grid.cells` bypass instrumentation.** Use `set`.
- **Only grid views can be search `Viz` targets.**
