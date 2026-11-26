# adv kit — API reference (language-neutral)

The **kit** is the utility library that ships with every adv SDK. This document defines its API
and semantics. The conformance cases in `kit/*.json` pin the behavior, and every SDK must pass
all of them (`cargo xtask sdk-test`). **New utilities are added here first, spec-first**, with
cases, then implemented in each SDK.

Names below are `snake_case`. Each SDK adapts them to its own conventions:

| neutral            | Rust (`adv_sdk::kit`) | Go (`adv/kit`)     | Python (`adv.kit`) | TypeScript (`kit.ts`) |
|--------------------|-----------------------|--------------------|--------------------|-----------------------|
| `int_rows(text)`   | `int_rows(&str)`      | `IntRows(string)`  | `int_rows(str)`    | `intRows(string)`     |
| `Grid.find_all(v)` | `grid.find_all(&v)`   | `g.FindAll(v)`     | `g.find_all(v)`    | `g.findAll(v)`        |

Integers are 64-bit signed (`i64` / `int64` / `int` / `number`; TypeScript uses `bigint` internally
where results may exceed 2^53, such as `crt` and `lcm`, and returns `number` when the value is safe).
Coordinates are `(x, y)` = (column, row), origin top-left, with `y` growing downward.

---

## 1. Input shaping

All functions take the raw input text, exactly as read from stdin.

| function | result | semantics |
|---|---|---|
| `lines(text)` | `[str]` | Split on `\n`, strip one trailing `\r` per line, and drop **trailing** empty lines. Interior empty lines are kept. |
| `blocks(text)` | `[str]` | Split on runs of one or more blank lines (lines that are empty after stripping `\r`). Each block is its lines joined with `\n`, with no trailing newline. Empty blocks are dropped. `sections` is an alias. |
| `words(text)` | `[str]` | Split on any whitespace; empty strings dropped. |
| `chars(s)` | `[str]` | Unicode scalar values of `s` (newlines included if present). |
| `ints(text)` | `[int]` | Every match of `\d+`, with an optional leading `-` that counts as a sign **only if** the character before the `-` is not alphanumeric (or the `-` is at the start). So `x=-3` gives `-3`, `5-8` gives `5, 8`, `a-1` gives `1`. |
| `uints(text)` | `[int]` | Every `\d+` (signs ignored). |
| `floats(text)` | `[float]` | Like `ints` but matches `\d+(\.\d+)?`, with the same sign rule. |
| `int_rows(text)` | `[[int]]` | `ints` applied to each of `lines(text)`. Empty lines give `[]`. |
| `grid(text)` | `Grid[str]` | Each cell is one char of `lines(text)`. Width = longest line; shorter rows are padded with `" "`. |
| `digit_grid(text)` | `Grid[int]` | Like `grid`, but each cell is its digit value; non-digits become `-1`. |
| `parse(pattern, s)` | values or null | See below. |
| `parse_lines(pattern, text)` | `[values or null]` | `parse` applied to each of `lines(text)`. |

### `parse` patterns
A pattern is literal text with placeholders. It must match the **whole** string.

| placeholder | matches | value |
|---|---|---|
| `{}` / `{name}` | `.*?` (lazy) | string |
| `{:d}` / `{name:d}` | `-?\d+` | int |
| `{:f}` / `{name:f}` | `-?\d+(\.\d+)?` | float |
| `{:w}` / `{name:w}` | `\S+` | string |

- `{{` and `}}` are literal braces. All other text is matched literally, whitespace included.
- With **unnamed** placeholders the result is a list. With **named** ones it is a map/object/struct. Mixing the two is an error.
- If the string doesn't match, the result is `null` / `None` / `nil`. Go returns `(nil, false)`, and Rust returns `Option`.

## 2. Data structures

### `Grid[T]`
`width`, `height`, `get(x, y) -> T?` (none outside the bounds), `set(x, y, v)`, `in_bounds(x, y)`,
`get_wrap(x, y)` (both coordinates taken modulo the size, with negatives wrapped),
`find(v) -> (x, y)?` (first match in row-major order), `find_all(v) -> [(x, y)]` (row-major), `count(v)`,
`neighbors4(x, y)` (in-bounds only, in the order **N, E, S, W**), `neighbors8(x, y)` (in-bounds only, in the order
**N, NE, E, SE, S, SW, W, NW**), `rows()`, `cols()`, `transpose()`, `rotate_cw()`, `rotate_ccw()`,
`map(f) -> Grid[U]`, `positions()` (all `(x, y)`, row-major), `to_string()` (rows joined with `\n`, each row's
cells concatenated as strings), `new(width, height, fill)`, and `show(ctx, id)` (instrumentation, §4).

