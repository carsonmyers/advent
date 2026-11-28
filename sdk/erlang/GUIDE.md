# sdk/erlang — guide
**Language version:** Erlang/OTP 29.1 (developed and tested against OTP 29.1.3; also checked on
OTP 27.3.4). **Minimum: OTP 27**, for the stdlib `json` module. Toolchain: `mise.erlang.toml`
(`core:erlang`, precompiled).

**Purpose / where it fits:** this is the Erlang SDK for adv puzzle solutions (modules `adv` and
`adv_*`; standard library only). It speaks the solution protocol of
[`crates/adv-protocol/GUIDE.md`](../../crates/adv-protocol/GUIDE.md): it parses flags and env,
reads stdin, dispatches on the part and emits NDJSON. It is **tier 3, T2-lite**: protocol, logs,
values, progress, every view kind with frames and layout but no per-view mirrors (see "Views"),
and the full kit of [`sdk/spec/KIT.md`](../spec/KIT.md) (see "Kit"). It is also the **host** for the
other BEAM languages (Elixir, Gleam), which load the same compiled modules (see "Beam cache").

## Using it
A solution is an escript, `main.erl`:
```erlang
%% day 1
%%! -pa ../../../.adv/erlang/lib/adv/ebin ../../../.adv/erlang/lib/user/ebin
-module(main).
-export([main/1]).

main(Args) -> adv:run(Args, fun part1/2, fun part2/2).

part1(Input, Ctx) ->                         % Input: the puzzle input, a UTF-8 binary
    Lines = adv:lines(Input),                % [binary()]
    adv:log(Ctx, "~b lines", [length(Lines)]),
    adv:value(Ctx, first, hd(Lines)),
    lists:sum([binary_to_integer(L) || L <- Lines]).

part2(_Input, _Ctx) ->
    adv:not_implemented().
```
By hand, from the solution directory: `escript main.erl --part 2 < input.txt` prints only the
answer (`--year`/`--day` default to 0). adv runs
`escript main.erl --event aoc --year 2025 --day 3 --part 1 --verbosity 2 --format ndjson --input sample`
after the `[build]` step `escript <sdk_rel>/sdk/erlang/build.escript`.

### API (module `adv`)
| function | |
|---|---|
| `run(Args, Part1)`, `run(Args, Part1, Part2)`, `run(Args, Part1, Part2, Opts)` | parse `Args` (strings or binaries) + `ADV_*` env, read stdin, call the part, emit, `halt/1` with the exit code. A part is `fun((Input, Ctx) -> Result)`, a `fun/1` of the input, or `undefined` (not implemented). `Opts`: `#{sdk => <<"elixir/0.1.0">>}` sets the name sent in `hello` (for guests). |
| `run_with(Inv, Input, Part1, Part2, Opts)` | the testable core: no argv/stdin/halt; returns the exit code |
| `log(Ctx, Msg)`, `log(Ctx, Fmt, Args)` | info log. `Msg`: binary, string or any term (`~0tp`). `Fmt`/`Args` as `io_lib:format` (use `~ts` for UTF-8 binaries) |
| `trace/2,3`, `debug/2,3`, `info/2,3`, `warn/2,3`, `error/2,3` | logs at that level |
| `value(Ctx, Name, Value)` | watched value. `Value`: numbers, binaries (strings), `true`/`false`, `null`/`undefined`/`nil` (all JSON `null`), other atoms (as strings), lists, maps. Tuples/pids are sent as their `~p` text. A charlist is a list of integers: use binaries for text |
| `progress(Ctx, Done)`, `progress(Ctx, Done, Total)`, `progress(Ctx, Done, Total, Label)` | progress bar (throttled to one per 20 ms; `Done >= Total` always goes out) |
| `send(Ctx, Map)` | raw protocol message (ndjson only, ungated) |
| `verbosity(Ctx)`, `part(Ctx)`, `is_sample(Ctx)`, `invocation(Ctx)` | the invocation |
| `lines(Input)` | the kit's `lines`: split on `\n`, strip one trailing `\r`, drop trailing empty lines |
| `not_implemented()`, `not_implemented(Detail)` | end the part with "not implemented" (exit 3) |
| `sdk_name()`, `version()` | `<<"erlang/0.1.0">>`, `<<"0.1.0">>` |

