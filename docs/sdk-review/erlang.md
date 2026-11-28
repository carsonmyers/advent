# Erlang + Elixir SDK review
Toolchain: Erlang/OTP 29.1.3, Elixir 1.20.5-otp-29. Reviewed: 2026-11-28.
Measurements: Apple M1 Pro (darwin/arm64), `timer:tc`, median of 5–51 runs after one warm-up.
Scripts (gitignored): `solutions/lang-dev/erlang-review/bench.erl`, `bench2.erl`, `bench.exs`,
`sigil.exs`, `defmemo.exs`, `shapes.erl`, `shapes.exs`.

The two SDKs are reviewed together because they are one kit. Elixir (`sdk/elixir`) is a facade
over the Erlang host's modules (`:adv_kit`, `:adv_grid2d`, ...). Mostly it uses `defdelegate`
and turns `undefined` into `nil`.

## Summary
- **Biggest win:** the host was designed functional-first, and it shows. Structures are
  immutable values, the Counter is a plain map, the IntervalSet is a plain sorted list, and
  `union` returns `{Merged, UF}` in the stdlib's `{Result, NewState}` shape. The data is always
  the first argument, so Elixir (and later Gleam) pipes work. It reads like Erlang written for
  the BEAM, not like a port of the Python kit. The one-line solutions below show it.
- **Biggest gaps:** no strict parse (Erlang's lax generators and Elixir's `for` silently drop
  non-matching lines). Elixir gets raw `ErlangError`s and two `ints` that disagree. The grid and
  union-find are Erlang records, so Elixir can't give them `Enumerable`, `Inspect` or `Access`.
  Two implementation hot spots: `ints` is 8× slower than binary matching, and
  `adv_interval_set:add` is 37× slower than a linear insert.
- **Cross-language answer:** KIT.md's mutable shapes (Grid `set`, UnionFind `union`) translate
  cleanly to "return the new value" at a measured cost of 2–7× for union-find and none that
  matters for grids. The search callbacks aren't an imperative assumption at all: they are just
  higher-order functions. The imperative assumptions are smaller and hide elsewhere: §4's "the
  grid's own `set` patches the view" assumes the grid has one identity, and "natural order"
  assumes points compare row-major.

## The first ten lines (today)
All eight were run (`shapes.erl`, `shapes.exs`), and each gives the expected answer.

**Erlang**
```erlang
%% 1. numbers per line ("x=-1, y=7")
part1(Input, _) -> lists:sum([abs(X) + abs(Y) || [X, Y] <:- adv_kit:int_rows(Input)]).

%% 2. a pattern per line, destructured into named locals
part1(Input, _) ->
    [N * 100 + A * 10 + B
     || #{n := N, from := A, to := B}
            <:- adv_kit:parse_lines("move {n:d} from {from:d} to {to:d}", Input)].

%% 3. char grid, start cell, BFS to a goal
part1(Input, _) ->
    G = adv_kit:grid(Input),
    Open = fun(P) -> [Q || Q <- adv_grid2d:neighbors4(G, P), adv_grid2d:get(G, Q) =/= <<"#">>] end,
    #{cost := Steps} = adv_search:bfs(adv_grid2d:find(G, <<"S">>), Open, adv_grid2d:find(G, <<"E">>)),
    Steps.

%% 4. blank-line blocks, each parsed differently
part1(Input, _) ->
    [Rules, Updates] = adv_kit:blocks(Input),
    Before = sets:from_list([{A, B} || [A, B] <:- adv_kit:int_rows(Rules)]),
    Ok = fun(U) -> not lists:any(fun({A, B}) -> sets:is_element({B, A}, Before) end, pairs(U)) end,
    lists:sum([lists:nth(length(U) div 2 + 1, U) || U <- adv_kit:int_rows(Updates), Ok(U)]).
```
**Elixir** (`use Adv.Kit`)
```elixir
def part1(input, _), do: input |> int_rows() |> Enum.map(fn [x, y] -> abs(x) + abs(y) end) |> Enum.sum()

def part1(input, _) do
  for line <- lines(input) do
    %{n: n, from: a, to: b} = parse(line, "move {n:d} from {from:d} to {to:d}")
    n * 100 + a * 10 + b
  end
end

def part1(input, _) do
  g = grid(input)
  open = fn p -> g |> Grid2D.neighbors4(p) |> Enum.reject(&(Grid2D.get(g, &1) == "#")) end
  Search.bfs(Grid2D.find(g, "S"), open, Grid2D.find(g, "E")).cost
end

def part1(input, _) do
  [rules, updates] = blocks(input)
  before = rules |> int_rows() |> MapSet.new(fn [a, b] -> {a, b} end)
  ok? = fn u -> combinations(u, 2) |> Enum.all?(fn [a, b] -> {b, a} not in before end) end
  for u <- int_rows(updates), ok?.(u), reduce: 0, do: (acc -> acc + Enum.at(u, div(length(u), 2)))
end
```
What's left over:
- **Destructuring (2) is solved by the languages.** List and map patterns bind any number of
  captures in one statement, by index (`[N, A, B]`) or by name (`#{n := N}`). The kit needs no
  `Int2`/`Int3` and no parallel accessor families. That's the right call, and nothing should be
  added.
