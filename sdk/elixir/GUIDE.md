# sdk/elixir — guide
**Language version:** Elixir 1.20 (developed and tested against Elixir 1.20.5 precompiled for
OTP 29, on Erlang/OTP 29.1.3). No minimum below 1.20 has been tested. Toolchain:
`mise.elixir.toml` (`core:erlang` 29.1.3 + `core:elixir` 1.20.5-otp-29).

**Purpose / where it fits:** this is the Elixir SDK for adv puzzle solutions: modules `Adv`
(run, logging, values, progress, invocation, view constructors, frames, layout), `Adv.Input`
(`lines`, `ints`, `int_rows`), one module per view kind (`Adv.Grid`, `Adv.Array`, ...) and the
kit (`Adv.Kit`, `Adv.Grid2D`, `Adv.Search`, ...).
Elixir is a **guest** of the Erlang SDK ([`sdk/erlang`](../erlang/GUIDE.md)): the protocol
(flag/env parsing, stdin, NDJSON, exit codes) and the view emitter are done by the Erlang
modules `:adv` and `:adv_*`, and this SDK is a thin layer that adds Elixir conventions (`nil`,
`inspect/1`, `?`-predicates, defaults, keyword options) and makes `hello` say `elixir/0.1.0`.
Standard library only. **Tier 3**, T2-lite (inherited from the host, see "Views"); the kit is
a facade over the host's kit (see "Kit").