**Results** become the answer text: binaries as they are, integers/floats/atoms in their usual
form, printable strings (charlists) as text, anything else as `~0tp`. Returning `ok`,
`undefined` or `nil` is reported as a missing result (exit 1): these are what a forgotten
return value usually is (`io:format/2` returns `ok`).

**Exit codes:** 0 ok; 1 the part raised an error, threw or exited (the message is
`part N raised <class>: <reason> (at main.erl:LINE)`, and the stack goes to stderr); 2 bad flag
values or an unknown part; 3 not implemented (`adv:not_implemented()`,
`erlang:error(not_implemented)`, or `undefined` as the part). An Elixir exception struct is
described with its module's `message/1` (`RuntimeError: probe failure`), and when Elixir is
loaded the stderr stack trace uses `Exception.format/3` (Elixir notation).

**Verbosity:** 0 answer only; >= 1 logs, values and progress; >= 2 views, frames and layout
(ndjson only), with every patch (T2-lite: verbosity 2 and 3 send the same stream). In `plain`
format (manual runs) logs go to stderr at verbosity >= 1 (`--verbosity 1`), values, progress
and views are dropped, and stdout holds only the answer.

**Output buffering:** lines are buffered and written at most every 50 ms when a message
completes (or past 1 MiB), and always at the end (`answer`/`error`) or on `adv:flush(Ctx)`. The
buffer belongs to the process running the part. Logs, values and progress sent from **other
processes** are written directly, so they can appear up to 50 ms ahead of the part process's
buffered lines; view calls from other processes are ignored (do views from the part process).

## Views
```erlang
part1(Input, Ctx) ->
    G = adv:grid(Ctx, map, adv:lines(Input), <<"Map">>),       % view + snapshot, sent lazily
    G = adv_grid:palette(G, #{$# => <<"#666666">>, $O => good}),  % builders: free before output
    adv_grid:set(G, 1, 0, $@),                                  % ops: coalesced patch lines
    adv_grid:highlight(G, [{1, 0}], frontier),
    adv:frame(Ctx, <<"step 1">>),                               % timeline step
    R = adv:map(Ctx, regs, #{a => 0}, #{title => <<"Registers">>}),
    adv:layout(Ctx, adv_layout:row([G, R], [3, 1])),
    ...
```
Below verbosity 2 (or in `plain` format) every constructor returns `adv_null_view` and every
view function accepts it and does nothing, so call them unconditionally. Use `adv:viz(Ctx)` only
to skip expensive preparation.

**T2-lite.** The SDK keeps no mirror (shadow) of each view's state, so at verbosity 2 it sends
every patch, exactly as at verbosity 3 (adv replays patch streams correctly at every
verbosity); there is no "snapshot per frame" compression. One consequence: changing a view's
title or props after it has received patches cannot re-send its current state, so the change is
kept and goes out with the view's next explicit `snapshot` (before any patch, a change
re-declares the view with its last snapshot, which is exact).

### Guest-facing view API (also what Elixir calls directly)
Handles are terms: `{adv_view, Kind, Id}` (`Kind` an atom, or a binary for custom kinds; `Id` a
binary) or `adv_null_view`. **Builders return the handle** (so they chain, and pipe in Elixir:
`ctx |> :adv.grid("m", rows, "Map") |> :adv_grid.palette(%{"#" => "#666"})`); **ops return
`ok`**. Every function takes the handle first.

Argument conventions (chosen so Elixir values work unchanged):
- **Text** (ids, titles, labels, styles, keys, code lines): binary (Elixir string), charlist,
  atom (`frontier`, `:frontier`) or number. Styles: `current`, `frontier`, `visited`, `path`,
  `good`, `bad`, `dim` or `<<"#rrggbb">>`.
- **"None"**: `undefined`, `nil` or `null` (removes a pointer, omits an optional field).
- **Points**: `{X, Y}` or `[X, Y]`; edges `{From, To}` or `[From, To]`.
- **JSON values** (array items, map values, custom data/ops): numbers, binaries, booleans,
  `null`, atoms (as strings), lists, maps. A charlist is a list of integers: use binaries.
- **Maps with fields** (tree nodes, graph nodes/edges, constructor opts): atom or binary keys.
- **Constructor `Opts`**: a title (text), or a map `#{title => .., props => #{..}}` plus `pc`
  (code) / `base` (memory).

