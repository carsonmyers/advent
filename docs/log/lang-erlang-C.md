# lang/erlang — phase C (kit, T3)

## 2026-11-28 · lang/erlang-C

### What was built
- Kit modules in `sdk/erlang/src` (all `adv_*`, so they land in the shared `adv/ebin` cache):
  - `adv_kit`: `lines`, `blocks`/`sections`, `words`, `chars`, `ints`, `uints`, `floats`,
    `int_rows`, `grid`, `digit_grid`, `parse`/`parse_lines`/`pattern` (regex built from the
    pattern, cached per process; named placeholders give atom-keyed maps), `gcd`, `lcm/1,2`,
    `crt` (generalized), `shoelace`, `lattice_points`, `combinations`, `permutations`,
    `binary_search`, `find_cycle`, `nth_state`, `memoize` (fun/1, or fun/2 taking `Self`).
  - `adv_grid2d` (the kit Grid; `adv_grid` is the view): immutable tuple-of-row-tuples, every
    KIT.md Grid op plus `at`, `update`, `fold`, `to_list`/`to_map`/`from_map`, flips,
    `show(G, Ctx, Id [, Opts])` linking the grid to a grid view (later `set`/`fill` patch it).
  - `adv_point`, `adv_dir`, `adv_counter` (plain map), `adv_interval`, `adv_interval_set`
    (plain sorted list), `adv_union_find` (opaque record; `union -> {Merged, UF}`, `join -> UF`).
  - `adv_search`: `bfs`, `dfs`, `dijkstra`, `astar`, `flood_fill`, `regions`, `topo_sort`,
    `path_to`; `viz => {Ctx, ViewId [, Every]}` draws frontier/visited/path with frames (§4).
- `sdk/erlang/conformance.escript`: compiles `src/` in memory, runs every adapter of
  `sdk/spec/GUIDE.md`, uses OTP `json` for the cases. `lang.toml`: `tier = 3`, `[conformance]`.
- `templates/erlang/main.erl.tmpl`: cheat-sheet now shows real kit calls and kit viz hints; the
  stub uses `adv_kit:lines/1`.
- Integrator request (Elixir): `adv_emit:encode/1` now writes `undefined` and `nil` as JSON
  `null` (before, both became the strings `"undefined"`/`"nil"`). The kit treats `nil` like
  `undefined` on input (`Goal`, `viz`).
- GUIDE: "Kit" section (module table, argument shapes for Erlang and the Elixir wrapper,
  instrumentation), module map, testing, limitations.

### Commands and outcomes
- `git merge --ff-only main` at start (branch lacked f780740): ok. Again before finishing, to
  test against Elixir phase B (no erlang files differ on main): ok.
- `MISE_ENV=erlang mise exec -- escript sdk/erlang/conformance.escript -q`:
  `erlang kit conformance: 92 passed, 0 failed` (first run). Also on OTP 27.3.4: 92/0.
- `erlc -Wall` on the kit modules: no warnings.
- `MISE_ENV=erlang mise exec -- cargo xtask sdk-test erlang`: `92 passed, 0 failed`, `[ ok ] erlang`.
- `MISE_ENV=erlang mise exec -- cargo xtask lang-check erlang`:
  `16 passed, 0 failed, 0 skipped (above tier 3)`.
- `MISE_ENV=elixir mise exec -- cargo xtask lang-check elixir` (after merging Elixir B):
  `16 passed, 0 failed, 0 skipped (above tier 2)`.
- Hand test `solutions/lang-dev/erlang/kit/main.erl` at `--verbosity 2 --format ndjson`: grid
  view with palette, a set patch, bfs layer frames ending in `path`, dijkstra frames every 3
  pops, a warning for an unknown view id; part 2 parse with non-ASCII, union-find members,
  counter. A first try piped `12-héé\n` (with the newline) into a whole-string `parse`, which
  correctly returned `undefined`.
- Perf (300x300 open grid): bfs 124 ms, dijkstra 288 ms, 90k `set`s 430 ms.
- Mistake: one shell command started with `cat > /dev/null` and blocked on stdin; stopped it
  and edited the template with the edit tool instead.

### Toolchain
Erlang/OTP 29.1.3 via mise (`core:erlang`, `mise.erlang.toml`), unchanged; min stays OTP 27
(conformance checked on 27.3.4). macOS arm64; nothing path- or platform-specific was added.

### Catalog corrections
- Effort for T3: M (catalog: M). The conformance cases all passed on the first run.
- OTP `json` and `re` (with lookbehind and `ucp`) cover the runner and `ints`/`parse`.
- Immutable structures: adapt mutating KIT APIs to return the new value; for UnionFind, union by
  size without path compression keeps `find` pure.
- A tuple of row tuples is a good grid representation: O(1) `get`, `set` copies one row.
- Erlang term order compares `{X, Y}` by X first, so ship an explicit row-major sort.

### Requests for integration
- None needed. (KIT.md's naming table could gain an Erlang column: `adv_kit:int_rows/1`,
  `adv_grid2d:find_all/2`.)

### Known limitations / deviations
- Immutable API (`set` returns the grid; `union` returns `{Merged, UF}`); no `DefaultMap`; no
  path compression; Point ordering via `adv_point:sort/le/compare`.
- T2-lite: a shown grid sends every patch at verbosity 2, not a snapshot per frame.
- `memoize` caches live in the process dictionary until the process ends.
