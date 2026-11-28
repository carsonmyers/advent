# Python SDK review
Toolchain: CPython 3.14.10 (`MISE_ENV=base mise exec -- python`); SDK declares 3.10+. Reviewed: 2026-11-28.
Measurements: Apple M1 Pro (darwin/arm64), `timeit`, median of 7 repeats after `autorange` (see
`solutions/lang-dev/python-review/bench*.py`, gitignored). Conformance: 92/92 pass.

## Summary
- Python already gets the most from the common spec of any SDK: unnamed `parse` and `int_rows` results
  unpack directly (`for a, b in inp.int_rows()`), `Point` is a NamedTuple, `g[p]` / `p in g` / `str(g)`
  work, and ints never overflow. Of the four common shapes, three are 1–4 lines today.
- The biggest gap is **named** parse results: they are dicts, so destructuring repeats every name
  (`n, a, b = p["n"], p["a"], p["b"]`), and unnamed results are lists, which can't go in a set
  (`set(map(tuple, ...))`). A per-pattern NamedTuple record fixes both and is *faster* to build
  (758 → 614 ns per line).
- No strictness: a non-matching line gives `None`, which later fails as
  `TypeError: cannot unpack non-iterable NoneType object` with no line number; `g.find` → `None`
  fails the same way deep inside `bfs`.
- Real bugs: `g.get(p, default)` with a positional default raises `TypeError`; `DefaultMap([])` shares
  one list between all keys; `IntervalSet.contains` is O(n) (11.6 µs at 1000 intervals, 0.35 µs with
  `bisect(key=)`); `shoelace` loses precision above 2^53; the GUIDE understates `memoize`'s cost
  (2.7×, not 1.5×).
- Lazy input shaping would be a pessimisation in CPython: a generator line splitter is ~25% slower
  than `lines()` into a list. Python's laziness belongs in the solution (genexprs over the list), not
  in new kit functions.

## The first ten lines (today's SDK)

**Numbers per line** (`3 4`, `x=-1, y=7`):
```python
def part1(inp, ctx):
    return sum(a * b for a, b in inp.int_rows())
```
No boilerplate. A line with the wrong count raises `ValueError: not enough values to unpack
(expected 2, got 1)`, with no line number (finding 3). Go needed `kit.Two`; Python must not grow one.

**Pattern per line, destructured** (`move {n:d} from {a:d} to {b:d}`):
```python
def part1(inp, ctx):
    for p in inp.parse_lines("move {n:d} from {src:d} to {dst:d}"):
        n, src, dst = p["n"], p["src"], p["dst"]     # every name written twice
        ...
    # or, unnamed, which reads better today:
    for n, src, dst in inp.parse_lines("move {:d} from {:d} to {:d}"):
        ...
```
Remaining: the repeated names (finding 1); a non-matching line gives `None` and the loop dies with
`TypeError: cannot unpack non-iterable NoneType object` or `'NoneType' object is not subscriptable`,
no line number (finding 2).

**Grid, start cell, BFS to a goal:**
```python
def part1(inp, ctx):
    g = inp.grid()
    start, goal = g.find("S"), g.find("E")
    r = bfs(start, lambda p: [q for q in g.neighbors4(p) if g[q] != "#"], goal)
    return r.goal_dist
```
Remaining: the neighbour-filter lambda, written in every grid search (finding 9); if `S` is missing,
`start` is `None` and the failure is `TypeError: cannot unpack non-iterable NoneType object` inside
`Grid.neighbors4` (finding 5).

