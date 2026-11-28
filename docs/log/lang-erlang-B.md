# lang/erlang — phase B (views, T2-lite)

## 2026-11-28 · lang/erlang-B

### What was built
- `sdk/erlang/src/adv_emit.erl`: rewritten output core. 50 ms output buffer (plus a 1 MiB cap;
  always flushed at `answer`/`error`/`hello`/`adv:flush`), lazy view declaration (`view` + initial
  `snapshot` written before the next output), patch coalescing (consecutive ops for one view on
  one `patch` line, up to 1024 ops), `frame`, `layout`, write-error swallowing. State lives in the
  part process's process dictionary. `run_with/5` accepts `#{out => Device}` for tests. All
  existing exports kept with the same signatures.
- `sdk/erlang/src/adv_view.erl`: handles (`{adv_view, Kind, Id}` / `adv_null_view`), common
  builders (`title`, `prop`), `clear_highlight*`, `find/2`, argument helpers.
- One module per kind: `adv_grid`, `adv_array`, `adv_map`, `adv_tree`, `adv_graph`, `adv_code`,
  `adv_memory`, `adv_series`, `adv_text`, `adv_custom`, plus `adv_layout`. Every op of the
  protocol guide, the Python builders (`palette`, `cell_width`, `rulers`, `sorted`, `directed`,
  `radix`, `width`). Builders return the handle; ops return `ok`.
- `adv.erl`: constructors `grid/array/map/tree/graph/code/memory/series/text` (`/2,3,4`),
  `custom/3,4,5`, `frame/1,2`, `layout/2`, `flush/1`, `viz/1`, `viz_patches/1`, `find_view/2`.
  The Elixir request: stderr stack traces use `'Elixir.Exception':format/3` when Elixir is loaded.
- Probe step 6 (grid `probe`, set `(1,0)` to `@`, `frame("f1")`); `lang.toml` `tier = 2`,
  `t2 = "lite"`; GUIDE: views section with the guest-facing API table and argument conventions.

### Commands and outcomes
- `git merge --ff-only main` (worktree started at e3b4e4f, before the phase A merge; later again
  for the Elixir phase A merge): ok.
- `MISE_ENV=erlang mise exec -- escript sdk/erlang/build.escript`: first failed ("creating a fun
  from imported name num/1 is not allowed"; `node/1` clashes with the auto-imported BIF) → used
  `fun adv_view:num/1`, renamed internal `node` to `mk_node`, `no_auto_import` in `adv_layout`. Then
  clean.
- `MISE_ENV=erlang mise exec -- cargo xtask lang-check erlang`:
  `[lang-check] erlang: 16 passed, 0 failed, 0 skipped (above tier 2)`.
- Cross-check vs Python (`solutions/lang-dev/erlang/views/`): the same scenario (every kind and op,
  layout, lazy frame label, snapshots; part 2 = 2500 ops on one grid) written in Erlang and
  Python, run at `--verbosity 3 --format ndjson`, compared message by message as parsed JSON:
  `38 vs 38 messages, 0 differ` and `7 vs 7 messages, 0 differ`. Erlang v2 output is byte-identical
  to v3; v1 has no view/patch/frame lines.
- Edge script: found `find_view` returned `undefined` below verbosity 2 (crash on use) → now
  returns `adv_null_view` there; found a log from a spawned process landing before `hello` → `hello`
  is flushed immediately. Meta change before patches re-declares; after patches it waits for the
  next snapshot (verified).
- Perf: 1M `adv_grid:set` at v3 → 35 MB of output in 0.6 s.
- Elixir guest (merged main): `MISE_ENV=elixir mise exec -- cargo xtask lang-check elixir`:
  `13 passed, 0 failed, 3 skipped (above tier 1)`. A hand-written `.exs` calling
  `:adv.grid |> :adv_grid.palette`, `:adv.map`, `:adv_layout.row`, `:adv.frame` directly works;
  `raise "probe failure"` prints `** (RuntimeError) probe failure` on stderr.

### Toolchain
Erlang/OTP 29.1.3 via mise (`core:erlang`, `mise.erlang.toml`), unchanged from phase A. macOS
arm64 this time; nothing platform-specific was added (no paths, all output pre-encoded UTF-8).

### Catalog corrections
- Effort for T2: M (catalog: M). Lite was the right call; the full shadows would be L in Erlang.
- Gotcha: `fun name/1` for an `-import`ed function is a compile error; use `fun mod:name/1`.
- Gotcha: a function named `node/1` clashes with the auto-imported BIF.
- Gotcha: escript's `%%!` line must be line 2, or `-pa` is silently ignored.
- For BEAM guests: handle-first argument order + builders returning the handle = Elixir pipes work
  on the raw Erlang API.

### Requests for integration
- `templates/erlang/main.erl.tmpl` (a phase A path) could gain the visualization hints line
  (`G = adv:grid(Ctx, map, adv:lines(Input))`, `adv_grid:set/4`, `adv:frame/2`) like the Python
  template; not done since phase B owns only `sdk/erlang/`.

### Known limitations
- T2-lite: verbosity 2 sends every patch; title/props changes after patches wait for the next
  snapshot.
- View calls only from the part process; other processes' logs bypass the buffer (≤ 50 ms early).
- No SDK-side grid bounds checks.
