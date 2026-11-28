# sdk/erlang — guide
**Language version:** Erlang/OTP 29.1 (developed and tested against OTP 29.1.3; also checked on
OTP 27.3.4). **Minimum: OTP 27**, for the stdlib `json` module. Toolchain: `mise.erlang.toml`
(`core:erlang`, precompiled).

**Purpose / where it fits:** this is the Erlang SDK for adv puzzle solutions (modules `adv` and
`adv_*`; standard library only). It speaks the solution protocol of
[`crates/adv-protocol/GUIDE.md`](../../crates/adv-protocol/GUIDE.md): it parses flags and env,
reads stdin, dispatches on the part and emits NDJSON. It is **tier 2, T2-lite**: protocol, logs,
values, progress, `lines`, and every view kind with frames and layout, but no per-view mirrors
(see "Views"). The kit (T3) comes later. It is also the **host** for the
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
| `value(Ctx, Name, Value)` | watched value. `Value`: numbers, binaries (strings), `true`/`false`/`null`, atoms, lists, maps. Tuples/pids are sent as their `~p` text. A charlist is a list of integers: use binaries for text |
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
`adv_layout`); the kit will keep that prefix and land in `adv/ebin`.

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
- By hand: `escript sdk/erlang/build.escript`, then from a scaffolded solution
  `printf 'a\nb\n' | escript main.erl --format ndjson --verbosity 2`.
- Views were checked against the Python SDK: a scenario calling every kind and op (and 2500 ops
  on one grid, split into 1024-op patch lines) produced the same messages, parsed as JSON, as the
  equivalent Python solution at verbosity 3. `adv:run_with/5` takes `#{out => Device}` (e.g. a
  `file:open(<<>>, [ram, read, write, binary])` device) to capture output in tests.

## Known limitations
- T2-lite: no per-view mirrors, so verbosity 2 sends every patch (like 3), and a title/props
  change after a view has been patched waits for its next `snapshot` (see "Views").
- No kit yet (T3).
- State is per process (process dictionary): view calls work only from the process running the
  part; logs/values/progress from other processes bypass the 50 ms buffer (they may appear up to
  50 ms early) and are throttled separately.
- Grid ops are not bounds-checked by the SDK (the viewer ignores out-of-range cells).
- `io_lib:format` with `~s` on a UTF-8 binary garbles non-ASCII text; use `~ts`.
