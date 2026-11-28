# sdk/fsharp — guide

**Language version:** F# 10 (FSharp.Core 10.1.403), from the .NET 10 SDK 10.0.403 (runtime
10.0.14), pinned in [`mise.fsharp.toml`](../../mise.fsharp.toml) to the same version as the host's
`mise.csharp.toml`. The .NET 10 SDK is also the minimum, because the host C# SDK targets `net10.0`.

**Purpose / where it fits:** the F# SDK for adv puzzle solutions, tier 1 (protocol only). F# is a
*guest* of the C# SDK ([`sdk/csharp/GUIDE.md`](../csharp/GUIDE.md)): the C# library
`sdk/csharp/Adv.csproj` speaks the protocol (invocation, NDJSON, gating, errors, big-stack thread,
UTF-8 console, invariant culture), and this directory adds a thin idiomatic F# layer,
[`Adv.FSharp.fsproj`](Adv.FSharp.fsproj). It is an `[<AutoOpen>]` module in namespace `Adv`, so
`open Adv` brings in the C# types (`Input`, `Ctx`, `Solution`) and the F# functions together.
Standard library only (FSharp.Core ships with the .NET SDK, in its offline `library-packs`).

```fsharp
open Adv
open User

let part1 (input: Input) (ctx: Ctx) =
    let ls = lines input
    ctx.Logf "%d lines" ls.Length
    ctx.Value("lines", ls.Length)
    Helpers.sum (ls |> Seq.map String.length)

let part2 (input: Input) (ctx: Ctx) : int = notImplemented ()

run part1 part2
```

Run it by hand from the solution dir with `dotnet run -- --part 1 < input.txt`, which prints just
the answer. adv runs `dotnet run --project solution.fsproj -- --event aoc --year 2025 --day 3
--part 1 --verbosity 1 --format ndjson --input sample`.

## Wiring (how a solution finds the SDK and lib/fsharp)
Each solution has a small project file, `solution.fsproj` (from
[`templates/fsharp/solution.fsproj.tmpl`](../../templates/fsharp/solution.fsproj.tmpl)), with two
`ProjectReference`s: `{{sdk_rel}}/sdk/fsharp/Adv.FSharp.fsproj` (which references
`sdk/csharp/Adv.csproj` in turn) and `{{sdk_rel}}/lib/fsharp/User.fsproj`. `{{sdk_rel}}` is the
solution-to-repo-root relative path, so solutions work at any depth with no environment variables.