**Blocks, each parsed differently:**
```python
def part1(inp, ctx):
    rules, updates = inp.blocks()
    before = set(map(tuple, parse_lines("{:d}|{:d}", rules)))   # lists are unhashable
    return sum(u[len(u) // 2] for u in int_rows(updates) if ordered(u, before))
```
Remaining: `map(tuple, ...)`, because unnamed parse results are lists (finding 1). Block destructuring
itself is free (`rules, updates = inp.blocks()` raises if there aren't exactly two).

## Findings

### 1. Parse results as per-pattern records (tuples)  [idiom] · M
Today: unnamed → `list`, named → `dict`.
```python
p = parse("move {n:d} from {src:d} to {dst:d}", s)
n, src, dst = p["n"], p["src"], p["dst"]
before = set(map(tuple, parse_lines("{:d}|{:d}", rules)))
```
Proposed: `Pattern` builds one `namedtuple` subclass per pattern (cached with the compiled pattern),
whose `__getitem__` also accepts a field name. Unnamed patterns return a plain `tuple`.
```python
p = parse("move {n:d} from {src:d} to {dst:d}", s)
n, src, dst = p            # pattern order
p.n, p["n"], p[0]          # one object, every accessor; no parallel method families
p._asdict()                # when a dict is really wanted
before = set(parse_lines("{:d}|{:d}", rules))
match parse("{:d}-{:d}", s):
    case (a, b): ...
    case None: ...
```
Prototype (`bench.py`):
```python
def make_record(names):
    base = namedtuple("Parsed", names)
    idx = {n: i for i, n in enumerate(names)}
    tg = tuple.__getitem__
    class Parsed(base):
        __slots__ = ()
        def __getitem__(self, k):
            return tg(self, idx[k]) if k.__class__ is str else tg(self, k)
        def get(self, k, d=None): ...
        def keys(self): return names
    return Parsed
```
Why: answers rubric item 2 the Python way: one statement destructures, and name *and* index access
live on one object. Tuples are hashable, so results go straight into sets and dict keys.
Cost (measured): parse a named line 758 → 614 ns (faster: no `dict(zip())`); unnamed list → tuple
502 → 515 ns. `p.n` 17 ns; `p["n"]` 13 → 74 ns (the Python-level `__getitem__`), so the GUIDE should
recommend unpacking or `p.n`; unpacking 32 → 27 ns. `parse_lines` of 1000 lines 779 → 635 µs.
Breaks: `isinstance(p, dict)`, `p.items()`, mapping patterns `case {"n": n}`, `"n" in p` (now tests
values), and `ctx.value("p", p)` shows a list, not an object. conformance.py's `to_json` must call
`_asdict()` for named results. Diverges from no other SDK's semantics: the JSON shape is unchanged.

### 2. Strict parsing: `parse_all` and `strict=True`  [spec] · S
Today: `parse_lines` returns `None` for non-matching lines, silently.
Proposed: the `parse_all(pattern, text)` from go.md finding 6 (spec, waiting for an "expect error"
case type), raising `ParseError(ValueError)` with `.lineno`, `.line`, `.pattern`:
```python
for n, src, dst in inp.parse_all("move {:d} from {:d} to {:d}"):
    ...
# adv.kit.ParseError: line 7: 'move x from 1 to 3' does not match 'move {:d} from {:d} to {:d}'
a, b = parse("{:d}-{:d}", s, strict=True)      # Python idiom for the one-line case
```
Why: puzzle input that doesn't match is a bug in the pattern; today the error surfaces later with no
line. A keyword is the Python way to get the strict variant of one call without a new name (Go uses
`MustParse`); `parse_all` keeps the cross-language name for the common multi-line case.
Cost (measured): `parse_all` over 1000 lines 779 µs, same as `parse_lines` (one `is None` per line).

### 3. Typed results: `into=`  [idiom] · S
Proposed: `parse`, `parse_lines`, `parse_all` take `into=` (any callable): `into(*values)` for
unnamed patterns, `into(**values)` for named.
```python
@dataclass(slots=True)
class Move:
    n: int; src: int; dst: int

moves = inp.parse_all("move {n:d} from {src:d} to {dst:d}", into=Move)   # list[Move]
pts   = inp.parse_all("{:d},{:d}", into=Point)                            # list[Point]
ivs   = inp.parse_all("{:d}-{:d}", into=Interval)
```
Typed as `def parse_all[T](pattern: str, text: str, *, into: Callable[..., T]) -> list[T]` (or a
`TypeVar` on 3.10), so a type checker finally knows what a parse returns. Python can't type a pattern
string the way TypeScript template literal types can; `into=` is how it gets static types.
Not proposed: deriving placeholder types from the dataclass annotations (`{n}` + `n: int`). It works
(prototype in `bench3.py`, 676 ns per line) but is magic that no other SDK can mirror.
Cost (measured): `MoveNT(*vals)` 686 ns vs 548 ns for the bare list (+140 ns); dataclass positional
769 ns; `Move(**dict)` 1.06 µs.

### 4. `Grid.get(p, default)` with a positional default raises  [fix] · S
Today:
```python
g.get((5, 5), "#")   # TypeError: '<=' not supported between instances of 'int' and 'tuple'
g.get((0, 0), "#")   # same: "#" is taken as y
```
Proposed: if the first argument is not an `int`, it is a point and the second positional is the
default (`dict.get(k, default)` is what every Python user types):
```python
def get(self, x, y=None, default=None):
    if x.__class__ is not int:
        default = y; x, y = x
    ...
```
Cost (measured): 110 ns today vs 95 ns for the prototype (no slower).

### 5. `Grid.index(v)`: the raising twin of `find`  [idiom] · S
Today: `g.find("S")` returns `None` when absent; the failure appears later as an unpack error in
`neighbors4`.
Proposed: `g.index(v) -> Point`, raising `ValueError: 'S' not in grid`, exactly the `str.find` /
`str.index` and `list.index` convention. The template cheat-sheet uses `index` for start cells.
Why: the stdlib already has this pair; Python users know which one raises.

### 6. `DefaultMap(value)` shares a mutable value  [fix] · S
Today: `m = DefaultMap([]); m["a"].append(1); m["b"]` → `[1]`.
Proposed: raise `TypeError("DefaultMap([]) would share one list; use DefaultMap(list)")` for an
unhashable non-callable value. The GUIDE points at `collections.defaultdict`, which Python has; KIT.md
lists `DefaultMap` only "where the language lacks one" (see 11).

### 7. `IntervalSet` is O(n) per query; `Interval` doesn't unpack  [fix] + [idiom] · S
Today: `contains` and `add` build `[iv.lo for iv in ivs]` on every call; `lo, hi = iv` raises
`TypeError: cannot unpack non-iterable Interval object`.
Proposed: `bisect.bisect_right(self._ivs, x, key=lambda iv: iv.lo)` (3.10+); `Interval.__iter__`
yielding `lo, hi`. Keep `Interval` a `__slots__` class rather than a NamedTuple.
Cost (measured, 1000 intervals): `contains` 11.6 µs → 0.35 µs (0.07 µs with a cached `lo` list).
Construction: slots class 56 ns, NamedTuple 145 ns, frozen slots dataclass 160 ns, which is why
`__iter__` beats converting the type (`Interval.merge` of 1000 pairs is 355 µs today).
Also: `len(Interval(0, 2**64))` raises `OverflowError` (CPython's `__len__` limit); `iv.len()` is fine.
The GUIDE should say so.

### 8. `shoelace` loses precision past 2^53  [fix] · S
Today: a 1000000001 × 1000000003 rectangle gives `1.000000004e+18`; the exact area is
1000000004000000003 (off by 3 after `int()`).
Proposed: `return abs(s) // 2 if s % 2 == 0 else abs(s) / 2`. Conformance compares numerically, so it
still passes. KIT.md says `float`; in Python an int that equals the float is no surprise, and Python
is the one SDK where it costs nothing to be exact.

### 9. Grid searches: a neighbour helper, and honest costs  [spec] · S
Today every grid search writes `lambda p: [q for q in g.neighbors4(p) if g[q] != "#"]`.
Proposed (useful in every SDK; the `bfs_grid` conformance adapter writes the same lambda):
```python
r = bfs(start, g.moves4(wall="#"), goal)
r = bfs(start, g.moves4(ok=lambda c: c in ".E"), goal)
```
`wall` takes a char or a set of chars; `ok` a cell predicate. Keywords keep "is this the wall or the
floor?" unambiguous.
Cost (measured, 141×141 open grid, BFS corner to corner): kit `bfs` + lambda 28.7 ms; hand-written
`deque` BFS 9.9 ms (kit is 2.9× slower). `g.neighbors4(p)` costs 480–560 ns, about half of it creating
`Point`s (281 ns returning plain tuples). A precomputed adjacency dict brings the search to 10.9 ms
but takes 25 ms to build, so it only pays off from the second search. The GUIDE should give these
numbers; `moves4` itself is a convenience, not a speedup.

### 10. `Dir` as a Point-valued enum  [idiom] · M
Today `Dir` is an `IntEnum`; moving needs `p.step(d)` or `p + d.delta()`, because `p + Dir.E` raises.
Proposed:
```python
class Dir(Point, Enum):
    N = (0, -1); E = (1, 0); S = (0, 1); W = (-1, 0)
    # turn_left/right, reverse, from_char, to_char, arrow as today, through a lookup table

p + Dir.E          # Point(4, 3)
p + Dir.S * 2      # Point(3, 5)
dx, dy = Dir.W
```
Why: a direction *is* a delta; Python's tuple-mixin enums let one value be both. Prototyped in
`proto_dir.py`: hashing, unpacking, `Dir.N.x` and Point arithmetic all work.
Cost (measured): `p + d` 194 ns vs `p.step(d)` 225 ns and `p + d.delta()` 211 ns.
Breaks: `IntEnum` arithmetic (`Dir((d + 1) % 4)`, which the docstring advertises, `int(d)`, using a
`Dir` as a list index) and sort order (row-major instead of N E S W). Conformance only uses
`from_char`/`delta`/turns/`arrow`, so it is unaffected. See open question 3.

### 11. Laziness: no generator input functions; say so  [idiom] · S
Measured (first int per line, keep evens, sum):

| version | 1k lines | 100k lines |
|---|---|---|
| `lines()` list + list comprehensions | 309 µs | 31.6 ms |
| `lines()` list + generator expressions | 300 µs | 30.2 ms |
| generator `iter_lines` (str.find) + genexprs | 380 µs | 38.9 ms |
| hand-written `split` loop | 169 µs | 17.1 ms |

A lazy splitter is ~25% *slower* in CPython: `str.split` runs in C. The only gain is memory (peak
6 MB for `lines()`, 25 MB for `int_rows()` at 100k lines, far beyond any puzzle input). So: no
`lines_iter`. The GUIDE should say "the kit returns lists, which is the fast path; compose with
generator expressions and `itertools` (`pairwise`, `accumulate`, `groupby`, `islice`)". Also say that
a search's `neighbors` callback may be a generator function (it already works). `Grid.positions()`
returns a list while `Grid.items()` is a generator; leave both and document the difference.

### 12. Smaller idiom and doc fixes  [idiom/fix] · S
- `viz` should be keyword-only in `bfs`/`dijkstra`/`astar`/`flood_fill`
  (`def bfs(start, neighbors, is_goal=None, *, viz=None)`).
- `memoize` hits cost **2.7×** `functools.cache` (70 vs 26 ns), not the 1.5× the GUIDE claims. Fix the
  number and tell users that `functools.cache` is fine when recursion is shallower than ~100k levels.
- Typing: no `py.typed` marker; hints use `typing.List`/`Optional` (fine on 3.10, but `list[int]` and
  `X | None` read better); `grid()` and `digit_grid()` return untyped `Grid`; `parse` is typed as
  `list | dict | None`, which helps nobody (finding 3 is the real fix).
- `Counter.get(k)` returns 0 for a missing key (stdlib `Counter.get` returns `None`); `c[k]` already
  returns 0. Harmless, but the GUIDE should show `c[k]`.
- The star import shadows `collections.Counter` with the kit's subclass (different `most_common` tie
  order); worth one GUIDE line.

### 13. Discoverability  [idiom] · S
- Template cheat-sheet: show the unpacking forms, which are the Python shortcut and appear nowhere:
  `for a, b in inp.int_rows()`, `rules, updates = inp.blocks()`,
  `for n, a, b in inp.parse_lines("{:d} {:d} {:d}")`, and `start = g.index("S")` after finding 5.
- GUIDE "Using it" is one kitchen-sink example mixing views and kit. Add a "Common shapes" section
  with the four solutions above, plus a `match` example for multi-format lines, which works today
  with the stdlib:
  ```python
  for line in inp.lines():
      match line.split():
          case ["rect", dims]: w, h = ints(dims)
          case ["rotate", "row", y, "by", n]: ...
  ```
- Point at the stdlib instead of the kit where Python has it: `math.prod`, `math.lcm(*xs)`, `sum`,
  `itertools.combinations/permutations` (the kit's are one-line wrappers), `bisect` with `key=`,
  `collections.deque`, `heapq`. `lib/python/user/chunks` duplicates `itertools.batched` (3.12+).

### 14. Number widths  [idiom] · S (docs only)
Python ints are unbounded: `ints`, `{:d}`, `crt`, `lcm` and `lattice_points` never overflow
(`ints("123456789012345678901234567890")` is exact). KIT.md says 64-bit; Python exceeds it. The only
precision losses are `{:f}`/`floats` (IEEE doubles, as everywhere) and `shoelace` (finding 8). The
GUIDE should say this in one paragraph, since it is a real reason to pick Python for a puzzle.

## Cross-language notes

### Convention vs. consistency (9)
| KIT.md shape | Python practice | which wins here |
|---|---|---|
| `parse` → `null` on no match | `re.fullmatch` → `None` | agree. Add `strict=` / `parse_all` (2) |
| `parse(pattern, s)` argument order | `re.fullmatch(pattern, string)` | agree |
| named captures → "map/object" | records/tuples destructure; dicts don't | **idiom** (surface): record (1). The JSON shape stays an object |
| unnamed captures → list | tuples for fixed-size heterogeneous data | **idiom**: tuple (1) |
| `find(v) -> (x, y)?` | `str.find` / `str.index` pair | keep `find`, **add** `index` (5) |
| `get(x, y)` → none outside | `dict.get(k, default)`, `obj[k]` raises | both exist; fix the default (4) |
| `set(x, y, v)` | `g[p] = v` | keep `set` for the spec; GUIDE leads with `g[p] = v` |
| `Interval.len()` | `len(iv)` | both exist; `__len__` is clamped at 0 and capped at 2^63 (Python rules). Fine |
| `Dir` "one of N E S W" | enum; tuple-mixin enum can carry the delta | **idiom** (10), open question 3 |
| `dijkstra` neighbours yield `(node, cost)` | `heapq` users write `(cost, node)` | **consistency**: the order is semantic. With int nodes a swapped tuple runs and returns wrong answers, and users carry this between languages |
| `UnionFind(n)` over `0..n-1` | dict-keyed, any hashable | **superset**: `UnionFind()` without `n` could take any hashable key lazily; `UnionFind(n)` unchanged. Small, optional |
| `memoize` "language-specific" | `functools.cache` | justified divergence (deep recursion), cost documented (12) |
| 64-bit ints | unbounded ints | Python exceeds; never narrow it (14) |
| `(x, y)`, 0-based, y down | `cells[y][x]` storage | **consistency**: `(x, y)` everywhere in the API; `cells[y][x]` only as the documented escape hatch |

Semantics (what `ints` matches, what `lines` drops, neighbour order, `most_common` ties) are pinned by
conformance and must not move; none of the proposals touch them.

### Strengths left unused (10)
Ranked by value, with divergence from other SDKs:

1. **Tuple unpacking of parse results** (finding 1). Per-pattern records: `n, a, b = p`, `p.n`,
   hashable. *Divergence: representation only.* Go has `p.Int3(...)`, Rust/TS their own; the
   values, field names, order and `None`-on-no-match are identical. Conformance needs a two-line
   `to_json` change.
2. **Keyword arguments** for variants instead of new names: `parse(..., strict=True)`,
   `parse_all(..., into=Move)`, `g.moves4(wall="#")`, keyword-only `viz=`. *Divergence: small.* The
   function names stay the spec's; only optional behaviour hangs off keywords, where Go needs
   `MustParse` and Rust a separate fn.
3. **Dataclasses / NamedTuple as parse targets** (`into=`, finding 3). The only way Python gets static
   types out of a pattern string. *Divergence: Python-only addition*, nothing changes for code that
   doesn't use it. Rust's `FromStr`/`TryFrom` is the analogue; a cross-language note could align them
   in spirit, not in name.
4. **Structural `match`**: works today on unnamed results (`case (a, b)` / `case None`) and on
   `line.split()`. Needs GUIDE examples, not code. With records, `case (n, a, b)` keeps working;
   mapping patterns on named results stop working (the trade in finding 1).
5. **Tuple-mixin enum for `Dir`** (finding 10): `p + Dir.E`. *Divergence: moderate* (breaks
   `IntEnum` arithmetic); same names and conformance.
6. **`__iter__` / `__contains__` / `__getitem__` protocols**: `Interval` unpacking (7), `g.index`
   (5). Grid already does `g[p]`, `g[x, y]`, `p in g`, `str(g)` and blocks ambiguous `iter(g)`.
7. **Generators**: deliberately *not* for input shaping (measured slower, 11); fine for `neighbors`
   callbacks (document) and `Grid.items()`.
8. **Type hints**: `py.typed`, PEP 604 syntax, `into: Callable[..., T]`. With a 3.12 minimum,
   `class Grid[T]` (PEP 695). Low runtime value, real editor value.

Considered and rejected: complex numbers as points. They are the classic Python AoC trick (`z + 1j`
24 ns vs `Point + Point` 166 ns, rotation by multiplying with `1j`), but they don't order, don't
unpack, and would split every kit signature in two. GUIDE can mention them for hand-written hot loops.

### Weaknesses accommodated (11)
- **`DefaultMap`**: KIT.md says "where the language lacks one"; Python doesn't. Fix the sharing bug
  (6) and mark it as a spec alias, with the GUIDE showing `defaultdict`. Don't extend it.
- **`combinations` / `permutations` / `gcd` / `lcm` wrappers** over `itertools` and `math`: keep for
  name portability (users type `combinations` from muscle memory), but the GUIDE should name the
  stdlib. Note that `lcm` loops in Python while `math.lcm` is C.
- **`Grid.set(x, y, v)` / `get(x, y)` / `to_string()` / `Interval.len()` / `Counter.add`**: spec
  spellings of things Python does with operators. Cheap to keep; the GUIDE should lead with the
  operator forms.
- **`binary_search`**: `bisect.bisect_left(range(lo, hi), True, key=pred)` is the stdlib form. Keep
  for uniformity.
- **Not to import from Go**: `Two`/`Three`, `Int2`/`Int3`, `Atoi`, `Sum`. They exist because Go
  can't destructure or overload; Python's unpacking (exact length, `a, b, *_ =` for "at least")
  already covers them. No Python shape exists today purely because another language needed it,
  apart from the spec-name aliases above. That should stay true.

### Must stay uniform (12)
- **Conformance semantics**: `ints`' sign rule, `lines` dropping trailing empties, `blocks`, parse
  placeholder regexes and whole-string matching, neighbour order N E S W / N NE E …, row-major
  `find`/`find_all`/`positions`, Point ordering `(y, x)`, `Dir.from_char` accepted chars, inclusive
  intervals with adjacent merging, `most_common` ties, `topo_sort` smallest-first, `crt` smallest
  non-negative, `binary_search` half-open.
- **Names users carry between languages**: `int_rows`, `blocks`/`sections`, `parse_lines`,
  `parse_all` (new), `find_all`, `neighbors4/8`, `get_wrap`, `bfs`/`dijkstra`/`astar`, `goal`, `path`,
  `dist`. Specialisations add keywords and protocols; they don't rename.
- **Coordinate order and tuple orders**: `(x, y)`, `(node, cost)`, `(mu, lambda)`, `(x, M)` for `crt`.
- **Field names and order of named captures**: the record's field order is the pattern's order,
  as the dict's is today.
- **"No result" contract**: `None` for no match / out of bounds in the non-strict calls; the strict
  variants must fail on exactly the inputs where the lenient ones return `None` (message text may
  differ).
- **Instrumentation and protocol**: `viz=(ctx, id)`, highlight styles `frontier`/`visited`/`path`,
  frame cadence, view kinds and ops.
- **The docs' structure**: KIT.md stays the single API list. Python-only additions (`into=`,
  `strict=`, `index`, `moves4` keywords, record accessors) go in the Python GUIDE.

## Open questions
1. Named parse results: switch to records (unpacking, hashable, faster to build) at the cost of
   `isinstance(p, dict)`, mapping `match` patterns and `"n" in p`? Or keep dicts and only add `into=`?
2. Minimum Python: stay at 3.10, or raise to 3.12 (`itertools.batched`, PEP 695 `class Grid[T]`)? The
   GUIDE's `memoize` rationale already assumes 3.11+ behaviour (recursion off the C stack); on 3.10
   it rests on the 1 GiB thread stack alone.
3. `Dir` as a Point-valued enum: worth breaking `Dir((d + 1) % 4)` and `int(d)`?
4. Strict single-line parse: `parse(..., strict=True)`, or only the spec's `parse_all`?
5. `moves4(wall=...)` / `moves4(ok=...)`: spec it for every SDK (with a conformance adapter that
   replaces the hand-written lambda in `bfs_grid`), or Python-only?
6. `DefaultMap`: fix and keep as a spec alias, or deprecate in Python?