| module | functions (`V` = handle) |
|---|---|
| `adv` | `grid/2,3,4 (Ctx, Id, Rows, Opts)`, `array/2,3,4 (Items)`, `map/2,3,4 (Entries)`, `tree/2,3,4 (Nodes)`, `graph/2,3,4 ({Nodes, Edges})`, `code/2,3,4 (Lines)`, `memory/2,3,4 (Cells)`, `series/2,3,4 (#{Name => [Num]})`, `text/2,3,4 (Text)`, `custom/3,4,5 (Ctx, Kind, Id, Data, Opts)`; `frame/1,2` (label: text or `fun/0`), `layout/2`, `flush/1`, `viz/1`, `viz_patches/1`, `find_view/2` |
| `adv_view` (every kind) | `title/2`, `prop/3`, `clear_highlight/1,2`, `clear_highlights/1`, `id/1`, `kind/1`, `enabled/1`, `find/2`; each kind module re-exports `title/2` and `prop/3` (and the `clear_highlight*` functions if it has highlights) |
| `adv_grid` | `palette(V, #{Cell => Style})`, `cell_width/2`, `rulers/1,2`; `set(V, X, Y, C)`, `set(V, {X,Y}, C)`, `set_many(V, [{X,Y,C} \| {{X,Y},C}])`, `fill/2`, `resize(V, W, H [, Fill])`, `highlight(V, Points, Style)`, `marker(V, X, Y, Label [, Style])`, `marker(V, {X,Y}, Label [, Style])`, `clear_markers/1`, `snapshot(V, Rows)` |
| `adv_array` | `set(V, I, X)`, `push/2`, `pop/1`, `insert/3`, `remove/2`, `swap/3`, `pointer(V, Name, I \| nil)`, `highlight(V, Indices, Style)`, `snapshot(V, Items)` |
| `adv_map` | `sorted/1,2`; `set(V, K, X)`, `delete/2`, `clear/1`, `update(V, Entries)`, `highlight(V, Keys, Style)`, `snapshot(V, Entries)` |
| `adv_tree` | `add_node(V, Id [, Label [, Parent]])`, `set_label/3`, `remove/2` (subtree), `highlight(V, Ids, Style)`, `snapshot(V, Nodes)` |
| `adv_graph` | `directed/1,2`; `add_node(V, Id [, Label])`, `add_node(V, Id, Label, X, Y)`, `add_edge(V, From, To [, Label])`, `remove_node/2`, `remove_edge/3`, `set_label/3`, `highlight(V, Nodes, Edges, Style)`, `highlight_nodes/3`, `highlight_edges/3`, `snapshot(V, {Nodes, Edges})`, `snapshot/3` |
| `adv_code` | `pc/2`, `edit_line/3`, `insert_line/3`, `delete_line/2`, `annotate(V, Line, Text)` (empty removes), `highlight(V, Lines, Style)`, `snapshot(V, Lines [, Pc])` |
| `adv_memory` | `radix/2`, `width/2`; `set(V, Addr, Int)`, `pointer(V, Name, Addr \| nil)`, `highlight(V, Addrs, Style)`, `snapshot(V, Cells [, Base])` |
| `adv_series` | `push(V, Name, Num)`, `clear/1` (all), `clear(V, Name)`, `clear_all/1`, `snapshot(V, Series)` |
| `adv_text` | `set/2`, `append/2`, `snapshot/2` |
| `adv_custom` | `op(V, OpMap)`, `patch/2` (same), `snapshot(V, Data)` |
| `adv_layout` | `row(Children [, Weights])` = `hsplit` (side by side), `column(...)` = `vsplit` (stacked), `view/1`, `node/1`; a child is a handle, an id or a node |

Shapes: grid `Rows` is a binary with newlines or a list of rows, a row being a binary or charlist
(one cell per character) or a list of cells; rows are padded with spaces. A grid **cell value**
is a binary/charlist, or an integer: >= 32 and printable means that character (`$@`, a byte from
`binary:at/2`, Elixir `?@`), smaller integers their digits (`0`..`9`). Map `Entries`: a map or
`[{K, V}]`. Tree nodes: `#{id, label, parent}` or `{Id, Label [, Parent]}`. Graph nodes: an id,
`{Id, Label}`, `{Id, Label, X, Y}` or a map; edges `{From, To [, Label]}` or a map.