### Geometry
- `Point(x, y)`: `+`, `-`, `* scalar`, `manhattan(other)`, `neighbors4()`, `neighbors8()`. Points are hashable and comparable as `(y, x)`, which gives row-major order.
- `Dir` is one of `N E S W`:
  - `delta()`: N=(0,-1), E=(1,0), S=(0,1), W=(-1,0).
  - `turn_left()`, `turn_right()`, `reverse()`.
  - `from_char(c)`: accepts `^>v<`, `URDL` and `NESW`, case-insensitive for letters.
  - `to_char()` gives `N`/`E`/`S`/`W`; `arrow()` gives `^>v<`.
- `manhattan(a, b)`.

### Collections
- `Counter`: `add(k, n=1)`, `get(k)`, `most_common()`. `most_common` sorts by count descending, then by key ascending in natural order.
- `DefaultMap(factory)` (where the language lacks one).
- `Interval(lo, hi)`: **inclusive** on both ends. Operations are `len()` (hi - lo + 1), `contains(x)`, `intersect(other) -> Interval?` and `merge(list) -> [Interval]` (sorted; overlapping **or adjacent** intervals coalesce). `IntervalSet` adds `add`, `remove`, `total()` and `contains`.
- `UnionFind(n)`: `find`, `union(a, b) -> bool` (true if the two were previously in separate groups), `size(x)`, `groups()` (count).

## 3. Algorithms
Graph searches are generic over the node type and take a `neighbors(node)` callback.

| function | signature (neutral) | notes |
|---|---|---|
| `bfs` | `bfs(start, neighbors, is_goal?) -> {dist: map, goal: node?, path: [node]?}` | Unweighted. `path` runs from start to goal, both included. |
| `dfs` | `dfs(start, neighbors) -> [node]` | Visit order (preorder, neighbors in the order given). |
| `dijkstra` | `dijkstra(start, neighbors_with_cost, is_goal?) -> {dist, goal?, path?}` | Non-negative costs. |
| `astar` | `astar(start, neighbors_with_cost, heuristic, is_goal) -> {cost, path}?` | The heuristic must be admissible. |
| `flood_fill` | `flood_fill(grid, start, same(a, b)?) -> [(x, y)]` | 4-connected; by default it fills cells equal to the start cell. |
| `regions` | `regions(grid) -> [[(x, y)]]` | All 4-connected groups of equal cells. |
| `topo_sort` | `topo_sort(nodes, edges) -> [node]?` | Kahn's algorithm, with ties broken by **smallest node first**. Returns null if there is a cycle. |
| `find_cycle` | `find_cycle(start, step) -> (mu, lambda)` | Hashes each state. `mu` = index of the first repeated state, `lambda` = cycle length. |
| `nth_state` | `nth_state(start, step, n)` | The state after `n` steps, using `find_cycle` to skip ahead. |
| `memoize` | language-specific | Python decorator, TS/Go/Rust wrapper or map helper. |
| `gcd`, `lcm` | `gcd(a, b)`, `lcm(values)` | Non-negative results. |
| `crt` | `crt(residues, moduli) -> (x, M)?` | Generalized CRT, so moduli need not be coprime. `x` is the smallest non-negative solution and `M` the combined modulus. Returns null if there is no solution. |
| `shoelace` | `shoelace(points) -> float` | Absolute polygon area. Vertices are given in order. |
| `lattice_points` | `lattice_points(points) -> {interior, boundary}` | Pick's theorem for a lattice polygon given by its vertices. `boundary` = sum of `gcd(|dx|, |dy|)` over the edges. |
| `combinations` | `combinations(items, k)` | In itertools order. |
| `permutations` | `permutations(items)` | In itertools order. |
| `binary_search` | `binary_search(lo, hi, pred) -> int` | The first `x` in `[lo, hi)` for which `pred(x)` is true (pred must be monotone), or `hi` if there is none. |

## 4. Instrumentation
Kit structures can visualize themselves through the SDK's `ctx`:
- `grid.show(ctx, id, title?)` declares a `grid` view and sends a snapshot. From then on, the grid's own `set` emits a `patch` `set` op, but only when `ctx.verbosity >= 3`. At verbosity 2, the SDK sends a fresh snapshot at each `ctx.frame()` for every shown structure that changed since the previous frame.
- `bfs`, `dijkstra`, `astar` and `flood_fill` accept an optional `viz = (ctx, grid_view_id)`. With it, they highlight `frontier`, `visited` and finally `path` on that grid view, calling `ctx.frame()` once per BFS layer or once per N pops, with N ≥ 1 configurable (default 1).
- Below verbosity 2, instrumentation does nothing and costs nothing beyond a branch.

The output shapes are defined in `adv_protocol::views`. The protocol is described in
`crates/adv-protocol/GUIDE.md`.
