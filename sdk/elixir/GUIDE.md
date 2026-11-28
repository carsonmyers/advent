# sdk/elixir — guide
**Language version:** Elixir 1.20 (developed and tested against Elixir 1.20.5 precompiled for
OTP 29, on Erlang/OTP 29.1.3). No minimum below 1.20 has been tested. Toolchain:
`mise.elixir.toml` (`core:erlang` 29.1.3 + `core:elixir` 1.20.5-otp-29).

**Purpose / where it fits:** this is the Elixir SDK for adv puzzle solutions: modules `Adv`
(run, logging, values, progress, invocation) and `Adv.Input` (`lines`, `ints`, `int_rows`).
Elixir is a **guest** of the Erlang SDK ([`sdk/erlang`](../erlang/GUIDE.md)): the protocol
(flag/env parsing, stdin, NDJSON, exit codes) is done by the Erlang module `:adv`, and this SDK
is a thin layer that adds Elixir conventions (`nil`, `inspect/1`, `?`-predicates, defaults) and
makes `hello` say `elixir/0.1.0`. Standard library only. Tier 1; views (T2) and the kit (T3)
come later.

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
`message/1`; the stack goes to stderr); 2 bad flag values or an unknown part; 3 not implemented
(`Adv.not_implemented/0,1`, or `nil` as the part).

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
<root>/.adv/erlang/lib/adv/ebin/          the host SDK (:adv, :adv_invocation, :adv_emit); see sdk/erlang/GUIDE.md
<root>/.adv/elixir/sdk/ebin/              Elixir.Adv.beam, Elixir.Adv.Input.beam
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
| [`lib/adv.ex`](lib/adv.ex) | `Adv`: `run/1,2,3` (wraps parts: answer conversion, `nil` → not implemented), logging, `value` (JSON normalization), `progress`, `send`, invocation accessors, `not_implemented` |
| [`lib/adv/input.ex`](lib/adv/input.ex) | `Adv.Input`: `lines/1` (delegates to `:adv.lines/1`), `ints/1`, `int_rows/1` |
| [`build.exs`](build.exs) | the build step: host build, then the incremental, atomic Elixir compile |
| [`probe/main.exs.tmpl`](probe/main.exs.tmpl) | the protocol probe ([`sdk/spec/PROBE.md`](../spec/PROBE.md)) |
| [`../../templates/elixir`](../../templates/elixir) | `adv.toml.tmpl`, `main.exs.tmpl` |
| [`../../lib/elixir`](../../lib/elixir) | the user's library (`User.lcm/1`) |
| [`../erlang/src/adv.erl`](../erlang/src/adv.erl) | the host: protocol, emitter, exit codes (not owned by this SDK) |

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
- `MISE_ENV=elixir mise exec -- cargo xtask lang-check elixir` (the probe and the template stub).
- Doctests (after a build, from the repo root):
  `elixir -pa .adv/erlang/lib/adv/ebin -pa .adv/elixir/sdk/ebin -pa .adv/elixir/user/ebin -e 'ExUnit.start(); defmodule T do use ExUnit.Case; doctest Adv.Input; doctest User end'`
- By hand, from a scaffolded solution: `printf 'a\nb\n' | elixir -pa ... main.exs --format ndjson --verbosity 1`.

## Known limitations
- Tier 1 only: no views, frames or layout yet, no kit (`Adv.Kit` is phase C).
- The stack trace on stderr after a failure is formatted by the host in Erlang notation
  (`exception error: #Elixir.RuntimeError{...}`); the `error` message itself uses the
  exception's `message/1`.
- A throw or exit is described in Erlang notation (`throw: oops`).
- Each run starts a VM and compiles `main.exs` (~0.2 s overhead).