## Kit
```erlang
part1(Input, Ctx) ->
    G0 = adv_kit:grid(Input),                                  % cells are <<"#">>-style binaries
    G = adv_grid2d:show(G0, Ctx, map, <<"Maze">>),             % view + snapshot (verbosity >= 2)
    Start = adv_grid2d:find(G, <<"S">>),
    Goal = adv_grid2d:find(G, <<"E">>),
    Open = fun(P) -> [Q || Q <- adv_grid2d:neighbors4(G, P), adv_grid2d:get(G, Q) =/= <<"#">>] end,
    #{cost := Steps} = adv_search:bfs(Start, Open, Goal, #{viz => {Ctx, map}}),
    Steps.
```
The kit is functional: data structures are immutable values, and every function that "changes"
one returns the new value. Modules (all `adv_*`, distinct from the view modules: the Grid is
**`adv_grid2d`** because `adv_grid` is the grid *view*):

| module | KIT.md | functions |
|---|---|---|
| `adv_kit` | §1, §3 math | `lines/1`, `blocks/1` (= `sections/1`), `words/1`, `chars/1`, `ints/1`, `uints/1`, `floats/1`, `int_rows/1`, `grid/1`, `digit_grid/1`, `parse(Pattern, S)`, `parse_lines(Pattern, Text)`, `pattern/1` (precompile); `gcd/2`, `lcm/1` (list), `lcm/2`, `crt(Residues, Moduli)`, `shoelace/1`, `lattice_points/1`, `combinations(Items, K)`, `permutations/1`, `binary_search(Lo, Hi, Pred)`, `find_cycle(Start, Step)`, `nth_state(Start, Step, N)`, `memoize/1` |
| `adv_grid2d` | Grid, §4 | `new(W, H, Fill)`, `from_rows/1,2`, `from_text/1,2`, `from_map/2,3`; `width/1`, `height/1`, `size/1`, `get(G, P)`/`get(G, X, Y)` (`undefined` outside), `at/2,3` (raises), `get_wrap/2,3`, `in_bounds/2,3`, `set(G, P, V)`/`set(G, X, Y, V)`, `update/3,4`, `fill/2`; `find(G, V)`, `find_all/2`, `count/2` (`V` a value or a `fun/1` predicate), `neighbors4/2,3`, `neighbors8/2,3`, `positions/1`, `to_list/1`, `to_map/1`, `fold(G, F(P, V, Acc), Acc0)`, `rows/1`, `cols/1`, `row/2`, `col/2`, `transpose/1`, `rotate_cw/1`, `rotate_ccw/1`, `flip_h/1`, `flip_v/1`, `map(G, F)` (`F(V)` or `F(P, V)`), `to_string/1`; `show(G, Ctx, Id [, Opts])`, `view/1`, `unlink/1`, `is_grid/1` |
| `adv_point` | Point | `new/1,2`, `x/1`, `y/1`, `add/2`, `sub/2`, `mul/2`, `neg/1`, `manhattan/2`, `neighbors4/1`, `neighbors8/1`, `move(P, Dir [, N])`, `compare/2`, `le/2`, `sort/1` |
| `adv_dir` | Dir | `all/0`, `from_char/1`, `to_char/1`, `arrow/1`, `delta/1`, `turn_left/1`, `turn_right/1`, `reverse/1` |
| `adv_counter` | Counter | `new/0,1`, `add/2,3`, `get/2`, `most_common/1,2`, `total/1` |
| `adv_interval` | Interval | `new/1,2`, `len/1`, `contains/2`, `intersect/2`, `overlaps/2`, `merge/1` |
| `adv_interval_set` | IntervalSet | `new/0,1`, `add/2,3`, `remove/2,3`, `contains/2`, `total/1`, `intervals/1` |
| `adv_union_find` | UnionFind | `new(N \| Elems)`, `find/2`, `union(UF, A, B) -> {Merged, UF}`, `join/3` (just the UF), `same/3`, `size/2`, `groups/1`, `group_sizes/1`, `members/1` |
| `adv_search` | §3, §4 | `bfs(Start, Nbrs [, Goal [, Opts]])`, `dijkstra(Start, Nbrs [, Goal [, Opts]])`, `astar(Start, Nbrs, H, Goal [, Opts])`, `dfs(Start, Nbrs)`, `flood_fill(Grid, Start [, Opts])`, `regions/1`, `topo_sort(Nodes, Edges)`, `path_to(Result, Node)` |

