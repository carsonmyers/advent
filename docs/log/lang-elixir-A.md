# lang/elixir — phase A log

## 2026-11-28 · lang/elixir-A

### What was built
- `mise.elixir.toml`: erlang 29.1.3 + elixir 1.20.5-otp-29 (both `core:` backends).
- `sdk/elixir/lib/adv.ex` (`Adv`): `run(part1, part2 \\ nil, opts \\ [])` over
  `:adv.run(argv, ..., %{sdk: "elixir/0.1.0"})`; `log/2` + `trace/debug/info/warn/error/2`
  (strings as is, other terms `inspect`), `value/3` (JSON normalization: `nil` → null, map keys →
  strings, tuples/structs → `inspect`), `progress/2,3,4` (`nil` → `:undefined`), `send/2`,
  `verbosity/part/sample?/invocation`, `not_implemented/0,1`, `sdk_name/version`. Parts are
  wrapped so non-scalar results become `inspect`/`to_string` text; `nil` part → not implemented.
  Gating is checked (`:adv.verbosity(ctx) >= 1`) before formatting. A missing host prints a hint.
- `sdk/elixir/lib/adv/input.ex` (`Adv.Input`): `lines/1` (delegates to `:adv.lines`), `ints/1`
  (kit sign rule via a lookbehind regex), `int_rows/1`.
- `sdk/elixir/build.exs`: runs the host's `build.escript`, then compiles the Elixir SDK into
  `.adv/elixir/sdk/ebin` and `lib/elixir` into `.adv/elixir/user/ebin` with
  `Kernel.ParallelCompiler.compile_to_path` into a temp dir + rename; per-dir `.built` marker
  (Elixir version, OTP release, source list; mtime compared); prunes deleted modules.
- `templates/elixir/{adv.toml.tmpl,main.exs.tmpl}`: `[build] elixir {{sdk_rel}}/sdk/elixir/build.exs`
  with `lock = "erlang"`; `[run] elixir -pa <erlang adv ebin> -pa <elixir sdk ebin> -pa <user ebin> main.exs`.
- `lib/elixir/user.ex` (`User.lcm/1`), `sdk/elixir/probe/main.exs.tmpl`, `sdk/elixir/lang.toml`
  (tier 1, host erlang 29.1), `sdk/elixir/GUIDE.md`.

### Commands and outcomes
- The worktree started at e3b4e4f, before erlang was merged: `git merge --ff-only main` (→ ae98c5e)
  to get `sdk/erlang`. No edits to sdk/erlang.
- `mise ls-remote elixir`: 1.20.5-otp-29 is the newest build for OTP 29. `mise trust --all`;
  `MISE_ENV=elixir mise install` → erlang already installed, elixir installed in ~1 s.
- `elixir sdk/elixir/build.exs`: ok; no-op rebuild 0.5 s (under `mise exec` ~2.8 s, mise overhead).
  Checked: adding a module compiles it, deleting it prunes the beam, a compile error exits 1
  with the compiler's diagnostics, and the next good build recovers.
- `MISE_ENV=elixir mise exec -- cargo xtask lang-check elixir` → first try:
  `[lang-check] elixir: 13 passed, 0 failed, 3 skipped (above tier 1)`. Re-run after `mix format`:
  same.
- Manual runs from `solutions/lang-dev/elixir/a/b/probe` with the documented `elixir -pa ... main.exs --part 1 < input`:
  part 1 → `2` (CRLF input), part 2 → the escape string; without `-pa` → compile error
  (`module Adv.Input is not loaded`), as documented.
- Extra checks (`solutions/lang-dev/elixir/t/main.exs`): value normalization, progress, inspect
  logs, invocation map, `nil` result → exit 1, `Adv.not_implemented("later")` → exit 3,
  `throw` → exit 1 with `(at main.exs:17)`, 1,000,000-deep recursion ok, `MapSet` answer →
  `MapSet.new([1])`, omitted part2 → exit 3, missing Erlang cache → hint + exit 1.
- Doctests for `Adv.Input` and `User`: 4 passed. `mix format --check-formatted`: clean after
  `mix format`.

### Catalog corrections
- Effort: S (as estimated). The host's `sdk` option, binary args, `message/1` description and
  `nil` handling made the wrapper trivial.
- mise backend `core:elixir` works; pin the `-otp-NN` variant matching the host's OTP.
- `elixir -pa` takes one dir per flag (repeatable), so no path-list separator problem; the
  `[build]` step needs both builds, so build.exs shells out to `escript` for the host.
- A `.exs` that does `import Adv.Input` fails at compile time (before `Adv.run`) when the cache
  is missing, so a runtime "please build" hint only covers the host.

### Requests for integration
- None required. Optional (host, sdk/erlang): the stderr stack trace after an Elixir exception
  is Erlang-formatted (`#Elixir.RuntimeError{...}`); the host could use
  `Exception.format/3` when `Elixir.Exception` is loaded. Also the host's beams embed absolute
  source paths in stack traces (`/Users/.../sdk/erlang/src/adv.erl`), harmless.

### Known limitations
- Tier 1 only. Not run on Windows (developed on macOS arm64); `elixir.bat` resolution via
  PATHEXT is assumed to work as for other `.bat`/`.cmd` launchers.
