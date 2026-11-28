# sdk/dart — guide
**Language version:** Dart 3.14 (developed and tested with 3.14.1 stable; toolchain in
[`mise.dart.toml`](../../mise.dart.toml)). Only `dart:` libraries are used; no pubspec, no
packages.

**Purpose / where it fits:** the Dart SDK for adv puzzle solutions. [`adv.dart`](adv.dart)
speaks the solution protocol of [`crates/adv-protocol/GUIDE.md`](../../crates/adv-protocol/GUIDE.md):
it parses flags and env, reads stdin, dispatches on the part and emits NDJSON. It is a port of the
Python SDK's tier 1 ([`sdk/python/adv/_invocation.py`](../python/adv/_invocation.py) and
`__init__.py`, of `_emit.py` + `_views.py` for views, and of `kit/` + `conformance.py` for the
kit). Tier: **3**, T2 **lite** (protocol, logs, values, progress, every view kind with no
shadows (see "Views"), and the whole kit of [`sdk/spec/KIT.md`](../spec/KIT.md)).

## Using it
```dart
import '../../../sdk/dart/adv.dart';      // the template writes the right {{sdk_rel}}
import '../../../lib/dart/user.dart';     // your own helpers (optional)

Object? part1(Input inp, Ctx ctx) {        // inp.text is the raw input
  final rows = inp.intRows();
  ctx.log('${rows.length} rows');
  ctx.value('first', rows.first);
  for (var i = 0; i < rows.length; i++) {
    ctx.progress(i + 1, total: rows.length);
  }
  ctx.debug(() => 'expensive: ${rows.map(sum).toList()}');   // closure only called if logging
  return sum(rows.map(sum));
}

Object? part2(Input inp, Ctx ctx) => throw UnimplementedError();

void main(List<String> args) => run(args, part1, part2);
```
By hand: `dart main.dart --part 1 < input.txt` prints only the answer (`--year`/`--day` default
to 0; logs go to stderr with `--verbosity 1`). adv runs
`dart main.dart --event aoc --year 2025 --day 3 --part 1 --verbosity 2 --format ndjson --input sample`.

A part returns anything (stringified with `toString()`), or a `Future` of it. `null` is an error
(exit 1, "missing return?"). `throw UnimplementedError()` (or omitting `part2`) exits 3. Any other
throw (`Exception`, `Error`, `StackOverflowError`, ...) is reported as an `error` message
`part N failed: <e> (at main.dart:12)` with the trace on stderr, exit 1. Bad flags exit 2.

## Kit
`adv.dart` exports the kit too, so one import gives everything (`sdk/spec/KIT.md`, camelCase):
```dart
Object? part1(Input inp, Ctx ctx) {
  final g = inp.grid();                                 // Grid<String>
  g.show(ctx, 'map', title: 'Maze');                    // later g.set(..) patch the view
  final start = g.find('S')!, end = g.find('E')!;
  final r = bfs(start, (p) => [for (final q in g.neighbors4At(p)) if (g[q] != '#') q],
      isGoal: (p) => p == end, viz: Viz(ctx, 'map'));  // frontier/visited/path, a frame per layer
  return r.goalDist;
}
```
- **Input** (top-level functions and `Input` methods): `lines`, `blocks`/`sections`, `words`,
  `chars`, `ints`, `uints`, `floats`, `intRows`, `grid`, `digitGrid`, `parse`, `parseLines`.
  `parse` returns a `List<Object>` (unnamed placeholders), a `Map<String, Object>` (named) or
  null, made for Dart patterns: `if (parse('{:d},{:d}', l) case [int x, int y]) ...`,
  `case {'name': String n, 'speed': int v}`. `ParsePattern(p)` precompiles (`Pattern` is taken
  by `dart:core`); bad patterns throw `PatternError`.