**Shapes (chosen for Erlang and for the Elixir `Adv.Kit` wrapper):**
- **Data first.** The grid, counter, set, union-find, start node or text is always the first
  argument, so Elixir pipes work (`input |> :adv_kit.grid() |> :adv_grid2d.find("S")`).
- **Text** in: binaries or charlists; text out: binaries. `chars`, grid cells and `parse` strings
  are binaries (`<<"#">>`, Elixir `"#"`).
- **Points** `{X, Y}` tuples (input also `[X, Y]`); **intervals** `{Lo, Hi}` (input also
  `[Lo, Hi]`); **directions** the atoms `n | e | s | w` (anything `from_char/1` accepts is also
  accepted: `$^`, `<<"R">>`, `"w"`...). Erlang's term order compares `{X, Y}` by `X` first, so
  use `adv_point:sort/1` / `le/2` for the kit's row-major order.
- **"No result"** is `undefined` (`get` outside, `find` miss, `parse` mismatch, `crt` with no
  solution, `astar`/`topo_sort` failure, `goal`/`path`/`cost` of a search without a goal).
  Inputs treat `undefined` and Elixir's `nil` alike (`Goal = nil`, `viz => nil`), and both
  encode as JSON `null` in values.
- **Counter** is a plain map `#{Key => Count}`; **IntervalSet** is a plain sorted list of
  `{Lo, Hi}`; **Grid** and **UnionFind** are opaque records (use the functions).
  `most_common/1` returns `[{Key, Count}]`.
- `parse`: unnamed placeholders give a list, named ones a map with **atom** keys
  (`#{name := N, speed := S} = adv_kit:parse(<<"{name:w} can fly {speed:d} km/s">>, L)`); a
  pattern is compiled once per process (cached in the process dictionary).
- **Search results** (`bfs`, `dijkstra`): `#{dist, prev, goal, path, cost, start}`; `path` runs
  start..goal. `astar`: `#{cost, path}` or `undefined`. `Nbrs` returns `[Node]` (bfs/dfs) or
  `[{Node, Cost}]` (dijkstra/astar). `Goal` is a node, a `fun/1` predicate, or `undefined`/`nil`.