Why a project and not `dotnet fsi main.fsx` with `#r` on the built DLL (the catalog's other option):
- **It rebuilds when the SDK or lib changes.** `dotnet run` builds the project graph
  incrementally, so an edit to `sdk/fsharp`, `sdk/csharp` or `lib/fsharp` is picked up on the next
  run (checked: editing `lib/fsharp/Helpers.fs` changed the probe's `lib=` on the next run).
  `#r` only loads a DLL that something else must have built and kept current; fsi cannot
  reference a project, so it would need a separate `[build]` step running `dotnet build` on
  the SDK every run (about as slow as `dotnet run` itself) plus fsi's own startup and compile.
- **Same speed or faster.** An unchanged solution starts in about 2 s (MSBuild's up-to-date check
  plus the run); after an edit, about 4 s. fsi recompiles the script on every run.
- **Real compiled code** (optimized, with tail calls), not a script, for CPU-heavy puzzles.

**Build output stays out of the solution dir and the source tree.** `solution.fsproj` sets
`ArtifactsPath` to `{{sdk_rel}}/.adv/fsharp/solutions/<event>_<year>_<day2>_<name_snake>` (unique
per solution, so solutions build in parallel). ArtifactsPath must be set before `Microsoft.NET.Sdk`
is imported, so the template imports `Sdk.props`/`Sdk.targets` explicitly instead of
`<Project Sdk="...">`; that keeps the solution dir free of a `Directory.Build.props`. The SDK and
lib build into the shared `.adv/fsharp/artifacts` through their own `Directory.Build.props` (and
the C# SDK into `.adv/csharp/artifacts`). The solution dir holds only `adv.toml`, `solution.fsproj`
and `main.fs`.

The manifest command is `["dotnet", "run", "--project", "solution.fsproj", "--"]`. The `--` is
essential: without it `dotnet run` would take adv's `--verbosity` flag for its own. The env sets
`DOTNET_NOLOGO`/`DOTNET_CLI_TELEMETRY_OPTOUT` so no first-run banner lands on stdout. A compile
error is printed by `dotnet run` on stdout (adv shows it as a log line) with exit 1. More source
files go into `solution.fsproj` *above* `main.fs` (F# compiles in order).

## Module map
| file | key items |
|---|---|
| [`src/Adv.fs`](src/Adv.fs) | `[<AutoOpen>] module Adv.FSharp`: `run part1 part2` (exits), `run1 part1`, `execute args part1 part2` (returns the exit code), `runWith inv text part1 part2 out err` (testable core), `lines`, `text`, `notImplemented ()`, `todo msg`, `toPart`; `Ctx` extensions `Logf`/`Debugf`/`Warnf`; `NoAnswerException` |
| [`Adv.FSharp.fsproj`](Adv.FSharp.fsproj) | the library project (references `../csharp/Adv.csproj`) |
| [`probe/main.fs.tmpl`](probe/main.fs.tmpl) | the protocol probe (`sdk/spec/PROBE.md`) |
| C# host: `Input`, `Ctx`, `Solution`, `Invocation`, `Json` | see [`sdk/csharp/GUIDE.md`](../csharp/GUIDE.md) |

## Behavior (on top of the C# SDK's)
- **Parts** are curried F# functions `Input -> Ctx -> 'a`, with any result type (the two parts may
  differ). The answer is the result formatted with the invariant culture (`int`, `int64`, `bigint`,
  `float`, `string` all work).
- **Option / Result:** `Some v`, `ValueSome v` and `Ok v` are unwrapped. `None`, `ValueNone`, `()`
  and `null` raise `NoAnswerException` ("returned None", ...), and `Error e` raises
  `NoAnswerException("returned Error <e>")`, or re-raises `e` itself when it is an exception. All
  are `error` messages with exit 1.
- **Exceptions:** `failwith "x"` → `part 1 threw Exception: x (at main.fs:11)`; an F# `exception
  Foo of string * int` → `part 1 threw Foo: Foo ("bad", 7) (at main.fs:10)`; `invalidArg` etc.
  likewise, with the full stack on stderr. `notImplemented ()` / `todo "msg"` raise
  `NotImplementedException` (exit 3); they are `inline`, and the wrapper is built without a PDB, so
  the reported location is the solution's line, not the wrapper's (but see the limitations).
- **Logging:** `ctx.Logf "x=%d" x` (printf-style, F#-checked format strings), `Debugf`, `Warnf`, plus
  the C# `ctx.Log`, `ctx.Value(name, v)`, `ctx.Progress(done, total)`. `printfn` output becomes a
  plain log line.
- **Deep recursion:** the C# host runs the part on a 1 GiB-stack thread (a 1,000,000-deep non-tail
  recursion works), and the template builds with `Tailcalls` on.

## Testing
- `MISE_ENV=fsharp mise exec -- cargo xtask lang-check fsharp`: the protocol probe through adv's
  real runner, plus the template stub.
- The C# host's unit tests (`sdk/csharp/tests/selftest.cs`) cover invocation parsing, JSON and
  `RunWith`. The F# layer is exercised by the probe; scratch checks of the Option/Result/exception
  mapping are recorded in `docs/log/lang-fsharp-A.md`.

## Known limitations
- `hello` reports `"sdk":"csharp/0.1.0"`: the host's `Emitter.SdkName` is a `const`, and the guest
  may not edit the host. (Requested: a settable SDK name.)
- An error's location can read `(at Solution.cs:154)`: the host names the innermost frame with
  source info, which is its own `RunWith` when no user frame has one. That happens for
  `NoAnswerException` (raised after the part returned) and for a one-line part like
  `let part2 _ _ : int = notImplemented ()` that the optimizer folds into its closure. (Requested:
  skip the SDK's own frames.)
- `ctx.Logf` formats its string even at verbosity 0; guard hot loops with `if ctx.LogsOn then`.
- Stack overflow kills the process without an `error` message (.NET cannot catch it); concurrent
  *first* builds of several solutions share `.adv/fsharp/artifacts` (the SDK/lib output); `Ctx` is
  not thread-safe. All inherited from the host.
- Tier 1: no views and only `lines` from the kit.