- **`Grid<T>`**: `Grid(cells)`, `Grid.filled(w, h, v)` (KIT `new`), `Grid.generate`,
  `Grid.parse`, `Grid.parseWith`; `width`, `height`, `cells`. Coordinates come as `(x, y)` ints,
  with a `...At(Point)` twin: `get`/`getAt` (null outside), `set`/`setAt`, `inBounds`/`contains`,
  `neighbors4`/`neighbors4At`, `neighbors8`/`neighbors8At`; `g[p]` / `g[p] = v` throw
  `RangeError` outside. Plus `getWrap`, `find`, `findAll`, `count`, `countWhere`, `positions`,
  `entries` (`(Point, T)` records), `rows`, `cols`, `row`, `col`, `transpose`, `rotateCw`,
  `rotateCcw`, `flipH`, `flipV`, `map`, `copy`, `fill`, `toString` (also a good hash key for a grid
  state), `show(ctx, id, title:, palette:)`, `view`, `unlink`.
- **Geometry**: `Point(x, y)` (immutable, hashable, `+ - * unary-`, row-major `compareTo`/`<`,
  `manhattan`, `neighbors4`, `neighbors8`, `step(dir, n)`, `Point.of` from records/lists,
  `toJson` = `[x, y]`), `Dir` (`Dir.n/e/s/w`, `delta`, `dx`/`dy`, `turnLeft`, `turnRight`,
  `reverse`, `Dir.fromChar`, `Dir.tryFromChar`, `toChar`, `arrow`), `manhattan(a, b)`, `dirs8`.
  `Point` clashes with `dart:math`'s: `import 'dart:math' hide Point;`.
  View methods accept kit `Point`s wherever they take points.
- **Collections**: `Counter<K>` (a `Map<K, int>`; `add(k, [n])`, `addItems`, `get`, `c[k]` is 0
  when missing, `mostCommon([n])` as `(key, count)` records, `total`), `DefaultMap<K, V>(factory)`
  (inserts on read; `peek` doesn't), `Interval(lo, hi)` (inclusive; `len()`/`length`,
  `contains`, `covers`, `intersect`, `overlaps`, `Interval.merge`), `IntervalSet` (`add(lo, hi)`,
  `remove`, `total()`, `contains`, `intervals`), `UnionFind(n)` (`find`, `union`, `same`,
  `size`, `groups()`, `groupSizes()`, `members()`), `Heap<T>([compare])` (binary min-heap:
  `push`, `pop`, `first`), `compareNatural`.
- **Searches** (generic over any node type with `==`/`hashCode`; all iterative):
  `bfs(start, neighbors, {isGoal, viz})` and `dijkstra(start, neighbors, {isGoal, viz})` return
  `SearchResult` (`dist`, `prev`, `goal`, `found`, `path`, `goalDist`, `pathTo(n)`); dijkstra's
  `neighbors` yields `(node, cost)` records with int costs. `astar(start, neighbors, heuristic,
  isGoal, {viz})` returns `({int cost, List<N> path})?`. `dfs(start, neighbors)` (preorder),
  `floodFill(grid, start, {same, viz})`, `regions(grid)`, `topoSort(nodes, edges, {compare})`
  (edges are `(a, b)` records).
- **Math & misc**: `gcd`, `lcm(values)`, `egcd`, `modInv`, `modPow`, `crt(residues, moduli)` as
  `(x, M)?` (BigInt intermediates), `shoelace(points)`, `latticePoints(points)` as
  `({int interior, int boundary})`, `binarySearch(lo, hi, pred)`, `findCycle(start, step)` as
  `(mu, lambda)`, `nthState(start, step, n)`, `combinations(items, k)` / `permutations(items, [r])`
  (lazy, itertools order, lists), `memoize(f)` (a callable `Memo` with `cache`):
  ```dart
  late final Memo<String, int> count;
  count = memoize((String n) => n == 'out' ? 1 : adj[n]!.fold(0, (a, m) => a + count(m)));
  ```
  For several arguments memoize on a record: `memoize(((int, int) k) => ...)`.