- `memoize(fun(Self, Arg) -> ... Self(Sub) ... end)` returns a memoized `fun/1` (a `fun/1` also
  works when it needn't recurse); use a tuple for several arguments. The cache is in the calling
  process's dictionary and lasts until the process ends.
- `DefaultMap` (KIT.md: "where the language lacks one") is not provided: use
  `maps:get(K, M, Default)` and `maps:update_with(K, Fun, Init, M)`.

**Instrumentation (§4).** `G1 = adv_grid2d:show(G, Ctx, Id [, Opts])` declares a grid view with
`G`'s cells (as text: binaries as they are, integers in decimal) and returns `G` linked to it;
`Opts` is a title or `#{title, props, palette => #{Cell => Style}}`. `set`/`fill` on a linked
grid (and on grids derived from it by `set`/`fill`/`update`) also send a patch op; shape changes
(`transpose`, `map`, ...) return unlinked grids. Below verbosity 2 `show` links nothing, so
`set` costs one comparison. T2-lite: verbosity 2 gets every patch, like 3, rather than a
snapshot per frame. Searches take `#{viz => {Ctx, ViewId}}` or `{Ctx, ViewId, Every}` (or
`every => N`): `bfs`/`flood_fill` draw `frontier`/`visited` per layer and `dijkstra`/`astar`
per pop, a `frame` every `Every` layers/pops, and finally the `path` (frame `"path"`, or
`"done"`). `ViewId` may be an id, a view handle or a shown `adv_grid2d`. A node is drawn if it
is `{X, Y}`/`[X, Y]` or a tuple whose first element is `{X, Y}` (e.g. `{Pos, Dir}`). An unknown
view logs a warning and draws nothing.

## Import wiring, and why
Erlang has no source-level imports: a call `adv:run(...)` loads module `adv` from the **code
path** at run time. So the SDK only has to be compiled to `.beam` files somewhere and that
directory put on the code path.

1. **`[build]`** runs `escript <sdk_rel>/sdk/erlang/build.escript` (with `lock = "erlang"`). It
   compiles `sdk/erlang/src/*.erl` and the user's `lib/erlang/*.erl` into the shared beam cache
   (below), incrementally by mtime, writing each `.beam` to a temp file and renaming it into
   place. It finds the repo from its own location, so it needs no env.
2. **`[run]`** runs `escript main.erl`. escript compiles `main.erl` in memory on each run (fast;
   no output in the solution dir), and its second line, `%%! -pa <dirs>`, passes `-pa` to the
   emulator. The dirs are relative (`{{sdk_rel}}/.adv/erlang/lib/...`), resolved against the
   working directory, which is the solution directory both under adv and in the documented
   manual command. No OS path-list separator is involved (each `-pa` arg is its own dir), so it
   works the same on Windows.

Why escript and not an `erlc`-compiled `main` module: no per-solution build output to cache or
exclude from `[watch]`, and `escript main.erl` is the shortest manual command. Why a build step
for the SDK: compiling the SDK on every run would add its compile time to every run; the cache is built once and shared.

Caveat: `-pa` silently drops directories that don't exist at startup, so a manual run before
the first build fails with `undefined function adv:run/3`. Run the build command once (the
manifest's comment shows it).

## Beam cache (also used by the Elixir and Gleam guests)
```
<root>/.adv/erlang/lib/                 an OTP lib dir: ERL_LIBS=<root>/.adv/erlang/lib finds both apps
  OTP_RELEASE                           the OTP release the beams were built with (a change rebuilds all)
  adv/ebin/adv.beam                     public API (run, log, value, progress, lines, ...)
  adv/ebin/adv_invocation.beam          flag/env parsing
  adv/ebin/adv_emit.beam                JSON encoding, gating, writing
  user/ebin/<module>.beam               every lib/erlang/*.erl (user_lib, ...); stale beams pruned
```
`<root>` is the repo (or installed `ADV_ROOT`): the directory two levels above
`build.escript`. All SDK modules are named `adv` or `adv_*` (views: `adv_view`, `adv_grid`, ...,
`adv_layout`; kit: `adv_kit`, `adv_grid2d`, `adv_point`, `adv_dir`, `adv_counter`,
`adv_interval`, `adv_interval_set`, `adv_union_find`, `adv_search`), all in `adv/ebin`.

A guest loads the SDK with `-pa <root>/.adv/erlang/lib/adv/ebin` (e.g.
`elixir -pa ../../../.adv/erlang/lib/adv/ebin main.exs`, or `ERL_LIBS`), runs
`escript <root>/sdk/erlang/build.escript` as its own `[build]` step with `lock = "erlang"` (it
also builds `lib/erlang`, which is harmless), and calls
`:adv.run(System.argv(), &part1/2, &part2/2, %{sdk: "elixir/0.1.0"})`. Elixir strings are
binaries, so logs, values and answers need no conversion; `nil` counts as a missing result.

## Module map
| file | key items |
|---|---|
| [`src/adv.erl`](src/adv.erl) | `run/2,3,4`, `run_with/5`, logging, `value`, `progress`, `send`, invocation accessors, `lines`, `not_implemented`, error description (incl. Elixir exceptions), stdin reading |
| [`src/adv_invocation.erl`](src/adv_invocation.erl) | `parse/1,2` (a port of `invocation.rs`: flags beat env, `=` syntax, last wins, unknown ignored, `u32`/`u8` ranges), `default/0`, `to_args/1` |
| [`src/adv_emit.erl`](src/adv_emit.erl) | `encode/1` (OTP `json` with a fallback for tuples/pids, invalid UTF-8 read as Latin-1), `to_text/1`, stream setup, the 50 ms output buffer, the messages (`hello`, `log`, `progress` + throttle, `value`, `frame`, `layout`, `answer`, `error`), and the view core: lazy declaration, patch coalescing (1024 ops per line), `declare`/`op`/`op_json`/`replace`/`set_meta` |
| [`src/adv_view.erl`](src/adv_view.erl) | handles, `new/5`, `title`/`prop`/`clear_highlight`, `find/2`, argument helpers (`text`, `point`, `is_none`, ...) |
| `src/adv_grid.erl`, `adv_array`, `adv_map`, `adv_tree`, `adv_graph`, `adv_code`, `adv_memory`, `adv_series`, `adv_text`, `adv_custom` | one module per view kind: constructor `new`, builders, one function per op of `views.rs` (grid `set` has a pre-encoded fast path) |
| [`src/adv_layout.erl`](src/adv_layout.erl) | layout nodes: `row`/`column`/`hsplit`/`vsplit`/`view` |
| [`src/adv_kit.erl`](src/adv_kit.erl) | kit: input shaping, `parse`, math, combinatorics, `binary_search`, cycles, `memoize` |
| [`src/adv_grid2d.erl`](src/adv_grid2d.erl) | kit `Grid` (tuple of row tuples) with `show` (§4) |
| `src/adv_point.erl`, `adv_dir`, `adv_counter`, `adv_interval`, `adv_interval_set`, `adv_union_find` | kit geometry and collections |
| [`src/adv_search.erl`](src/adv_search.erl) | kit searches and their `viz` instrumentation |
| [`conformance.escript`](conformance.escript) | the kit conformance runner (compiles `src/` in memory; adapters of `sdk/spec/GUIDE.md`) |
| [`build.escript`](build.escript) | the incremental, atomic compiler for the beam cache |
| [`probe/main.erl.tmpl`](probe/main.erl.tmpl) | the protocol probe ([`sdk/spec/PROBE.md`](../spec/PROBE.md)) |
| [`../../templates/erlang`](../../templates/erlang) | `adv.toml.tmpl`, `main.erl.tmpl` |
| [`../../lib/erlang`](../../lib/erlang) | the user's library (`user_lib:chunks/2`) |

## Encoding and platform notes
- stdin and stdout are switched to raw bytes (`io:setopts(standard_io, [binary, {encoding,
  latin1}])`, likewise stderr), and everything written is pre-encoded UTF-8. So output is UTF-8
  regardless of the locale or Windows console code page, and nothing is double-encoded.
- The input is passed as the raw binary (a UTF-8 BOM is dropped). CRLF is handled by `lines`.
- Erlang writes `\n` as is on Windows (no text-mode translation).
- **Deep recursion** needs nothing: Erlang process stacks live on the heap and grow until memory
  runs out, so the "big-stack thread" of other SDKs has no equivalent here.
- In source files, binary literals with non-ASCII text need `/utf8`: `<<"é"/utf8>>`.

## Testing
- `MISE_ENV=erlang mise exec -- cargo xtask lang-check erlang` (the probe, including the grid
  view cases, and the template stub).
- `MISE_ENV=erlang mise exec -- cargo xtask sdk-test erlang`, i.e.
  `escript sdk/erlang/conformance.escript [-q]` from the repo root (`ADV_SPEC_DIR` overrides the
  case dir, `ADV_CONFORMANCE_TRACE=1` prints stacks).
- By hand: `escript sdk/erlang/build.escript`, then from a scaffolded solution
  `printf 'a\nb\n' | escript main.erl --format ndjson --verbosity 2`.
- Views were checked against the Python SDK: a scenario calling every kind and op (and 2500 ops
  on one grid, split into 1024-op patch lines) produced the same messages, parsed as JSON, as the
  equivalent Python solution at verbosity 3. `adv:run_with/5` takes `#{out => Device}` (e.g. a
  `file:open(<<>>, [ram, read, write, binary])` device) to capture output in tests.

## Known limitations
- T2-lite: no per-view mirrors, so verbosity 2 sends every patch (like 3), and a title/props
  change after a view has been patched waits for its next `snapshot` (see "Views").
- Kit deviations from KIT.md: structures are immutable (`set` returns the new grid,
  `union` returns `{Merged, UF}`); no `DefaultMap` (maps with defaults cover it); `UnionFind`
  has no path compression (union by size, so `find` is O(log n) and pure); Point ordering is
  via `adv_point:sort/le/compare`, not Erlang's term order; the Grid's §4 "snapshot per frame
  at verbosity 2" is replaced by T2-lite's every-patch stream.
- `memoize` caches live in the process dictionary until the process ends (no eviction).
- State is per process (process dictionary): view calls work only from the process running the
  part; logs/values/progress from other processes bypass the 50 ms buffer (they may appear up to
  50 ms early) and are throttled separately.
- Grid ops are not bounds-checked by the SDK (the viewer ignores out-of-range cells).
- `io_lib:format` with `~s` on a UTF-8 binary garbles non-ASCII text; use `~ts`.