## Using it
A solution is a script, `main.exs`:
```elixir
defmodule Main do
  import Adv.Input

  def part1(input, ctx) do                 # input: the puzzle input, a UTF-8 string
    nums = ints(input)
    Adv.log(ctx, "#{length(nums)} numbers")
    Adv.value(ctx, :first, hd(nums))
    Enum.sum(nums)
  end

  def part2(_input, _ctx), do: Adv.not_implemented()
end

Adv.run(&Main.part1/2, &Main.part2/2)
```
adv runs the `[build]` step `elixir <sdk_rel>/sdk/elixir/build.exs`, then
`elixir -pa <sdk_rel>/.adv/erlang/lib/adv/ebin -pa <sdk_rel>/.adv/elixir/sdk/ebin -pa <sdk_rel>/.adv/elixir/user/ebin main.exs --event aoc --year 2025 --day 3 --part 1 --verbosity 2 --format ndjson --input sample`.
By hand, from the solution directory, the same command with only `--part 1 < input.txt` prints
just the answer (the template's `adv.toml` comment spells it out with the right `../`).

### API (module `Adv`)
| function | |
|---|---|
| `run(part1, part2 \\ nil, opts \\ [])` | parse `System.argv()` + `ADV_*` env, read stdin, call the part, emit, halt with the exit code. A part is a `fn input, ctx -> result end` (`&Main.part1/2`), a 1-arity fun of the input, or `nil` (not implemented). Option `argv:` overrides `System.argv()` |
| `log(ctx, msg)` | info log; a string as it is, any other term as `inspect(term)` |
| `trace/2`, `debug/2`, `info/2`, `warn/2`, `error/2` | logs at that level |
| `value(ctx, name, value)` | watched value, sent as JSON: numbers, strings, booleans, `nil` → null, atoms → strings, lists, maps (keys → strings); tuples, structs and pids as their `inspect` text |
| `progress(ctx, done, total \\ nil, label \\ nil)` | progress bar (throttled to one per 20 ms; `done >= total` always goes out) |
| `send(ctx, map)` | raw protocol message (ndjson only, ungated) |
| `verbosity(ctx)`, `part(ctx)`, `sample?(ctx)`, `invocation(ctx)` | the invocation (`invocation/1` is a map with atom keys: `:event`, `:year`, `:day`, `:part`, `:verbosity`, `:format`, `:input`) |
| `not_implemented(detail \\ nil)` | end the part with "not implemented" (exit 3) |
| `sdk_name()`, `version()` | `"elixir/0.1.0"`, `"0.1.0"` |

`Adv.Input`: `lines/1` (kit semantics: split on `\n`, strip one trailing `\r`, drop trailing
empty lines), `ints/1` (kit sign rule: `"x=-3"` → `[-3]`, `"5-8"` → `[5, 8]`), `int_rows/1`.

Logging, `value` and `progress` are gated on verbosity (>= 1) before anything is formatted, so
calling them in a hot loop at verbosity 0 costs a map lookup.

**Results** become the answer text: strings as they are, numbers and atoms in their usual form,
structs with a `String.Chars` implementation via `to_string/1`, anything else (lists, tuples,
maps, other structs) as `inspect/1`. Returning `nil` or `:ok` is reported as a missing result
(exit 1): that is what a forgotten return value usually is (`IO.puts/1` returns `:ok`).

**Exit codes** (from the host): 0 ok; 1 the part raised, threw or exited (the message is e.g.
`part 1 raised error: RuntimeError: probe failure (at main.exs:10)`, using the exception's
`message/1`; the stack goes to stderr, in Elixir notation); 2 bad flag values or an unknown
part; 3 not implemented (`Adv.not_implemented/0,1`, or `nil` as the part).

## Views
```elixir
def part1(input, ctx) do
  rows = lines(input)
  g = Adv.grid(ctx, :map, rows, title: "Map", palette: %{"#" => "#666666", ?O => :good})
  Adv.Grid.set(g, {1, 0}, ?@)                      # ops return :ok, coalesced into patches
  Adv.Grid.highlight(g, [{1, 0}, {2, 0}], :frontier)
  Adv.frame(ctx, "step 1")                         # a timeline step
  regs = Adv.map(ctx, :regs, %{a: 0}, title: "Registers", sorted: true)
  Adv.layout(ctx, Adv.Layout.row([g, regs], [3, 1]))
  ...
```
Views are sent at verbosity >= 2 in `ndjson` format. Otherwise every constructor returns the
inert handle `:adv_null_view`, which every view function accepts and ignores, so call them
unconditionally; use `Adv.viz?(ctx)` only to skip expensive preparation (a label for
`frame/2` can be a `fn -> ... end`, only called when views are on).

| function | |
|---|---|
| `Adv.grid(ctx, id, rows \\ [], opts \\ [])` | rows: a string with newlines, or a list of rows (strings, one cell per character, or lists of cells). opts: `:palette`, `:cell_width`, `:rulers` |
| `Adv.array(ctx, id, items \\ [], opts)` | items: JSON values |
| `Adv.map(ctx, id, entries \\ [], opts)` | a map or a list of `{key, value}` (keyword lists too; a list keeps its order). opts: `:sorted` |
| `Adv.tree(ctx, id, nodes \\ [], opts)` | nodes: `%{id:, label:, parent:}` or `{id, label}` / `{id, label, parent}` |
| `Adv.graph(ctx, id, {nodes, edges} \\ {[], []}, opts)` | nodes: id, `{id, label}`, `{id, label, x, y}` or a map; edges `{from, to}`, `{from, to, label}` or a map. opts: `:directed` |
| `Adv.code(ctx, id, lines \\ [], opts)` | opts: `:pc` |
| `Adv.memory(ctx, id, cells \\ [], opts)` | integers. opts: `:base`, `:radix`, `:width` |
| `Adv.series(ctx, id, %{name => [num]} \\ %{}, opts)` | |
| `Adv.text(ctx, id, text \\ "", opts)` | |
| `Adv.custom(ctx, kind, id, data \\ nil, opts)` | a plugin-rendered kind; data (JSON) is the first snapshot |
| `Adv.frame(ctx, label \\ nil)`, `Adv.layout(ctx, root)`, `Adv.flush(ctx)` | timeline step, arrangement (`Adv.Layout.row/column(children, weights \\ [])`, `Adv.Layout.view/1`), write buffered output now |
| `Adv.find_view(ctx, id)`, `Adv.viz?(ctx)` | an earlier view's handle (or `nil`), whether views are on |

`opts` is a title (string or atom) or a keyword list with `:title`, `:props` (extra `view`
props) and the kind's builders above; unknown keys raise `ArgumentError` (so a typo fails even
when views are off).