- **Instrumentation** (KIT.md section 4): `grid.show(ctx, id)` declares a grid view and links
  it, so `set`/`fill` patch it; `Viz(ctx, id, every: n, pos: f)` on `bfs`, `dijkstra`, `astar`
  and `floodFill` highlights `frontier`/`visited`/`path` and emits a frame every `n` layers or
  pops. Search nodes are drawn when they are a `Point`, an `(x, y)` record or a record whose
  first field is a `Point` (`(pos, dir)` states); pass `pos:` for anything else. Below verbosity
  2 `show` returns a disabled handle and `Viz` is disabled: one null check per step. T2 lite: at
  verbosity 2 a shown grid streams every `set` patch (no per-frame snapshot), like verbosity 3.

## Views
```dart
Object? part1(Input inp, Ctx ctx) {
  final g = ctx.grid('map', inp.lines(), title: 'Map').palette({'#': '#666666', 'O': 'good'});
  final q = ctx.array('queue', [], title: 'Queue');
  ctx.layout(Layout.hsplit(['map', 'queue'], weights: [3, 1]));
  for (final (x, y) in path) {
    g.set(x, y, 'O');                       // or g.setAt((x, y), 'O')
    g.highlight([(x, y)], 'current');       // points: (x, y) records, [x, y] lists or Points
    q.push('$x,$y');
    ctx.frame(() => 'at $x,$y');            // a closure label is only built at verbosity >= 2
  }
  ...
}
```
- Constructors on `Ctx`: `grid(id, rows)`, `array(id, items)`, `map(id, entries)`,
  `tree(id, nodes)`, `graph(id)`, `code(id, lines, pc:)`, `memory(id, cells, base:)`,
  `series(id)`, `text(id, text)`, `custom(kind, id, props:, data:)`, all with `title:`; plus
  `findView(id)`. The first data argument is required (pass `[]` / `null` to start empty).
- Handles (`GridView`, `ArrayView`, `MapView`, `TreeView`, `GraphView`, `CodeView`,
  `MemoryView`, `SeriesView`, `TextView`, `CustomView`) have one camelCase method per op of
  `crates/adv-protocol/src/views.rs` (`set`, `setMany`, `fill`, `resize`, `highlight`,
  `clearHighlight([style])`, `marker`, `clearMarkers`, `push`, `pointer`, `addNode`, `addEdge`,
  `editLine`, `annotate`, ...) and `snapshot(...)` to replace the whole state. `MapView` and
  `MemoryView` support `view[k] = v`.
- Builders (`title`, `prop`, `palette`, `cellWidth`, `rulers`, `sorted`, `directed`, `radix`,
  `width`) return the handle with its own type (`View<V extends View<V>>`), so they chain, and
  cascades (`..set(..)..highlight(..)`) work too.
- Below verbosity 2, or in plain format, the constructors return a **disabled** handle
  (`enabled == false`, `id == null`): every method returns after one null check, so view code
  can stay in the solution unconditionally.
- Lazy declaration: `view` + the first `snapshot` are written right before the next output, so
  builders called right after the constructor are free. Consecutive ops on one view are
  coalesced into one `patch` line (up to 1024 ops); any other message closes the line first.

**T2 lite.** The SDK keeps no per-kind shadows (mirrors). At verbosity 2 it sends every patch,
exactly like verbosity 3; adv replays patch streams correctly at every level, so the views look
the same, only the stream is bigger (about 30 bytes per grid `set`; 1M sets take about 1 s at
verbosity 2 and cost nothing at verbosity 1). Consequence: a `title`/`prop` change *after* the
view has already been written re-declares it with its last explicit snapshot (the constructor's
data or the last `snapshot(...)`), so the ops sent since then are lost. Set titles and props
right after the constructor (free), or call `snapshot` after changing them.

