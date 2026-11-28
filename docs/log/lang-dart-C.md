# lang/dart, phase C (kit → T3)

## 2026-11-28 · lang/dart-C

### What was built
- `sdk/dart/src/kit/`: `geom.dart` (`Point`, `Dir`, `manhattan`, `dirs8`), `grid.dart`
  (`Grid<T>` with `show`), `parse.dart` (`parse`, `parseLines`, `ParsePattern`, `PatternError`),
  `colls.dart` (`Counter`, `DefaultMap`, `Interval`, `IntervalSet`, `UnionFind`, `Heap`,
  `compareNatural`), `search.dart` (`bfs`, `dfs`, `dijkstra`, `astar`, `floodFill`, `regions`,
  `topoSort`, `SearchResult`, `AStarResult`), `mathx.dart` (`gcd`, `lcm`, `egcd`, `modInv`,
  `modPow`, `crt`, `shoelace`, `latticePoints`, `binarySearch`, `findCycle`, `nthState`,
  `memoize`/`Memo`, `combinations`, `permutations`), `viz.dart` (`Viz`, `vizPos`).
- `src/input.dart`: added `floats`, `grid`, `digitGrid`, and `Input` methods `floats`, `grid`,
  `digitGrid`, `parse`, `parseLines`.
- `adv.dart` re-exports the kit: one import gives SDK + kit.
- `src/views.dart`: point arguments also accept kit `Point`s (`dart:math` is now imported with a
  prefix).
- `sdk/dart/conformance.dart`: the runner (port of `sdk/python/conformance.py`, every adapter of
  `sdk/spec/GUIDE.md`); `lang.toml` `tier = 3` + `[conformance]`.
- `test/sdk_test.dart`: 29 new checks (kit extras, exact wire lines of `grid.show` +
  `bfs(viz:)`, disabled instrumentation at v1/plain, missing-view warning); the `dart:math` Point
  check now uses a prefix.
- `templates/dart/main.dart.tmpl`: cheat-sheet shows real kit calls (`inp.grid()`,
  `inp.digitGrid()`, `inp.parseLines` with a `case` pattern, `g.show`, `bfs(viz:)`).
- `GUIDE.md`: Kit section, module map, testing, limitations.

Wiring: unchanged (relative import of `sdk/dart/adv.dart` rendered from `{{sdk_rel}}`).

### Commands and outcomes
- `git merge --ff-only main` (branch was at e3b4e4f, without 0129d72): fast-forwarded.
- `dart analyze sdk/dart lib/dart`: first an error in the runner (`fold(0, ...)` inferred a
  nullable accumulator; fixed with `fold<int>`) and an unused `dart:math` import in the test
  (the kit `Point` now shadows `dart:math`'s; switched to `as math`). Then no issues.
- `dart sdk/dart/conformance.dart -q`: `92 passed, 0 failed` on the first run.
- `dart sdk/dart/test/sdk_test.dart`: first run crashed (records aren't JSON-encodable in the
  test's `check`; converted), then one expectation was wrong (answer line has no `part`), then
  `72/72 checks passed`.
- `dart format -l 100 sdk/dart lib/dart`: 5 files reformatted.
- `solutions/lang-dev/dart/kitbench.dart`: dijkstra on a 500x500 digit grid 130 ms, full bfs
  (250k nodes) 86 ms; memoized recursion ok at 5,000 levels, overflows at 6,000 (JIT).
- Manual: `solutions/lang-dev/dart/a/b/kit/main.dart` (grid + bfs + viz + parseLines,
  `import 'dart:math' hide Point`) with CRLF input: plain prints `4`; ndjson v2 shows view,
  snapshot, highlight patches, frames.
- `MISE_ENV=dart mise exec -- cargo xtask sdk-test dart`: `dart kit conformance: 92 passed,
  0 failed`, `[ ok ] dart`.
- `MISE_ENV=dart mise exec -- cargo xtask lang-check dart`: `16 passed, 0 failed, 0 skipped`.

### Toolchain
- Dart 3.14.1 (mise `http:dart`, `mise.dart.toml`, from phase A); nothing new installed.
  Developed on macOS arm64; no OS-specific code (paths via `Platform.script.resolve`).

### Catalog corrections
- Effort for phase C: S (catalog: M). Records + patterns made adapters and `parse` results
  natural (`if (parse(p, l) case [int x, int y])`).
- Gotcha: the kit's `Point` clashes with `dart:math`'s; a non-`dart:` import silently wins, so
  existing code using `dart:math` `Point` changes meaning. Users write `import 'dart:math' hide
  Point;`.
- Gotcha: `Pattern` is a `dart:core` type, so the compiled parse pattern is `ParsePattern`.
- Gotcha: no overloading, so `Grid` has `(x, y)` methods plus `...At(Point)` twins (matching the
  views' `set`/`setAt`).
- Gotcha: extending `MapBase` reserves `addAll(Map)`, so `Counter` counts iterables with
  `addItems`.
- Gotcha: records aren't JSON-encodable with `dart:convert`; the runner converts them.
- Gotcha: a `late final` local can't be referenced in its own initializer; recursive memoize is
  `late final Memo<A, R> f; f = memoize(...)`.

### Requests for integration
- None.

### Known limitations / deviations
- dijkstra/astar costs are `int` only.
- `memoize` wraps one-argument functions (use a record key for several); memoized recursion is
  limited to about 5,000 levels on the JIT (no big-stack option in the Dart VM).
- Instrumentation is T2 lite: at verbosity 2 a shown grid streams every `set` patch instead of a
  snapshot per frame (KIT.md section 4 describes the `full` behavior); documented in GUIDE.md.
- `Grid` has no `==`/`hashCode` (use `toString()` as a state key).
