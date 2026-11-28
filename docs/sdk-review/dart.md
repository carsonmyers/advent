# Dart SDK review
Toolchain: Dart 3.14.1 stable (macos_arm64). Reviewed: 2026-11-28.
Measurements: Apple M1 Pro, `dart <file>` (JIT) unless marked AOT (`dart compile exe`), median of 7
timed runs after a warm-up. Harness and benchmarks are in `solutions/lang-dev/dart-review/`
(gitignored): `bench_points.dart`, `bench_input.dart`, `bench_ints.dart`, `bench_misc.dart`,
`bench_iter.dart`, `bench_get.dart`, `bench_idx.dart`, `bench_bfs2.dart`. The four shape
solutions are in `shapes.dart`, the proposals sketched below compile and run in `proposal.dart`.

## Summary
- It reads as idiomatic Dart 3 more than as a port: records for multi-value results (`crt`,
  `findCycle`, `mostCommon`, `astar`, dijkstra's `(node, cost)`), `switch` expressions, `final
  class Point` with operators, an enhanced `enum Dir`, `Counter extends MapBase`. The conformance
  suite passes (92/92) and `dart analyze` is clean.
- The biggest gap is `parse`: it returns `Object?`, so a typed one-statement destructure
  (`final [int n, int a, int b] = ...`) **doesn't compile**, and the only form that does
  (`if (r case [...])`) skips bad lines silently. Returning `List<dynamic>` and adding a strict
  `parseAll` gives typed destructuring in one line, at no measured cost.
- The `(x, y)` / `...At(Point)` twins exist only because Dart has no overloading. Point-keyed
  calls cost **the same** as the int ones (the VM removes the `Point` allocation), so Dart can
  drop the twins and be Point-first.
- Three measured performance bugs: `ints`/`uints`/`floats` are about 45x slower than a scanner
  (the VM's RegExp), `g[p]` is about 2x slower than `g.get` (the throw stops inlining), and
  `Grid.entries` (a `sync*` getter) is 6x slower than a hand-written iterator. `crt` clamps a result
  that doesn't fit and `lcm` wraps, both silently.
- Missing everyday helpers: `sum`/`product`/`min`/`max` on `Iterable<int>`. `dart:core` has none
  of them, and the GUIDE's own example uses `sum` from `lib/dart`, not from the kit.

## The first ten lines (today's SDK)
All four run (`shapes.dart`).

**Numbers per line** (`3 4`, `x=-1, y=7`). This is good already. The irrefutable list pattern
throws on a wrong count:
```dart
Object? part1(Input inp, Ctx ctx) {
  var total = 0;
  for (final [x, y] in inp.intRows()) total += x * y;
  return total;
}
```
The leftover friction: a length mismatch gives `Bad state: Pattern matching error`, with no line
number and no text. There is no `sum`, so a one-expression version needs `fold<int>(0, ...)`
(without the `<int>`, inference fails in an `Object?` return context; I hit this in the
benchmark).

**Pattern per line**, destructured into named locals:
```dart
Object? part1(Input inp, Ctx ctx) {
  var total = 0;
  for (final r in inp.parseLines('move {:d} from {:d} to {:d}')) {
    if (r case [int n, int from, int to]) {      // a non-matching line is skipped silently
      total += n * from + to;
    }
  }
  return total;
}
```
The strict form today is `final [n as int, from as int, to as int] = r as List<Object>;` (cast
patterns plus a cast). Writing `final [int n, int from, int to] = r;` is a compile error: *"The
matched value of type 'Object' isn't assignable to the required type 'int'"*. Finding 1.

**Grid + BFS:**
```dart
Object? part1(Input inp, Ctx ctx) {
  final g = inp.grid();
  final start = g.find('S')!, end = g.find('E')!;
  final r = bfs(start, (p) => [for (final q in g.neighbors4At(p)) if (g[q] != '#') q],
      isGoal: (p) => p == end);
  return r.goalDist;
}
```
This is short. The friction: the `At` suffix (finding 3), and a missing `S` reports `Null check
operator used on a null value` (the stack trace still points at the line).

**Blank-line blocks, each parsed differently:**
```dart
Object? part1(Input inp, Ctx ctx) {
  final [rulesText, updatesText] = inp.blocks();       // throws if not exactly two blocks
  final rules = [
    for (final l in lines(rulesText))
      if (parse('{:d}|{:d}', l) case [int a, int b]) (a, b)
  ];
  final updates = intRows(updatesText);
  ...
}
```
The friction is the switch from `inp.method()` style to `function(text)` style as soon as you
hold a block `String` (finding 4), and the silent skip again.

## Findings

### 1. `parse` results typed for destructuring, plus a strict `parseAll`  [spec + idiom] · S
Today: `parse`/`parseLines` return `Object?` / `List<Object?>`, whose elements are `Object`. The
only one-line destructure that compiles is a refutable `if case`, which drops bad lines.
Proposed:
- (idiom) `parse` returns `List<dynamic>` / `Map<String, dynamic>` (or null). Declaration and
  for-in patterns with typed variables then compile, and a wrong type throws:
  ```dart
  final [int n, int from, int to] = parse('move {:d} from {:d} to {:d}', l)!;
  ```
- (spec) `parseAll(pattern, text)`: every line must match. It throws `FormatException('line 3
  does not match "move {:d} ...": <text>')`. Dart name `parseAll`, also on `Input` and `String`
  (finding 4):
  ```dart
  for (final [int n, int from, int to] in inp.parseAll('move {:d} from {:d} to {:d}')) { ... }
  for (final {'name': String name, 'v': int v} in inp.parseAll('{name:w} can fly {v:d}')) { ... }
  ```
  This works because the static element type is `List<dynamic>`. With a list *literal* as the
  iterable, inference pushes `List<int>` into it and the literal fails; that doesn't happen with
  a method result (checked in `bench_get.dart`).

Why: this is the shape most puzzles have. `dynamic` is normally discouraged in Dart, but here it
is exactly the hand-off to a typed pattern, and the pattern does the checking. A wrong element
type throws `StateError: Pattern matching error` (finding 6 adds context).
Cost (measured, 1000 lines, `bench_input.dart`): `parseLines` + list case 427 µs; precompiled
`ParsePattern` 419 µs; a generic typed-record helper `parse3<int,int,int>` 426 µs; hand RegExp +
`int.parse` 381 µs. The map form costs +27% (545 µs). `dynamic` vs `Object` element type: no
measurable difference (guess: the pattern does the same type test either way).
Not proposed: `parse2/parse3<A, B, C>` record helpers (Go's `Int2/Int3` analogue). They cost the
same but they are a weaker copy of what list patterns already give.

### 2. `ints`/`uints`/`floats` use the VM RegExp: 45x slower than a scanner  [fix] · S
Today: `_int.allMatches(text)` plus `int.parse`.
Proposed: a code-unit scanner with the same sign rule (in `bench_input.dart`, `intsScan`. It
agrees with `ints` on `x=-3 5-8 a-1 -4`, but must be checked against conformance and must keep
the Unicode-letter rule for the character before `-`: test `c > 127` with the existing RegExp only
on that rare path).
Cost (measured, 32 KB, 3000 numbers): `ints` 1.39 ms → scanner 30 µs (JIT); AOT 2.05 ms → 108 µs.
Almost all of it is the RegExp itself: bare `allMatches` + `int.parse` is 1.36 ms, and the Unicode
`_alnum` check adds about 2%. Honest scale: once per input this is 1.4 ms against 0.30 s of JIT
startup, which is negligible. It matters when `ints(line)` sits inside a loop: `intRows` over 1000
lines is 606 µs, and the "ints per line" pipeline is 1.5 ms of which 1.4 ms is `ints`. `parse`
also uses RegExp, but there the regex is the matcher, and it costs the same as hand RegExp.

### 3. Drop the `...At` twins: Point-first `Grid`  [idiom] · M
Today: `get(x, y)`/`getAt(p)`, `set`/`setAt`, `inBounds`/`contains`, `neighbors4`/`neighbors4At`,
`neighbors8`/`neighbors8At`, plus `g[p]`. That is ten names for five operations, and BFS code (the
common case) has to use the suffixed ones.
Proposed:
```dart
T? get(Point p);            void set(Point p, T v);      bool contains(Point p);
List<Point> neighbors4(Point p);   List<Point> neighbors8(Point p);
T operator [](Point p);     void operator []=(Point p, T v);   // throwing forms, as today
// raw-int loops: g.get(Point(x, y)), or g.cells[y][x] for the fastest path
```
`inBounds(x, y)` can stay as the one int-taking predicate (it is a range check, not an access).
Why: Dart has no overloading, and Python/TS overload `get(x, y?)` instead. The search callbacks,
`find`, `findAll`, `positions`, `floodFill` and `regions` already speak `Point`.
Cost (measured, 300x300, `bench_get.dart`): `get(x, y)` 278 µs vs `getAt(Point(x, y))` 276 µs;
`neighbors4(x, y)` 3.29 ms vs `neighbors4At(Point(x, y))` 3.28 ms. The VM sinks the allocation, so
there is no cost. Divergence: names only (Go/Rust keep both forms, Python/TS overload).
`GridView.set(x, y, v)`/`setAt` should follow, so that kit and views read alike.

### 4. A `String` extension for input shaping  [idiom] · S
Today: methods on `Input`, functions on `String` (`inp.lines()` but `lines(block)`, `ints(line)`).
Proposed:
```dart
extension KitText on String {
  List<String> lines(); List<String> blocks(); List<String> words();
  List<int> ints(); List<int> uints(); List<double> floats(); List<List<int>> intRows();
  Grid<String> grid(); Grid<int> digitGrid();
  Object? parse(String pattern); List<List<dynamic>> parseAll(String pattern);
}
final [rules, updates] = inp.blocks();
final pairs = [for (final l in rules.lines()) (l.ints()[0], l.ints()[1])];
for (final u in updates.lines()) { final ns = u.ints(); ... }
```
Why: shapes nest (blocks → lines → ints). One calling style top to bottom reads like Dart's own
`s.split()`/`s.trim()`. The top-level functions stay, because they are the spec names and the
conformance runner uses them. Users who dislike the names on `String` can `hide KitText`.
Cost: none at run time (static dispatch). In namespace terms, `lines`, `words`, `ints`, ... show up
in completion for every `String` in a solution file.

### 5. `sum`/`product`/`min`/`max` on `Iterable<int>` (and `<double>`)  [idiom] · S
Today: not in the kit. The GUIDE's first example calls `sum`, which comes from `lib/dart/user.dart`.
Proposed: `extension IntIterableKit on Iterable<int> { int get sum; int get product; int get min;
int get max; }`, using `package:collection`'s names so that code reads the same if a user ever adds
that package (note: both imported together are ambiguous). Also point the GUIDE at what `dart:core`
already has: `indexed` (`for (final (i, l) in lines.indexed)`), `firstOrNull`, `nonNulls`,
`fold`, `reduce`, `expand`, `List.generate`, and `map[k] ??= v` (which replaces most `DefaultMap`
and `memoize` uses, see finding 11).
Cost (measured): `.sum` over a lazy `map/where` chain is within 9% of a hand loop
(81 vs 74 µs, `bench_misc.dart`).

### 6. Strictness and error messages  [fix] · S
- `crt` returns `(9223372036854775807, 9223372036854775807)` for moduli whose product exceeds
  2^63 (`BigInt.toInt` clamps): a wrong answer with no error. Throw, and add `crtBig` →
  `(BigInt, BigInt)?` (Go has `CRTBig`).
- `lcm([1000000007, 998244353, 1000000009])` returns `-5985261957399142337` (wrapped). Check
  with one division per value and throw on overflow.
- `int` arithmetic wraps silently, as the GUIDE says. Parsing doesn't: `ints`/`{:d}` throw
  `FormatException: Positive input exceeds the limit of integer`. The GUIDE should say both.
- `parseAll` (finding 1) carries the line number. `g.find(v)!` reports only "Null check
  operator", which is acceptable Dart (the stack trace has the line), so no new API. The GUIDE
  should show `?? (throw StateError('no S'))` for a nicer message.
- `compareNatural` catches `TypeError`. Effective Dart says not to catch `Error`s. Check
  `a.runtimeType == b.runtimeType` (or `a is num && b is num`) first.

### 7. `g[p]` is 2x slower than `g.get`  [fix] · S
Today: `operator []` calls `_check`, whose interpolated `RangeError` keeps it from inlining.
Proposed: move the throw into a `Never _outside(...)` function and inline the bounds test.
Cost (measured, `bench_idx.dart`): `g[Point(x, y)]` 515 µs → 273 µs (same as `get`, 281 µs).
Inside a kit BFS (300x300, GUIDE style) it is 22.3 → 20.3 ms (`bench_bfs2.dart`).

### 8. `Grid.entries` (and other `sync*` producers) are slow  [fix] · S
Today: `entries` is a `sync*` getter yielding `(Point, T)`. `combinations`/`permutations` are
also `sync*`.
Cost (measured, 300x300, `bench_iter.dart`): nested loop 109 µs; hand-written `Iterator` class
634 µs; `sync*` 3.95 ms (about 37 ns per `yield`); `positions()` + `g[p]` 2.56 ms; a
`forEachCell((x, y, v) {...})` callback 517 µs.
Proposed: implement `entries` as an `IterableBase` with its own iterator (6x faster, same API).
For `combinations`, the per-yield list allocation dominates (`combinations(20, 3)`, 1140 lists,
73 µs), so leave it. Don't add a callback form: Dart's idiom is the iterable.

### 9. Laziness: no lazy producers needed  [idiom: GUIDE only] · S
Dart's `map`/`where`/`expand`/`take` are already lazy over a `List`, so input shaping composes
without intermediate lists today. Measured (1000 lines → first int → evens → sum, with the fast
scanner so that `ints` doesn't swamp it): hand loop 74 µs; lazy `lines().map().where().sum`
81 µs; eager `.toList()` chain 88 µs; a `sync*` `linesLazy()` producer 113 µs (and `lines()`
alone 34 µs vs 66 µs for the `sync*` version). A `sync*` producer is **slower** than splitting
eagerly. Keep `List` returns. The GUIDE should say that the chain is lazy and costs about 10%.

### 10. Named parameters for `astar`  [idiom] · S
Today: `astar(start, neighbors, heuristic, isGoal, {viz})`, but `bfs`/`dijkstra` take
`isGoal:` named. Proposed: `astar(start, neighbors, {required heuristic, required isGoal, viz})`.
Within this SDK it is a consistency fix. Across SDKs the positional order is the spec's, and the
names are the same.

### 11. Small idiom cleanups  [idiom] · S
- `Interval.len()` next to `length`: drop `len()` (the adapter can use `length`).
- `IntervalSet.length` is the number of *intervals*, while Dart's `length` means the element
  count: rename to `intervalCount` and make `total` a getter.
- `Counter.get(k)` duplicates `c[k]`. Keep it (it is the spec name), but the GUIDE should lead
  with `c[k]`.
- Getters where Effective Dart expects them: `Dir.delta`, `UnionFind.groupCount`,
  `IntervalSet.total`. `turnLeft()` and the other operations stay methods. This is low value, so
  only do it together with finding 3's churn.
- `memoize`: the `late final Memo<..> f; f = memoize(...)` dance is the GUIDE's lead example. A
  local function with `cache[k] ??= ...` is plain Dart and as fast (447 µs vs 411 µs for 60x60 grid
  paths keyed by record; an int key gives 251 µs). The GUIDE should show that first. Keep
  `memoize` for the spec (`count_paths_dag`).

### 12. Template and GUIDE  [fix] · S
- The cheat-sheet's `parse_lines` line teaches the silent-skip `if (r case ...)`. Show
  `for (final [String d, int n] in inp.parseAll('{:w} {:d}'))` once finding 1 lands.
- Add one short example per shape (the four above) and the `dart:core` pointers (finding 5).
- `adv.toml.tmpl` says an AOT build "runs faster". Measured: startup 0.30 s → 0.01 s, but steady
  state is **slower** on kit code: BFS 300x300 21.6 → 29.1 ms, `HashSet<Point>` 30.5 → 33.8 ms,
  `ints` 1.39 → 2.05 ms. Say "starts 0.3 s faster; long computations can run up to 1.3x slower".
- The GUIDE's "1M sets take about 1 s at verbosity 2" and the recursion-depth numbers were not
  re-measured here. Label them with the machine and toolchain.

## Cross-language notes

### Convention vs. consistency (9)
| place | KIT.md shape | Dart practice | winner here |
|---|---|---|---|
| names | `snake_case` | lowerCamel | idiom (done) |
| `get(x, y)`, `neighbors4(x, y)` | two ints | no overloading; one typed param | **idiom**: Point-first (finding 3) |
| `parse` → null on mismatch | null | `int.parse` throws, `tryParse` returns null | **consistency** for `parse` (pinned by conformance, carried between languages), plus strict `parseAll` (spec). A Dart user will expect `parse` to throw, so the GUIDE must say it doesn't |
| `find`/`get` → null | null | `firstWhere` throws, `firstOrNull` returns null | consistency (null). `!` is idiomatic enough |
| `Dir.from_char` | throws | `fromChar` + `tryFromChar` | idiom (done) |
| `Grid.new(w, h, fill)` | `new` | named constructor `Grid.filled` (like `List.filled`) | idiom (done) |
| `len()`, `groups()`, `total()` | methods | `length` / getters | idiom (finding 11) |
| result shapes | tuples/objects | records `(x, M)`, `({cost, path})` | idiom (done, good) |
| `astar` positional `heuristic, is_goal` | positional | named `required` for flags and callbacks | idiom (finding 10) |
| `Point` name | `Point` | clashes with `dart:math.Point` | consistency: keep `Point` (users carry it), document `hide Point` |
| coordinates `(x, y)`, row-major order, N/E/S/W order, inclusive intervals | pinned | — | consistency |
| errors | null/option | exceptions (`FormatException`, `StateError`, `RangeError`) | idiom for the strict variants; the type of exception is surface |

Surface items (names, argument shape, getters vs methods) go to idiom. Everything conformance pins
stays as it is.

### Strengths left unused (10)
1. **List/map patterns as the parse result type**: already half-used. The missing half is
   `List<dynamic>` + `parseAll`, which turns patterns from a filter into a destructure (finding
   1). Divergence: return type only. The semantics and the case results are unchanged.
2. **Extension methods**: (a) `KitText on String` (finding 4); (b) `IntIterableKit` (finding 5).
   Divergence: additions only, no spec impact. This is the Dart counterpart of Rust's `str`
   methods and C#'s extension methods.
3. **Records for pairwise iteration**: `pairs(xs)` → `Iterable<(T, T)>`
   (`for (final (a, b) in pairs(xs))`). It is optional. `for (final [a, b] in combinations(xs, 2))`
   already works with a list pattern, and the GUIDE should show that instead of adding an API.
4. **`switch` expressions** for cell mapping: `inp.grid().map((c) => switch (c) {'#' => true,
   _ => false})` works today. Add it to the GUIDE, no API.
5. **Operator overloading**: `Point` has it. `Interval & Interval` (intersect) or `Point + Dir`
   would be cute but `p.step(d)` exists. Not proposed: it adds names nobody carries between
   languages.
6. **Records as `Point`**: considered and **rejected** on measurements. `(int, int)` hashes 2.2x
   slower than the `Point` class (`HashSet` 250k add+contains: 67 ms vs 31 ms) and BFS is 47%
   slower (25.7 vs 17.5 ms with inline neighbors). A packed-int extension type
   (`extension type PI(int)`) is fast in BFS (19.2 ms) but its `int.hashCode` collides in
   `HashSet` (63 ms). It also breaks `is Point`/pattern dispatch (the runtime type is `int`), which
   `Viz.pos` and the view helpers rely on. So keep `final class Point`. Destructuring already works:
   `final Point(:x, :y) = p;`.
7. **Null safety**: used well (`T?` returns, `found` for nullable node types).
8. **Iterable laziness**: already free over lists (finding 9). Nothing to add.

### Weaknesses accommodated (11)
- `(x, y)` + `...At(Point)` twins, for no-overloading languages modelled on Go: **drop** (finding
  3, zero measured cost).
- `Interval.len()` next to `length`; `Counter.get` next to `[]`: drop `len()`; keep `get` as a
  documented alias.
- `memoize`/`Memo` and `DefaultMap` mirror Python's decorator and `defaultdict`. Dart's
  `map[k] ??= ...` covers both (the SDK itself uses `(adj[a] ??= []).add(b)`). Keep them for the
  spec, but don't lead with them.
- `sections` alias: keep (a cross-language name, zero cost).
- No `bigint`/`number` split is needed: the VM `int` is 64-bit. Only `crtBig` is needed, for real
  overflow (finding 6).

### Must stay uniform (12)
- Everything pinned by conformance: what `lines` drops, the `ints` sign rule, block splitting,
  grid padding, neighbor orders, row-major `Point` order, inclusive intervals, `mostCommon` and
  `topoSort` tie-breaks, `crt` normalisation, bfs path endpoints, `binarySearch` bounds.
- The `parse` placeholder language (`{}`, `{:d}`, `{:f}`, `{:w}`, `{{`), null-on-mismatch for
  `parse`, and the name and failure semantics of the strict variant (`parse_all`: fails on the
  first non-matching line and reports the 1-based line number and its text).
- Names users carry: the kit function and type names (`lines`, `blocks`, `ints`, `intRows`,
  `grid`, `parseLines`, `bfs`, `dijkstra`, `astar`, `Grid`, `Point`, `Dir`, `Counter`,
  `Interval`, `UnionFind`, ...), the `Input` method set, and `(x, y)` meaning (column, row).
- Instrumentation and protocol: `grid.show(ctx, id)`, the highlight styles
  `frontier`/`visited`/`path`, frame cadence, every view/patch message.
- The docs' structure: GUIDE sections and the cheat-sheet lines per `parse_hint` should match
  across templates, so a user can find the same thing in each language.

## Open questions
1. Finding 3: keep `inBounds(x, y)` as the one int-taking method, or make it Point-only too
   (`contains(p)` already exists)?
2. Finding 1: is `List<dynamic>` acceptable in a public API? The alternative, a `Parsed extends
   ListBase<dynamic>` wrapper, adds named access but no capability patterns don't already give.
3. Finding 4: should the `String` extension be exported from `adv.dart` by default, or need a
   separate import (`kit/text.dart`) to keep `String` completion clean?
4. Finding 6: should `crt`/`lcm` throw on overflow, or return the `BigInt` result always (Dart's
   `BigInt` is in `dart:core` and cheap here)?