## Import wiring (and why)
Solutions import the SDK and `lib/dart` with **relative paths** rendered from `{{sdk_rel}}`:
`import '{{sdk_rel}}/sdk/dart/adv.dart';`. Dart resolves relative imports against the importing
file, so this works at any depth, needs no `pubspec.yaml`, no `dart pub get`, no
`.dart_tool/package_config.json`, no env vars, and no OS path lists. The `[run]` command is
just `dart main.dart` (`dart <file>` compiles to kernel in memory and runs on the JIT, about
0.2 to 0.5 s of startup; nothing is written into the solution dir). A `package:` URI scheme would
need a package config per solution, which is what this avoids.

The template's `adv.toml` shows an optional AOT variant in a comment (`dart compile exe main.dart
-o main.exe` in `[build]`, `./main.exe` in `[run]`). The binary goes into the solution dir because
`dart compile exe` does not create missing output directories and adv has no shell to `mkdir`
`${ADV_ROOT}/.adv/dart/<key>`. The name `main.exe` works on every OS.

## Module map
| file | key items |
|---|---|
| [`adv.dart`](adv.dart) | the library: re-exports everything below |
| [`src/run.dart`](src/run.dart) | `run(args, part1, [part2])` (argv/env, stdin, exit), `runWith` (testable core, returns the exit code), `Part`, `exitOk`/`exitError`/`exitUsage`/`exitNotImplemented` |
| [`src/invocation.dart`](src/invocation.dart) | `Invocation` (`parse`, `toArgs`, `toEnv`, `ndjson`), `InvocationError` (a port of `invocation.rs`) |
| [`src/emit.dart`](src/emit.dart) | `Emitter` (buffering, 50 ms flush, gating, progress throttle, view slots, lazy declaration, patch coalescing, `sdkName`, `writeErr`), `Slot`, `encode` (compact JSON), `protocolVersion`, `sdkVersion`, `maxOpsPerLine` |
| [`src/views.dart`](src/views.dart) | `View<V>` and the per-kind handles (`GridView`, ..., `CustomView`); shape helpers `gridCells`, `gridData`, `mapEntries`, `treeNodes`, `codeData` |
| [`src/ctx.dart`](src/ctx.dart) | `Ctx` (`log`/`trace`/`debug`/`info`/`warn`/`error`, `progress`, `value`, view constructors, `findView`, `frame`, `layout`, `flush`, `send`, `silent`, `verbosity`, `part`, `isSample`, `logging`, `viz`, `vizPatches`), `Layout` (`view`, `hsplit`, `vsplit`) |
| [`src/input.dart`](src/input.dart) | `Input` (`text` + methods), `lines`, `blocks`/`sections`, `words`, `chars`, `ints`, `uints`, `floats`, `intRows`, `grid`, `digitGrid` (KIT.md section 1) |
| [`src/kit/parse.dart`](src/kit/parse.dart) | `parse`, `parseLines`, `ParsePattern`, `PatternError` |
| [`src/kit/geom.dart`](src/kit/geom.dart) | `Point`, `Dir`, `manhattan`, `dirs8` |
| [`src/kit/grid.dart`](src/kit/grid.dart) | `Grid<T>` (with `show`) |
| [`src/kit/colls.dart`](src/kit/colls.dart) | `Counter`, `DefaultMap`, `Interval`, `IntervalSet`, `UnionFind`, `Heap`, `compareNatural` |
| [`src/kit/search.dart`](src/kit/search.dart) | `bfs`, `dfs`, `dijkstra`, `astar`, `floodFill`, `regions`, `topoSort`, `SearchResult`, `AStarResult` |
| [`src/kit/mathx.dart`](src/kit/mathx.dart) | `gcd`, `lcm`, `egcd`, `modInv`, `modPow`, `crt`, `shoelace`, `latticePoints`, `binarySearch`, `findCycle`, `nthState`, `memoize`/`Memo`, `combinations`, `permutations` |
| [`src/kit/viz.dart`](src/kit/viz.dart) | `Viz`, `vizPos` (search instrumentation) |
| [`conformance.dart`](conformance.dart) | the kit conformance runner (`sdk/spec/kit/*.json`) |
| [`probe/main.dart.tmpl`](probe/main.dart.tmpl) | the protocol probe (`sdk/spec/PROBE.md`) |
| [`test/sdk_test.dart`](test/sdk_test.dart) | protocol and kit unit tests (plain `main`, no `package:test`) |

## Output details
- Every message is one compact JSON line from `dart:convert`'s `JsonEncoder` (non-ASCII is not
  escaped; control characters are). Values JSON can't hold are written with `toString()`: sets
  and iterables become lists, `BigInt` and records become strings, NaN/infinity become strings,
  objects with `toJson()` use it.
- Output is encoded to UTF-8 bytes by the SDK and written with `stdout.add`, so
  `stdout.encoding` (the console code page on Windows) never matters and no CRLF is added.
  stdout writes are synchronous in the Dart VM, so the 50 ms flush makes output appear while a
  part is still computing.
- stdin is read fully as bytes and decoded as UTF-8 with replacement; a BOM is dropped and CRs are
  kept (`lines` strips them).
- Views, snapshots, patches, `frame` and `layout` are gated on verbosity >= 2 (ndjson only).

## Testing
- `MISE_ENV=dart mise exec -- cargo xtask lang-check dart` (the probe and the template stub).
- `MISE_ENV=dart mise exec -- cargo xtask sdk-test dart`, i.e. `dart sdk/dart/conformance.dart`
  from the repo root (`-q`: failures only; `ADV_SPEC_DIR` overrides the case dir,
  `ADV_CONFORMANCE_TRACE=1` prints stack traces).
- `MISE_ENV=dart mise exec -- dart sdk/dart/test/sdk_test.dart` (invocation, input, encoding,
  `runWith` in both formats, error paths, the exact wire lines of every view kind, coalescing,
  lazy and re-declaration, disabled handles; kit extras the conformance cases don't cover, and the
  exact wire lines of `grid.show` + `bfs(viz:)`).
- `MISE_ENV=dart mise exec -- dart analyze sdk/dart lib/dart` and
  `dart format -l 100 sdk/dart lib/dart`.

## Known limitations
- **Recursion depth.** The Dart VM has no option to enlarge an isolate's stack, and isolates
  can't be spawned with a custom stack size, so there is no big-stack thread. A trivial recursive
  function overflows at roughly 13,000 to 15,000 frames on the JIT (macOS arm64, 3.14.1) and
  about 50,000 to 100,000 when AOT-compiled. The overflow is reported cleanly
  (`part 1 failed: Stack Overflow`, exit 1). Use an explicit stack, or the AOT build, for deep
  searches.
- JIT startup is about 0.2 to 0.5 s per run (the source is recompiled each time).
- Integers are 64-bit (`int`); overflow wraps silently.
- T2 lite: verbosity 2 streams every patch (no per-frame snapshots), and a title/prop change
  after a view was written resets it to its last explicit snapshot (see "Views").
- Ops on a view sit in the open patch line until another message (a log, a frame, the answer)
  or the 1024-op limit closes it; call `ctx.frame()` or `ctx.flush()` to push them out during a
  long computation.
- Kit: dijkstra/astar costs are `int` (no generic numeric cost). Memoized recursion is limited
  by the stack too (about 5,000 levels on the JIT); the searches, `floodFill`, `regions` and
  `dfs` are iterative. `findCycle`/`nthState`/searches hash their states, and Dart lists hash
  by identity: use records, strings or `Point`s as states (`grid.toString()` for a grid).
  `Counter.mostCommon` and `topoSort` order keys with `compareNatural` (`Comparable`, else
  `toString()`).