| module | functions (`v` = the handle; every module also has `title/2` and `prop/3`, and those with highlights `clear_highlight(v, style \\ nil)`, `clear_highlights/1`) |
|---|---|
| `Adv.View` | `title/2`, `prop/3`, `clear_highlight/1,2`, `clear_highlights/1`, `id/1`, `kind/1`, `enabled?/1` |
| `Adv.Grid` | builders `palette/2`, `cell_width/2`, `rulers(v, on \\ true)`; `set(v, {x, y}, c)`, `set(v, x, y, c)`, `set_many(v, [{{x, y}, c} \| {x, y, c}])`, `fill/2`, `resize(v, w, h, fill \\ nil)`, `highlight(v, points, style)`, `marker(v, {x, y}, label, style \\ nil)`, `clear_markers/1`, `snapshot(v, rows)` |
| `Adv.Array` | `set(v, i, x)`, `push/2`, `pop/1`, `insert/3`, `remove/2`, `swap/3`, `pointer(v, name, i \| nil)`, `highlight(v, indices, style)`, `snapshot(v, items)` |
| `Adv.Map` | builder `sorted(v, on \\ true)`; `set(v, k, x)`, `delete/2`, `clear/1`, `update(v, entries)`, `highlight(v, keys, style)`, `snapshot(v, entries)` |
| `Adv.Tree` | `add_node(v, id, label \\ nil, parent \\ nil)`, `set_label/3`, `remove/2` (subtree), `highlight(v, ids, style)`, `snapshot(v, nodes)` |
| `Adv.Graph` | builder `directed(v, on \\ true)`; `add_node(v, id, label \\ nil)`, `add_node(v, id, label, x, y)`, `add_edge(v, from, to, label \\ nil)`, `remove_node/2`, `remove_edge/3`, `set_label/3`, `highlight(v, nodes, edges, style \\ :current)`, `highlight_nodes/3`, `highlight_edges/3`, `snapshot(v, {nodes, edges})`, `snapshot(v, nodes, edges)` |
| `Adv.Code` | `pc/2`, `edit_line/3`, `insert_line/3`, `delete_line/2`, `annotate(v, line, text)` (`""` removes), `highlight(v, lines, style)`, `snapshot(v, lines, pc \\ nil)` |
| `Adv.Memory` | builders `radix/2`, `width/2`; `set(v, addr, int)`, `pointer(v, name, addr \| nil)`, `highlight(v, addrs, style)`, `snapshot(v, cells, base \\ 0)` |
| `Adv.Series` | `push(v, name, num)`, `clear(v, name \\ nil)` (`nil`: all), `clear_all/1`, `snapshot(v, series)` |
| `Adv.Text` | `set/2`, `append/2`, `snapshot/2` |
| `Adv.Custom` | `op(v, map)`, `patch/2` (same), `snapshot(v, data)` |

Conventions: **builders** (`title`, `prop`, `palette`, `sorted`, ...) return the handle, so
they pipe (`Adv.grid(ctx, :m, rows) |> Adv.Grid.rulers()`), and are free right after the
constructor; **ops** return `:ok`. Text arguments (ids, titles, labels, styles, keys) are
strings, atoms or numbers; other terms (e.g. a tuple map key) are sent as their `inspect/1`
text. Styles: `:current`, `:frontier`, `:visited`, `:path`, `:good`, `:bad`, `:dim` or
`"#rrggbb"`. A grid cell is a one-character string, a codepoint (`?@`) or a digit `0..9`.
Points are `{x, y}` or `[x, y]`. Collections of points/indices/keys may be any enumerable
(`MapSet`, ranges). JSON values (array items, map values, custom data, props): `nil` is null,
map keys become strings, tuples and structs are sent as their `inspect/1` text.

Mind the names: `alias Adv.Map` or `alias Adv.Code` shadows Elixir's `Map` / `Code`; call them
qualified (`Adv.Map.set/3`) instead.

**T2-lite.** Views come from the host's emitter, which keeps no mirror (shadow) of each view's
state. So at verbosity 2 every patch is sent, exactly as at verbosity 3; there is no "snapshot
per frame" compression (adv replays patch streams correctly at every verbosity). A title or
prop change after a view has been patched goes out with its next `snapshot/2`. Patches are
coalesced (up to 1024 ops per `patch` line), output is flushed at most every 50 ms, and
progress is throttled to one message per 20 ms, all in the host.

**Processes.** The host keeps view state in the process running the part: view calls from
other processes (`Task.async`, ...) are ignored. Do the work in tasks, and the view calls in
the part's process.

