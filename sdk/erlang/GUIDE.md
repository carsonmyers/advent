# sdk/erlang — guide
**Language version:** Erlang/OTP 29.1 (developed and tested against OTP 29.1.3; also checked on
OTP 27.3.4). **Minimum: OTP 27**, for the stdlib `json` module. Toolchain: `mise.erlang.toml`
(`core:erlang`, precompiled).

**Purpose / where it fits:** this is the Erlang SDK for adv puzzle solutions (modules `adv`,
`adv_invocation`, `adv_emit`; standard library only). It speaks the solution protocol of
[`crates/adv-protocol/GUIDE.md`](../../crates/adv-protocol/GUIDE.md): it parses flags and env,
reads stdin, dispatches on the part and emits NDJSON. It is tier 1 (protocol, logs, values,
progress, `lines`); views (T2) and the kit (T3) come later. It is also the **host** for the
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
described with its module's `message/1` (`RuntimeError: probe failure`).

**Verbosity:** 0 answer only; >= 1 logs, values and progress. In `plain` format (manual runs)
logs go to stderr at verbosity >= 1 (`--verbosity 1`), values and progress are dropped, and
stdout holds only the answer.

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
`build.escript`. All SDK modules are named `adv` or `adv_*`; future SDK modules (views, kit) will
keep that prefix and land in `adv/ebin`.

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
| [`src/adv_emit.erl`](src/adv_emit.erl) | `encode/1` (OTP `json` with a fallback for tuples/pids, invalid UTF-8 read as Latin-1), `to_text/1`, stream setup, the messages (`hello`, `log`, `progress` + throttle, `value`, `answer`, `error`) |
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
- `MISE_ENV=erlang mise exec -- cargo xtask lang-check erlang` (the probe and the template stub).
- By hand: `escript sdk/erlang/build.escript`, then from a scaffolded solution
  `printf 'a\nb\n' | escript main.erl --format ndjson --verbosity 1`.

## Known limitations
- Tier 1 only: no views, frames or layout yet (they are planned as T2-lite), no kit.
- Output is written message by message (no 50 ms buffering yet); fine for logs, revisit with
  views.
- The progress throttle state is per process (process dictionary): progress reported from
  several processes is throttled separately.
- `io_lib:format` with `~s` on a UTF-8 binary garbles non-ASCII text; use `~ts`.