- **The strictness trap is in the language, not the kit.** Erlang `<-` and Elixir `for`
  generators *filter* on a pattern mismatch. So `[X, Y] <- int_rows(...)` silently drops a line
  with three numbers, and `[N, A, B] <- parse_lines(...)` silently drops every `undefined`. The
  `<:-` above is OTP 28's strict generator, which raises `{badmatch, undefined}` instead. The
  GUIDE and template never mention it, and the documented minimum is OTP 27, which doesn't have
  it. Elixir's `Enum.map(fn [x, y] -> ... end)` is strict (`FunctionClauseError`), but neither
  form reports *which* line failed (finding 1).
- **Grid cells are `<<"#">>`, not `$#`.** This is the one place that reads unidiomatic in Erlang
  (finding 9 explains why it should stay).
- **Shape 4:** a function named `blocks/1` in the user's module fails to compile under
  `use Adv.Kit` ("imported Adv.Kit.blocks/1 conflicts with local function"). The same goes for
  `lines/1`, `grid/1`, `words/1` and `chars/1`, which are common helper names (finding 6).

## Findings

### 1. Strict parse with the line number  [spec + idiom] · S
Today: `parse_lines` returns `undefined`/`nil` for a non-matching line. A lax generator drops it,
and a strict one or `Enum.map` raises with no line number or text:
`%FunctionClauseError{...}` or `{badmatch, undefined}`.
Proposed: KIT.md `parse_all` (as in the Go review), with the idiomatic names:
```erlang
adv_kit:parse_all("move {:d} from {:d} to {:d}", Input)
%% error: {no_match, #{line => 2, text => <<"move x">>, pattern => <<"move {:d} ...">>}}
```
```elixir
parse!(line, "move {:d} from {:d} to {:d}")      # Elixir bang convention, like Map.fetch!/2
parse_lines!(input, "move {n:d} from {a:d} to {b:d}")
# ** (ArgumentError) line 2 does not match "move {n:d} from {a:d} to {b:d}": "move x"
```
Why: in Erlang the strict generator is the assertion, but its error lacks the context. Elixir's
`!` suffix is exactly the strict variant the rubric asks for. Keep `parse`/`parse_lines`
returning `nil`: it chains well (`parse(l, p1) || parse(l, p2)`, `cond do m = parse(...) -> ...`).
Cost: none on the success path (it's the same regex run). A prototype is in `sigil.exs`.

### 2. A compile-time parse sigil (Elixir)  [idiom] · S
Today: `parse(line, "move {:d} ...")` takes two strings. If you swap them
(`parse("move {:d}...", line)`, the KIT.md and host order) there is no error, just `nil`
(checked). A typo in a placeholder (`{n:q}`) only fails when the line is first parsed, and then
as an `ErlangError`.
Proposed: `~P"..."` validates the pattern at compile time and produces an `%Adv.Pattern{}`.
`parse`/`parse!`/`parse_lines!` accept it **in either argument position**, so the order question
goes away:
```elixir
for %{n: n, from: a, to: b} <- parse_lines!(input, ~P"move {n:d} from {from:d} to {to:d}"), do: ...
~P"{:d}-{:d}" |> parse(line)      # also fine
~P"{n:q}"                          # ** (CompileError) bad ~P pattern "{n:q}": unknown_type "q"
```
Why: compile-time errors, distinct types for the pattern and the text, and the named-capture
atoms are created at compile time. The prototype (`sigil.exs`, about 30 lines) works on 1.20.5.
The struct only carries the source, because the host already caches the compiled regex per
process. (A compiled `re` pattern can't be stored as a module literal on OTP 28+.) Name: `~p` is
Phoenix's verified-routes sigil, which many Elixir users know, so use uppercase `~P` (no
interpolation, which is right for patterns). Rejected: a macro that binds `n`, `a`, `b` straight
into the caller's scope. It's unhygienic, and the map pattern is already one line.
Divergence: Elixir only. The pattern syntax and semantics stay KIT.md's.
Cost: zero at run time (same host call).

### 3. Elixir: raise Elixir exceptions; `at` → `fetch!`  [fix] · S
Today: `Grid2D.at(g, {5, 5})` and `Grid2D.set(g, {5, 5}, "x")` raise
`%ErlangError{original: {:out_of_bounds, {5, 5}}}`, and a bad pattern raises
`%ErlangError{original: {:bad_pattern, ...}}`. Also, `at/2` raising contradicts `Enum.at/2`,
which returns `nil` when out of range.
Proposed: rename it to `fetch!/2` (raising `KeyError`/`ArgumentError`, with the point and the
grid size in the message) and add `fetch/2 -> {:ok, cell} | :error`, as `Map.fetch/2` does.
Pattern errors become `ArgumentError` ("bad parse pattern \"{a:d} {:d}\": mixes named and
unnamed placeholders"). Erlang keeps `at/2` and `error({out_of_bounds, ...})`, but the reason
should include `{W, H}`.
Why: Elixir users rescue and read `Exception.message/1`. `ErlangError` is a leak from the host.

### 4. Elixir: one `ints`, drop `Adv.Input`  [fix] · S
Today: `Adv.Input.ints("é-1 _-2")` is `[-1, -2]`, and `Adv.Kit.ints` gives `[1, -2]` (checked).
`Adv.Input` uses an ASCII lookbehind `(?<![A-Za-z0-9])`, while the host uses the Unicode
`(?<![^\W_])` with `ucp`. The GUIDE's "Using it" example imports `Adv.Input`, while the template
uses `use Adv.Kit`, and the two modules can't both be imported.
Proposed: delete `Adv.Input` (or make it a deprecated `defdelegate` to `Adv.Kit`). Then the GUIDE
example becomes `use Adv.Kit`.
Why: `Adv.Input` is left over from tier 1/2, from before the kit existed. Two definitions of a
conformance-pinned function in one SDK is exactly the semantic divergence item 12 forbids.

### 5. Grid2D and UnionFind as Elixir structs: `Enumerable`, `Inspect`, `Access`  [idiom] · M
Today: the host values are records, so in Elixir they are tagged tuples, and protocols can't
target them. `IO.inspect(g)` prints
`{:adv_grid2d, 2, 2, {{"a", "b"}, {"c", "d"}}, :undefined}`, and `Enum`/`for` don't work.
Proposed: the **host** stores the grid as a map with an Elixir struct key instead of a record:
```erlang
-define(G(W, H, Rows), #{'__struct__' => 'Elixir.Adv.Grid2D', w => W, h => H, rows => Rows, view => undefined}).
```
Erlang code keeps using the same functions, and the type is still `-opaque`. In Elixir the value
*is* a `%Adv.Grid2D{}`, so the facade module can implement:
```elixir
for {p, "#"} <- g, do: p                           # Enumerable: {point, cell}, row-major
Enum.count(g, &match?({_, "O"}, &1))
g[{x, y}]                                          # Access: nil outside, like get/2
g = put_in(g[{x, y}], "#")                         # Access get_and_update -> set (patches a shown grid)
for p <- points, into: Grid2D.new(w, h, "."), do: {p, "#"}   # Collectable
IO.inspect(g)  #=> #Adv.Grid2D<3x2
               #   #.#
               #   ...>
```
The BFS line from shape 3 becomes `Enum.reject(Grid2D.neighbors4(g, p), &(g[&1] == "#"))`. Do
the same for `adv_union_find` (`Inspect` showing the groups).
Why: Elixir solutions reach for `Enum`/`for` first. That's why most Elixir AoC code builds
`%{{x, y} => c}` maps by hand, which, measured, cost 8.6× to build (4.4 ms vs 0.51 ms for
141×141) and 3.5× per read compared with the kit grid. Protocols give the Elixir vocabulary
without that cost. A wrapper struct on the Elixir side was rejected: every facade call would
unwrap and rewrap, and a host value (for example, from `viz`) would no longer be the Elixir
value.
Cost (measured, `bench.erl`/`bench.exs`): a map-backed `get` costs 308 µs per 19,881 reads vs
285 µs for the record (+1.2 ns/read, +8%). Through `Enumerable`, `Enum.count` costs 630 µs vs
367 µs for `Grid2D.count/2` (+70%: protocol dispatch plus a `{p, c}` tuple per cell), so the
GUIDE keeps pointing at `count`/`find_all` for hot loops. The prototype is `ProtoGrid` in
`bench.exs`.
Divergence: none visible outside the BEAM. Gleam would see an opaque type either way.

### 6. `use Adv.Kit` imports every name  [idiom] · S
Today: `use Adv.Kit` imports `lines/1`, `grid/1`, `blocks/1`, `words/1`, `chars/1`, `ints/1`,
... A user's `def grid(input)` or `def blocks(input)` then fails to compile.
Proposed: `use Adv.Kit` keeps the aliases and imports only the input-shaping functions
(`only: [lines: 1, blocks: 1, ints: 1, int_rows: 1, parse: 2, parse!: 2, ...]`). The template says
"name your own helpers `parse_input/1`, not `lines/1`". The math (`gcd`, `lcm`, `crt`,
`memoize`) stays qualified (`Kit.crt`), and the GUIDE points at `Integer.gcd/2`.
Why: imported names that clash with the most common helper names cost a confusing compile error
on day 1.

### 7. Lazy BFS: an Erlang iterator and an Elixir `Stream`  [spec] · M
Today: `bfs` runs to the goal or explores everything. "How many cells are within 64 steps"
(AoC 2023 d21, 2022 d12 variants) needs a full search and then a filter over `dist`.
Proposed: the host gets an iterator in the `maps:next/1` style (an existing Erlang idiom), and
Elixir wraps it as a `Stream`:
```erlang
I0 = adv_search:bfs_iter(Start, Nbrs),
{Node, Dist, I1} = adv_search:next(I0)        % or none
```
```elixir
Search.bfs_stream(start, open) |> Stream.take_while(fn {_, d} -> d <= 64 end) |> Enum.count()
Search.bfs_stream(start, open) |> Enum.find(fn {p, _} -> Grid2D.get(g, p) == "E" end)
```
Why: in a functional language the natural search shape is a lazy sequence of `{node, dist}`, not
a goal callback plus a result map. It composes with `take_while`/`find`/`chunk_by(dist)` (layers)
for free. This isn't BEAM-specific: Python generators, Rust iterators, Go `iter.Seq` and C#
`IEnumerable` all express it, so it belongs in KIT.md as `bfs_iter(start, neighbors)`, yielding
`(node, dist)` in BFS order. Conformance would add a `bfs_order` adapter.
Cost (measured, 141×141 maze with 20% walls): the radius-64 count takes 0.64 ms through the
stream vs 11.9 ms through `Search.bfs(...).dist` (19×, because it stops early). Fully drained,
the iterator takes 7.9 ms vs 11.0 ms for `bfs/2`, because it keeps no `prev` and no `viz` checks.
The prototype is in `bench.erl`. `viz` on the stream isn't covered (open question 3).

### 8. Implementation: binary matching for `ints`, linear `IntervalSet.add`  [fix] · S
Today: `ints` runs a Unicode `re` with a lookbehind alternation, and `adv_interval_set:add/3`
calls `merge([{Lo, Hi} | S])`, which re-sorts the whole set on every add.
Proposed: scan `ints`/`uints` with binary pattern matching. It's a showcase of Erlang's
strength, about 15 lines:
```erlang
ints(<<$-, D, _/binary>> = B, false, Acc) when D >= $0, D =< $9 -> ...;   % sign only after non-alnum
ints(<<D, _/binary>> = B, _, Acc) when D >= $0, D =< $9 -> {N, R} = digits(B, 0), ...;
```
For a non-ASCII previous character, keep the kit's Unicode rule by asking `re` only about that
one character, which is rare. Insert into the sorted interval list in one pass.
Cost (measured): `int_rows` over 1,000 lines takes 2.52 ms → 0.30 ms (8.4×). 2,000 random
interval adds take 169.5 ms → 4.6 ms (37×, identical result checked). `parse_lines` (0.6–0.7 µs
per line) is fine as it is. For comparison, `io_lib:fread` is 0.39 µs but only works on
charlists and doesn't anchor the whole string.

### 9. Keep binary cells; say why in the GUIDE  [idiom] · S
An Erlang reader expects `adv_grid2d:get(G, Q) =/= $#`. The kit stores `<<"#">>`, so that Elixir
compares with `"#"`, and so that `chars`, `parse` and grid cells are all one text type.
Measured: BFS on the 141×141 maze takes 11.7 ms with binary cells vs 10.8 ms with integer cells
(−8%). That isn't worth a second cell convention, especially since a digit grid's cells are also
integers and `$#` would be ambiguous with them. The GUIDE should state this trade-off and show
`adv_grid2d:from_text(Text, fun(<<C>>) -> C end)` for people who want `$#`.

### 10. GUIDE gaps  [fix] · S
- **Number widths (3):** neither GUIDE says that integers are arbitrary precision. `ints`, `{:d}`,
  `crt`, `lcm` and products never overflow (`ints("99999999999999999999999")` works), unlike
  KIT.md's 64-bit. `shoelace` returns a float, as KIT.md requires, so it loses exactness above
  2^53. Mention `lattice_points` or `(twice the area) div 2` for exact areas.
- **Strict generators:** show `<:-` in the template and the GUIDE, and raise the minimum to
  **OTP 28** (the first release with them, May 2025). OTP 29 also deprecates `catch Expr` (it
  warns). The SDK sources don't use it.
- **Function-head parsing:** Erlang/Elixir's best parser for keyword-dispatched lines is already
  in the language, so the GUIDE should show it next to `parse`:
  ```erlang
  instr(<<"turn on ", R/binary>>) -> {on, adv_kit:ints(R)};
  instr(<<"toggle ", R/binary>>) -> {toggle, adv_kit:ints(R)};
  instr(<<"noop">>) -> noop.
  ```
  ```elixir
  defp instr("turn on " <> r), do: {:on, ints(r)}
  defp instr("noop"), do: :noop
  ```
- **The stdlib instead of the kit:** Elixir `Integer.gcd/2`, `Enum.frequencies/1` (a Counter
  without `most_common`), `Map.update/4` (DefaultMap), `String.split/1` (= `words`),
  `Stream.iterate/2`, `:queue`, `:gb_sets` as a priority queue, `MapSet`; Erlang
  `lists:enumerate/1`, `maps:groups_from_list/2`, `string:lexemes/2`, `sets` (map-backed by
  default since OTP 28).
- **Performance claims:** the Elixir GUIDE's "costs a map lookup" (logging at verbosity 0) isn't
  measured. Measured per-run startup is 0.19 s for `escript main.erl` and 0.28 s for
  `elixir main.exs` (wall-clock, including about 0.02 s for `mise exec`). The grid's
  "`set` copies one row" also copies the outer tuple: 160 ns per set at 141×141 but 1.09 µs at
  1000×1000, where `maps:put` on a map grid (290 ns) wins. Put the numbers in the GUIDE.
- **Four shapes:** add the four solutions above to both GUIDEs' "Using it".

### 11. `defmemo` (Elixir)  [idiom] · S
Today: `memoize(fn self, {stone, n} -> ... self.({a, n - 1}) ... end)`. A tuple packs several
arguments, and recursion goes through `self`.
Proposed: keep `memoize/1`, and add a macro that reads like a normal `def`:
```elixir
defmemo count(stone, n) do
  ... count(a, n - 1) + count(b, n - 1) ...
end
```
Cost (measured, AoC 2024 d11 for 75 blinks on 5 stones): 52.6 ms with `defmemo` vs 55.2 ms
with `memoize/1`, which is the same speed (both use the process dictionary). The prototype is
`defmemo.exs`, about 12 lines. Erlang has no equivalent without a parse transform, so it keeps
`memoize/1`.

### 12. Union-find and grid cost of immutability  [no change; document] · —
Measured (`bench.erl`): with n=1000 and 500k unions, the kit takes 67 ms vs 29 ms for a mutable
`atomics` union-find with path halving (2.3×). With n=100k and 100k unions, it's 137 ms vs
10 ms, and half of the 137 ms is `new(100000)` building two 100k-entry maps (50–69 ms). A
`maps:from_list` version was *slower* (75 ms), so building large maps simply costs that much.
For AoC sizes (≤ a few thousand elements) the pure version is fine. Its API
(`{Merged, UF} = union(...)`, `join/3` for reduce) is better Erlang than a mutable handle would
be. The GUIDE should give these numbers and say "use `atomics` for n ≥ 10^5" instead of claiming
nothing.

## Cross-language notes

### Convention vs. consistency (9)
| KIT.md shape | BEAM practice | which wins here |
|---|---|---|
| `set`/`add`/`union` mutate | values are immutable | **idiom (forced).** Return the new value. Semantics are kept: the adapters thread the values, and all 92 cases pass. |
| `union -> bool` | `{Result, NewState}` (`maps:take`, `queue:out`, Elixir `Map.pop`) | **idiom:** `{Merged, UF}`, plus `join/3` for reduce and pipes |
| `null` | Erlang `undefined`, Elixir `nil` | **idiom** (surface). The host also accepts `nil` on input, so values cross the boundary unchanged. |
| strict variants | Erlang: assertive match (`[A,B] = ...`); Elixir: the `!` suffix | **idiom** for the name, **spec** for the behaviour (finding 1) |
| errors | Erlang `error(Reason)`; Elixir exception structs | **idiom:** Elixir must not leak `ErlangError` (finding 3) |
| argument order: object first (`g.get(p)` → `get(G, P)`) | Erlang `lists`/`maps`/`sets` put the collection **last** and the fun first (`maps:fold(F, Acc, M)`); `string`/`binary`/`re`/`ets` put the subject first | **keep data-first.** Two of the three BEAM languages (Elixir, Gleam) pipe into the first argument, and it maps 1:1 onto KIT.md's method calls. The cost: `adv_grid2d:fold(G, F, Acc)` and `map(G, F)` read backwards to an Erlang eye. The GUIDE should say "kit modules are subject-first, like `string`, not like `lists`". |
| `parse(pattern, s)` | Elixir pipes the text (`String.split(s, p)`, though `Regex.run(re, s)` is pattern-first) | Elixir flips it (surface, fine). This becomes moot with `~P`, which accepts both orders (finding 2). |
| `get` returns null outside | Erlang `maps:get/2` raises, `proplists` returns `undefined`; Elixir `Map.get` returns `nil`, `fetch!` raises | **keep the KIT semantics** for `get`. Name the raising variant per language: Erlang `at`, Elixir `fetch!` (finding 3). |
| `?`-predicates | Elixir `in_bounds?`, `same?`; Erlang `is_grid`, `in_bounds` | **idiom.** Done well already. |
| 0-based `(x, y)` | `element/2` and `lists:nth/2` are 1-based | **consistency** (semantics). The GUIDE should warn that `row(G, Y)` is 0-based, unlike `lists:nth`. |
| points compare row-major | term order compares `{X, Y}` by X first | **consistency for explicit sorts** (`adv_point:sort`, `Enum.sort(ps, Adv.Point)` are good). But see item 12: implicit orders leak. |
| text = str | binaries (Elixir strings); Erlang char = integer | **binaries** (finding 9) |
| 64-bit ints | bignums | **strictly better.** Document it; nothing to pin. |

### Strengths left unused (10)
Ordered by value. "Divergence" means how far it takes the BEAM SDKs from the others.
1. **Protocols on the grid** (finding 5). `for {p, "#"} <- g`, `g[p]`, `put_in`, `Inspect`.
   Divergence: a host data-layout change only. The API is the same and other SDKs are
   unaffected. +8% per `get`.
2. **Lazy searches** (finding 7): a `maps:next`-style iterator in Erlang and a `Stream` in
   Elixir. This one is good enough to be **spec**, and every language with lazy sequences can
   do it. 19× on bounded queries.
3. **Sigils** (finding 2): `~P"..."` gives compile-time pattern errors and order-free calls.
   Divergence: Elixir-only surface. The semantics are identical.
4. **Binary pattern matching**, in two places. Inside the kit (`ints` 8.4×, finding 8, invisible
   to users), and in the GUIDE as the recommended parser for prefix-dispatched lines (finding
   10), where it is shorter than any `parse` pattern. I propose *no* kit function that wraps it:
   a `parse_first([{Tag, Pattern}])` helper was considered, and function heads plus `ints` beat
   it.
5. **`!` / `nil`-chains / `with` / `cond`.** Elixir already has the strict-vs-lax split built
   into its naming (`parse` vs `parse!`), and `nil` composes:
   `cond do m = parse(l, on) -> {:on, m}; m = parse(l, off) -> {:off, m} end`. Erlang's
   `undefined` doesn't compose with `orelse`, which is one more reason to show function heads.
6. **Macros:** `defmemo` (finding 11). Erlang would need a parse transform, so it goes without.
7. Not worth it: an Elixir-native `Stream` for input shaping. Measured over 1,000 lines
   (map → filter → sum): Enum 0.99 ms, Stream 0.99 ms, `String.splitter` stream 1.01 ms, `for`
   0.99 ms. The input is already in memory, and the `ints` call dominates. Point at `Stream` only
   for state iteration (`Stream.iterate |> Enum.at`) and searches.

### Weaknesses accommodated (11)
- **`[X, Y]` lists accepted as points and intervals everywhere in the kit.** This exists for the
  JSON conformance adapters, not for users: Elixir uses tuples too. It loosens every spec (no
  Dialyzer error for `[X, Y, Z]`), and `get(G, P)` costs 316 µs vs 285 µs for `get(G, X, Y)` per
  19,881 reads. Drop it from the kit's inputs, convert in the adapters, and keep it in the *view*
  API, where JSON-shaped values are normal. Effort S.
- **`Adv.Input`** duplicates `Adv.Kit` because of the tiering order (finding 4). Drop it.
- **§4 "the grid's own `set` emits a patch"** assumes the grid has one mutable identity. With
  values, every grid derived by `set` keeps the link. A search that branches over grid states, or
  code that keeps an old grid and sets on it, sends interleaved patches from different versions
  to one view. The SDK documents the link but not this hazard. A functional answer would be to
  re-`show` (snapshot) per frame, or a `adv_grid:diff(View, Old, New)`. At minimum, document it.
  KIT.md §4 should say "for immutable SDKs, the patch comes from the `set` that produced the
  shown value" (or similar) instead of assuming identity.
- **`memoize` as a wrapper function** is the Python-decorator shape. Keep it (Erlang needs it),
  and give Elixir `defmemo`.
- **Not accommodations, even though they look like ones:** the search callbacks
  (`neighbors(node)`), `find_cycle(start, step)` and `binary_search(lo, hi, pred)` are ordinary
  higher-order functions, the most natural shape on the BEAM. `Counter` as a plain map and
  `IntervalSet` as a plain list are *more* idiomatic than KIT.md's class shapes. Other SDKs could
  learn from them (a Python `IntervalSet` that is just a sorted list of tuples, for example).
  DefaultMap was rightly dropped.

### Must stay uniform (12)
- Everything conformance pins: what `lines` drops, `blocks` splitting, the `ints` sign rule
  (including the Unicode letter case that `Adv.Input` gets wrong), the `parse` placeholder regexes
  and whole-string matching, neighbor order N/E/S/W and N…NW, inclusive intervals with adjacent
  ones coalescing, BFS `path` including start and goal, `topo_sort` tie-breaking, and `crt`'s
  smallest non-negative solution.
- **"Natural order" for points.** KIT.md says points compare as `(y, x)`, and `most_common` and
  `topo_sort` break ties in natural order. On the BEAM, natural order is term order, so with
  point keys or nodes, ties come out x-first, unlike in Rust. No case covers it, but a Counter of
  points (2021 d5) is common. Either KIT.md says "tie order for non-scalar keys is unspecified",
  or the BEAM SDKs sort point-like keys with `adv_point:compare/2`. My preference: the spec
  wording, because a comparator argument in every SDK is a lot of surface for a tie order.
- 0-based `(x, y)` with y growing down, Dir atoms that map 1:1 to `N E S W`, and the KIT names
  (`int_rows`, `find_all`, `neighbors4`, `most_common`, `flood_fill`) and result field names
  (`dist`, `goal`, `path`, `cost`). Users carry these between languages, and the Elixir facade
  shows that idiomatic wrappers keep them (`find_all/2`, `.cost`).
- Views, protocol messages, view ids, styles and exit codes: these are already shared through
  the host.
- The pattern language (`{name:d}`), including inside a `~P` sigil.

## Open questions
1. Raise the Erlang minimum to OTP 28 for strict generators (`<:-`), or document them as
   "OTP 28+" and keep 27?
2. Host grid as an Elixir struct map (finding 5): is a host module naming `'Elixir.Adv.Grid2D'`
   acceptable coupling? (It is harmless without Elixir loaded. Gleam sees an opaque type.)
3. `bfs_iter` as **spec**: is the yield type `(node, dist)` enough, or should it also expose the
   predecessor so `path_to` works on a partial search? And should `viz` apply to it (a frame per
   layer as the consumer pulls)?
4. Should `use Adv.Kit` import anything at all, or only alias (`Kit.lines(input)`), which is the
   most conservative Elixir style?
5. Point tie order (item 12): spec wording ("unspecified"), or row-major comparators in the BEAM
   SDKs?