## Kit
```elixir
defmodule Main do
  use Adv.Kit            # imports Adv.Kit; aliases Grid2D, Point, Dir, Counter, Interval,
                         # IntervalSet, UnionFind, Search (all Adv.*)
  def part1(input, ctx) do
    g = input |> grid() |> Grid2D.show(ctx, :map, title: "Maze", palette: %{"#" => :dim})
    open = fn p -> Grid2D.neighbors4(g, p) |> Enum.reject(&(Grid2D.get(g, &1) == "#")) end
    Search.bfs(Grid2D.find(g, "S"), open, Grid2D.find(g, "E"), viz: {ctx, g}).cost
  end
end
```
The kit ([`sdk/spec/KIT.md`](../spec/KIT.md)) is a thin, pipe-friendly facade over the host's
kit modules (`:adv_kit`, `:adv_grid2d`, ...; see [`sdk/erlang/GUIDE.md`](../erlang/GUIDE.md)
"Kit"). It adds Elixir conventions: `nil` for "no result" (the host's `undefined` is converted),
`?`-predicates, default arguments, keyword options, any enumerable where a list is expected,
and the text argument first for `parse`.

| module | KIT.md | functions |
|---|---|---|
| `Adv.Kit` | §1, §3 math | `lines/1`, `blocks/1` (= `sections/1`), `words/1`, `chars/1`, `ints/1`, `uints/1`, `floats/1`, `int_rows/1`, `grid/1`, `digit_grid/1`, `parse(s, pattern)`, `parse_lines(text, pattern)`, `pattern/1`; `gcd/2`, `lcm/1` (enumerable), `lcm/2`, `crt(residues, moduli)`, `shoelace/1`, `lattice_points/1`, `combinations(items, k)`, `permutations/1`, `binary_search(lo, hi, pred)`, `find_cycle(start, step)`, `nth_state(start, step, n)`, `memoize/1`; `use Adv.Kit` |
| `Adv.Grid2D` | Grid, §4 | `new(w, h, fill)`, `from_rows(rows, pad \\ " ")`, `from_text(text, fun \\ nil)`, `from_map(map, fill \\ ".", size \\ nil)`; `width/1`, `height/1`, `size/1`, `grid?/1`, `get(g, p)`/`get(g, x, y)` (`nil` outside), `at/2,3` (raises), `get_wrap/2,3`, `in_bounds?/2,3`, `set(g, p, v)`/`set(g, x, y, v)`, `update/3,4`, `fill/2`; `find/2`, `find_all/2`, `count/2` (a value or a 1-arity predicate), `neighbors4/2,3`, `neighbors8/2,3`, `positions/1`, `to_list/1`, `to_map/1`, `reduce(g, acc, fn p, v, acc -> ... end)`, `rows/1`, `cols/1`, `row/2`, `col/2`, `transpose/1`, `rotate_cw/1`, `rotate_ccw/1`, `flip_h/1`, `flip_v/1`, `map(g, fun)` (`fun.(v)` or `fun.(p, v)`), `to_string/1`; `show(g, ctx, id, opts \\ [])`, `view/1`, `unlink/1` |
| `Adv.Point` | Point | `new/1,2`, `x/1`, `y/1`, `add/2`, `sub/2`, `mul/2`, `neg/1`, `manhattan/2`, `neighbors4/1`, `neighbors8/1`, `move(p, dir, n \\ 1)`, `compare/2` (row-major; `Enum.sort(points, Adv.Point)`), `le?/2`, `sort/1` |
| `Adv.Dir` | Dir | `all/0`, `from_char/1`, `to_char/1`, `arrow/1`, `delta/1`, `turn_left/1`, `turn_right/1`, `reverse/1` |
| `Adv.Counter` | Counter | `new(enum \\ [])`, `add(c, k, n \\ 1)`, `get/2`, `most_common(c, n \\ nil)`, `total/1` |
| `Adv.Interval` | Interval | `new/1,2`, `len/1`, `contains?/2`, `intersect/2` (`nil` if disjoint), `overlaps?/2`, `merge/1` |
| `Adv.IntervalSet` | IntervalSet | `new(enum \\ [])`, `add/2,3`, `remove/2,3`, `contains?/2`, `total/1`, `intervals/1` |
| `Adv.UnionFind` | UnionFind | `new(n \| enum)`, `find/2`, `union(uf, a, b) -> {merged?, uf}`, `join/3` (just the uf), `same?/3`, `size/2`, `groups/1`, `group_sizes/1`, `members/1` |
| `Adv.Search` | §3, §4 | `bfs(start, nbrs, goal \\ nil, opts \\ [])`, `dijkstra(start, nbrs, goal \\ nil, opts \\ [])`, `astar(start, nbrs, h, goal, opts \\ [])`, `dfs/2`, `flood_fill(grid, start, opts \\ [])`, `regions/1`, `topo_sort(nodes, edges)`, `path_to(result, node)` |

**Shapes.**
- **Data first**, so everything pipes: `input |> grid() |> Grid2D.find("S")`,
  `line |> parse("{x:d},{y:d}")` (note: the host's `:adv_kit.parse/2` takes the pattern first).
- **Text** is strings (charlists accepted). `chars`, grid cells and `parse` strings are UTF-8
  strings: compare grid cells with `"#"`, not `?#` (`Grid2D.set(g, p, ?#)` stores the integer
  35). The `palette:` of `Grid2D.show/4` accepts both, like `Adv.Grid`.
- **Points** are `{x, y}` tuples (input also `[x, y]`), **intervals** `{lo, hi}` inclusive,
  **directions** `:n | :e | :s | :w`. Elixir's term order compares `{x, y}` by `x` first: use
  `Adv.Point.sort/1` or `Enum.sort(points, Adv.Point)` for the kit's row-major order.
- **Counter** is a plain map, **IntervalSet** a sorted list of `{lo, hi}`, **Grid2D** and
  **UnionFind** opaque host records (no `Enum`/`Inspect` protocols: use `to_list/1`, `members/1`).
  Everything is immutable: `set`, `add`, `join`, ... return the new value.
- `parse`: unnamed placeholders give a list, named ones a map with **atom** keys
  (`%{name: n, speed: s} = parse(line, "{name:w} can fly {speed:d} km/s")`); `nil` on mismatch.
- **Search results** (`bfs`, `dijkstra`): `%{dist:, prev:, goal:, path:, cost:, start:}`, with
  `goal`/`path`/`cost` `nil` when no goal was reached; `astar` gives `%{cost:, path:}` or `nil`;
  `topo_sort` `nil` on a cycle. A goal is a node, a 1-arity predicate, or `nil`. Options may be
  given in the goal's place: `bfs(start, nbrs, viz: {ctx, :map})`.
- `memoize(fn self, arg -> ... self.(sub) ... end)` returns a memoized 1-arity function (a
  1-arity fun also works); use a tuple for several arguments. The cache lives in the calling
  process (its dictionary) until it ends.
- No `DefaultMap` (KIT.md: "where the language lacks one"): `Map.get(m, k, default)` and
  `Map.update(m, k, init, fun)` cover it.
- Names: `Adv.Grid2D` because `Adv.Grid` is the grid view. No kit module shadows an Elixir
  standard module (unlike the view modules `Adv.Map` and `Adv.Code`), so `use Adv.Kit`'s aliases
  are safe. `Adv.Input` and `Adv.Kit` both define `lines/1`, `ints/1`, `int_rows/1`: import one.

**Instrumentation (§4).** `g = Grid2D.show(g, ctx, id, opts)` declares a grid view with `g`'s
cells (strings as they are, integers in decimal) and returns `g` linked to it; `opts` is a title
or `title:`, `props:`, `palette:`. `set`/`fill` on a linked grid (and on grids derived from it
by `set`/`fill`/`update`) also send a patch op; shape changes return unlinked grids. Below
verbosity 2 `show` links nothing. T2-lite: verbosity 2 gets every patch, like 3, rather than a
snapshot per frame. Searches take `viz: {ctx, view}` or `{ctx, view, every}` (and/or
`every: n`), `view` being an id, a view handle or a shown `Grid2D`: `bfs`/`flood_fill` draw
`frontier`/`visited` per layer and `dijkstra`/`astar` per pop, a `frame` every `every`
layers/pops, and finally the `path`. Nodes `{x, y}` or tuples starting with `{x, y}` (e.g.
`{pos, dir}`) are drawn. An unknown view logs a warning and draws nothing.

## Import wiring, and why
BEAM languages have no source-level imports: `Adv.run(...)` loads the module `Elixir.Adv` from
the **code path** when it is first called. So the SDK only has to be compiled to `.beam` files
in a known place, and that place put on the code path.

1. **`[build]`** (`lock = "erlang"`) runs `elixir <sdk_rel>/sdk/elixir/build.exs`, which
   - runs the host's `escript <root>/sdk/erlang/build.escript` (the Erlang SDK `:adv` into
     `.adv/erlang/lib/adv/ebin`; it also builds `lib/erlang`, which is harmless), then
   - compiles `sdk/elixir/lib/**/*.ex` into `.adv/elixir/sdk/ebin` and the user's
     `lib/elixir/**/*.ex` into `.adv/elixir/user/ebin`, with `Kernel.ParallelCompiler`
     (so modules within a directory may depend on each other in any order).

   It finds the repo from its own location, so it needs no env. The lock is the host's, because
   this step writes the Erlang cache too.
2. **`[run]`** runs `elixir -pa <erlang sdk> -pa <elixir sdk> -pa <user lib> main.exs`. `elixir`
   compiles `main.exs` in memory (no output in the solution dir), and each `-pa` prepends one
   directory, so no OS path-list separator is involved. The dirs are relative
   (`{{sdk_rel}}/.adv/...`), resolved against the working directory, which is the solution dir
   both under adv and in the documented manual command.

Why `.exs` scripts plus a shared cache, not a Mix project per solution: Mix would add a
`_build` dir, a `mix.exs` and Mix's own startup and compile checks to each solution, and Mix cannot express "depend
on these beams" without a path dependency per solution. Why compile the SDK in a build step
rather than `Code.require_file` from `main.exs`: compiling the SDK on every run would add its
compile time to every run, and the user's file would need a path-dependent header.

Caveat: `-pa` silently drops directories that don't exist at startup. A manual run before the
first build fails at compile time with `module Adv.Input is not loaded and could not be found`
(or, without the import, an `UndefinedFunctionError` for `Adv.run/2`). Run the build command
once. If only the Erlang cache is missing, `Adv.run` prints a hint to run the build.

## Beam cache
```
<root>/.adv/erlang/lib/adv/ebin/          the host SDK (:adv, :adv_invocation, :adv_emit, :adv_view, :adv_grid, ...); see sdk/erlang/GUIDE.md
<root>/.adv/elixir/sdk/ebin/              Elixir.Adv.beam, Elixir.Adv.Input.beam, Elixir.Adv.View.beam, Elixir.Adv.Grid.beam, ...
<root>/.adv/elixir/sdk/ebin/.built        marker: Elixir version, OTP release, source list
<root>/.adv/elixir/user/ebin/             every module of lib/elixir/**/*.ex (User, ...)
<root>/.adv/elixir/user/ebin/.built
```
Incremental per directory: a directory is recompiled as a whole when a source or `build.exs` is
newer than its `.built` marker, the source list changed, or the Elixir/OTP version changed.
Beams are compiled into a sibling temp dir and renamed into place; beams of deleted modules are
removed. A no-op build takes about 0.5 s (two VM starts: `elixir` and the host's `escript`).

## Module map
| file | key items |
|---|---|
| [`lib/adv.ex`](lib/adv.ex) | `Adv`: `run/1,2,3` (wraps parts: answer conversion, `nil` → not implemented), logging, `value`, `progress`, `send`, invocation accessors, `not_implemented`; view constructors (`grid/4` ... `custom/5`), `frame/2`, `layout/2`, `flush/1`, `find_view/2`, `viz?/1` |
| [`lib/adv/view.ex`](lib/adv/view.ex) | `Adv.View`: the shared view functions, handle/style/point types, and `use Adv.View` (the re-exports of every kind module) |
| `lib/adv/grid.ex`, `array.ex`, `map.ex`, `tree.ex`, `graph.ex`, `code.ex`, `memory.ex`, `series.ex`, `text.ex`, `custom.ex` | one module per view kind (`Adv.Grid`, ...): builders and ops over the host's `:adv_<kind>` (mostly `defdelegate`; JSON values, map keys and enumerables are normalized first) |
| [`lib/adv/layout.ex`](lib/adv/layout.ex) | `Adv.Layout`: `row/1,2`, `column/1,2`, `view/1` over `:adv_layout` |
| [`lib/adv/internal.ex`](lib/adv/internal.ex) | `Adv.Internal` (hidden): term -> text/JSON conversions, constructor option parsing (`Keyword.validate!`) |
| [`lib/adv/input.ex`](lib/adv/input.ex) | `Adv.Input`: `lines/1` (delegates to `:adv.lines/1`), `ints/1`, `int_rows/1` |
| [`lib/adv/kit.ex`](lib/adv/kit.ex) | `Adv.Kit` over `:adv_kit`: input shaping, `parse`, math, combinatorics, cycles, `memoize`, `use Adv.Kit` |
| [`lib/adv/grid2d.ex`](lib/adv/grid2d.ex) | `Adv.Grid2D` over `:adv_grid2d` (the kit grid; `show/4`) |
| `lib/adv/point.ex`, `dir.ex`, `counter.ex`, `interval.ex`, `interval_set.ex`, `union_find.ex` | `Adv.Point`, `Adv.Dir`, `Adv.Counter`, `Adv.Interval`, `Adv.IntervalSet`, `Adv.UnionFind` over the host modules of the same names |
| [`lib/adv/search.ex`](lib/adv/search.ex) | `Adv.Search` over `:adv_search` (keyword options, `nil` results) |
| [`conformance.exs`](conformance.exs) | the kit conformance runner (compiles `sdk/erlang/src` and `lib/` in memory, then runs `sdk/spec/kit/*.json` through the Elixir facade) |
| [`build.exs`](build.exs) | the build step: host build, then the incremental, atomic Elixir compile |
| [`probe/main.exs.tmpl`](probe/main.exs.tmpl) | the protocol probe ([`sdk/spec/PROBE.md`](../spec/PROBE.md)) |
| [`../../templates/elixir`](../../templates/elixir) | `adv.toml.tmpl`, `main.exs.tmpl` |
| [`../../lib/elixir`](../../lib/elixir) | the user's library (`User.lcm/1`) |
| [`../erlang/src/adv.erl`](../erlang/src/adv.erl) | the host: protocol, emitter, views, exit codes (not owned by this SDK) |

## Encoding and platform notes
- Output goes through the host, which writes pre-encoded UTF-8 bytes to a raw stdout, so it is
  UTF-8 regardless of the locale or the Windows console code page. Elixir strings are UTF-8
  binaries, so text needs no conversion in either direction.
- The input is the raw stdin binary (a UTF-8 BOM is dropped); CRLF is handled by `lines/1`.
- **Deep recursion** needs nothing: BEAM process stacks live on the heap (a 1,000,000-deep
  non-tail recursion works).
- **Windows:** `elixir` is `elixir.bat` there; adv resolves `command[0]` through `PATHEXT`, and
  `build.exs` finds `escript.exe` with `System.find_executable/1`. All paths use `/`, which
  Windows accepts. Developed on macOS arm64; not yet run on Windows.

## Testing
- `MISE_ENV=elixir mise exec -- cargo xtask lang-check elixir` (the probe, including the three grid view cases, and the template stub).
- `MISE_ENV=elixir mise exec -- cargo xtask sdk-test elixir`, or directly
  `elixir sdk/elixir/conformance.exs [-q]` from the repo root (needs no build;
  `ADV_CONFORMANCE_TRACE=1` prints stack traces). Every adapter calls the Elixir facade, so the
  kit is tested as users see it.
- Doctests (after a build, from the repo root):
  `elixir -pa .adv/erlang/lib/adv/ebin -pa .adv/elixir/sdk/ebin -pa .adv/elixir/user/ebin -e 'ExUnit.start(); defmodule T do use ExUnit.Case; doctest Adv.Input; doctest User; doctest Adv.Kit; doctest Adv.Point; doctest Adv.Dir; doctest Adv.Counter; doctest Adv.Interval; doctest Adv.IntervalSet; doctest Adv.UnionFind; doctest Adv.Search end'`
- Views: a scratch solution calling every constructor and op (`solutions/lang-dev/elixir/views/`,
  not committed) was run at verbosity 3 and 1; every message was checked by eye against the
  protocol guide, and at verbosity 1 nothing but values and the answer came out.
- By hand, from a scaffolded solution: `printf 'a\nb\n' | elixir -pa ... main.exs --format ndjson --verbosity 1`.

## Known limitations
- Kit: immutable API (`set` returns the grid, `union` returns `{merged?, uf}`); no `DefaultMap`;
  `Grid2D`/`UnionFind` are host records without `Enum`/`Inspect` support; point ordering via
  `Adv.Point`. The viz warning for an unknown view names the host function (`adv_grid2d:show/3`).
- T2-lite (the host's): verbosity 2 sends every patch, like 3; a title/prop change after a
  view has been patched waits for its next `snapshot/2`.
- View calls work only from the process running the part.
- Grid ops are not bounds-checked (the viewer ignores out-of-range cells).
- A throw or exit is described in Erlang notation (`throw: oops`).
- Each run starts a VM and compiles `main.exs` (~0.2 s overhead).
