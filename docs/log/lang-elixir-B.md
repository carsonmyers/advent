# lang/elixir — phase B log

## 2026-11-28 · lang/elixir-B

### What was built
Tier 2 (T2-lite, inherited from the host erlang) as idiomatic Elixir wrappers over the host's
guest-facing view API (`:adv.grid/...`, `:adv_<kind>`, `:adv_layout`). No emitter code of our
own: lazy declaration, patch coalescing, frames, layout, the 50 ms flush and the progress
throttle are all the host's.

- `sdk/elixir/lib/adv.ex`: constructors `Adv.grid/2..4`, `array`, `map`, `tree`, `graph`, `code`,
  `memory`, `series`, `text` (all `(ctx, id, data \\ default, opts \\ [])`), `custom/3..5`;
  `frame/1,2`, `layout/2`, `flush/1`, `find_view/2` (nil when missing), `viz?/1`. `opts` is a title
  or a keyword list with `:title`, `:props` and the kind's builders (`palette:`, `cell_width:`,
  `rulers:`, `sorted:`, `directed:`, `pc:`, `base:`, `radix:`, `width:`), checked with
  `Keyword.validate!` (typos raise even when views are off).
- `sdk/elixir/lib/adv/view.ex`: `Adv.View` (title, prop, clear_highlight(s), id, kind, enabled?,
  types) and `use Adv.View` re-exporting the shared functions into each kind module.
- `sdk/elixir/lib/adv/{grid,array,map,tree,graph,code,memory,series,text,custom,layout}.ex`: one
  module per kind, mostly `defdelegate` to the host. Normalized in Elixir first: JSON values
  (`nil` -> null, struct/tuple -> inspect text; the host would send `nil` as `"nil"`), map-view
  keys (inspect text instead of Erlang `~p`), enumerables (MapSet, ranges) -> lists.
- `sdk/elixir/lib/adv/internal.ex`: hidden helpers (`text`, `json`, `entries`, `view_opts`,
  `build`); `Adv`'s own text/JSON helpers moved here.
- Probe: tier 2 step (`Adv.grid(ctx, :probe, ["#..", "..#"], title: "Probe")`,
  `Adv.Grid.set(grid, {1, 0}, ?@)`, `Adv.frame(ctx, "f1")`).
- `lang.toml`: `tier = 2`, `t2 = "lite"`. GUIDE: Views section, module map, limitations
  (dropped the "Erlang-notation stack trace" item: the host now prints Elixir traces).

### Commands and outcomes
- `git merge --ff-only main` (branch lacked f780740) -> ok, now at f780740.
- `MISE_ENV=elixir mise exec -- elixir sdk/elixir/build.exs` -> compiled, no warnings.
- `MISE_ENV=elixir mise exec -- cargo xtask lang-check elixir` ->
  `[lang-check] elixir: 16 passed, 0 failed, 0 skipped (above tier 2)`.
- Scratch `solutions/lang-dev/elixir/views/main.exs` calling every constructor/op: verbosity 3 ->
  56 lines, all kinds/ops as in the protocol guide, `nil` as null; verbosity 1 -> only values and
  the answer; a `titel:` typo -> `ArgumentError`, exit 1. (First attempt failed: zsh doesn't
  word-split `$R`; moved the command into a `run.sh`.)
- Doctests (`doctest Adv.Input; doctest User`) -> 4 passed.
- `mix format` on the SDK sources (one blank line added in internal.ex).

### Toolchain
Unchanged from phase A: `mise.elixir.toml`, erlang 29.1.3 + elixir 1.20.5-otp-29 (core backends,
precompiled). Developed on macOS arm64; code uses `/` paths only.

### Catalog corrections
- Phase B effort: S (catalog S). The host's API was designed for Elixir, so this was wrappers +
  docs.
- Gotcha: the host's JSON encoder writes Elixir `nil` as the string `"nil"`; normalize in the
  guest (done) or have the host map `nil` -> null.
- Gotcha: the host constructors take a map for opts; a keyword list would be read as a title
  (charlist text), so guests must convert.
- Naming: `Adv.Map` / `Adv.Code` shadow Elixir's `Map` / `Code` if aliased; documented.

### Requests for integration
- Template hint lines (phase A path `templates/elixir/main.exs.tmpl`), replacing "Report while
  solving" block's tail with a views hint, e.g.:
  ```
  # Views (sent at verbosity >= 2, free otherwise; see sdk/elixir/GUIDE.md "Views"):
  #   g = Adv.grid(ctx, :map, lines(input), title: "Map")
  #   Adv.Grid.set(g, {x, y}, ?#); Adv.Grid.highlight(g, [{x, y}], :frontier)
  #   Adv.frame(ctx, "step #{i}")
  ```
- Host (erlang, optional): encode the atom `nil` as JSON null in `adv_emit:encode/1` (Elixir
  guests then need no value normalization; harmless for Erlang).

### Known limitations
- T2-lite (from the host): verbosity 2 sends every patch; title/prop changes after patches wait
  for the next snapshot.
- View calls only from the part's process.
- Throws/exits are still described in Erlang notation (host).
