# lang/fsharp, phase A (core, tier 1, guest of csharp)

## 2026-11-28 · lang/fsharp-A

### What was built
- `mise.fsharp.toml`: `dotnet = "10.0.403"` (mise core:dotnet, same pin as `mise.csharp.toml`).
- `sdk/fsharp/Adv.FSharp.fsproj` + `Directory.Build.props` (ArtifactsPath → `.adv/fsharp/artifacts`)
  + `src/Adv.fs`: `[<AutoOpen>] module Adv.FSharp` over the tier-1 C# host API. Public API: `run
  part1 part2`, `run1 part1`, `execute args p1 p2`, `runWith inv text p1 p2 out err`, `lines`,
  `text`, `notImplemented ()` / `todo msg` (inline, `NotImplementedException` → exit 3), `toPart`,
  `NoAnswerException`, `Ctx` extensions `Logf`/`Debugf`/`Warnf`. Parts are `Input -> Ctx -> 'a`;
  `Some`/`ValueSome`/`Ok` unwrapped; `None`/`ValueNone`/`()`/`Error e` → error (exit 1); `Error
  (e: exn)` re-raises `e`. Built without a PDB so error locations name user code.
- `sdk/fsharp/probe/main.fs.tmpl`, `sdk/fsharp/lang.toml` (tier 1, host csharp 10.0, t2 lite),
  `sdk/fsharp/GUIDE.md`.
- `templates/fsharp/`: `adv.toml.tmpl` (`["dotnet", "run", "--project", "solution.fsproj", "--"]`),
  `solution.fsproj.tmpl` (explicit Sdk.props/Sdk.targets imports so ArtifactsPath can be set
  first, to `{{sdk_rel}}/.adv/fsharp/solutions/{{event}}_{{year}}_{{day2}}_{{name_snake}}`;
  ProjectReferences to sdk/fsharp and lib/fsharp; Optimize + Tailcalls), `main.fs.tmpl`.
- `lib/fsharp/`: `User.fsproj` (assembly `User.FSharp`) + `Directory.Build.props` + `Helpers.fs`
  (`module User.Helpers`, `inline sum`).

### Wiring decision
Script-local `.fsproj` with ProjectReferences, not `dotnet fsi` + `#r`: fsi cannot reference a
project, so `#r` on a DLL would not rebuild when the SDK changes without an extra `dotnet build`
step every run; `dotnet run` does incremental builds of the whole graph, works at any depth via
`{{sdk_rel}}`, and with ArtifactsPath keeps all output under `.adv/`.

### Commands and outcomes
- `mise trust --all`, `MISE_ENV=fsharp mise install`: dotnet 10.0.403 already installed (shared
  with csharp). `dotnet --version` → 10.0.403.
- `dotnet build sdk/fsharp/Adv.FSharp.fsproj`: first failure, FS0039 `Printf.ikprintf` does not
  exist; switched `Logf` & co. to plain `Printf.kprintf`. Then clean. FSharp.Core 10.1.403 restored
  from the SDK's offline `library-packs`.
- `MISE_ENV=fsharp mise exec -- cargo xtask lang-check fsharp`: `13 passed, 0 failed, 3 skipped
  (above tier 1)` on the first run and again at the end.
- By hand in `solutions/lang-dev/fsharp/a/b/probe`: `dotnet run -- --part 1 < input.txt` → `3`,
  exit 0, 3.4 s (2.2 s warm, unchanged); part 2 ndjson: correct escapes and raw UTF-8 (`od -c`);
  `FAIL` → `part 1 threw Exception: probe failure (at main.fs:11)`, exit 1; `--part 3` → exit 2.
  Solution dir contains only adv.toml, main.fs, solution.fsproj.
- Temporarily edited `lib/fsharp/Helpers.fs` (`+ 1`): the next `dotnet run` rebuilt and logged
  `lib=7` (4.2 s). Reverted.
- Scratch (`solutions/lang-dev/fsharp/a/b/scratch`): F# `exception ProbeError of string * int` →
  `part 1 threw ProbeError: ProbeError ("bad thing", 7) (at main.fs:10)`; `invalidArg` →
  ArgumentException; `Ok 42` → 42; `Error "no path"` → `NoAnswerException: returned Error no
  path`; `Error (exn)` → that exception; `Some 5L` → 5; `None` → `returned None`; `()` → `returned
  () (missing result?)`; bigint 2^100 and 1.5 formatted correctly; 1,000,000-deep recursion ok;
  printfn → plain line; Debugf/Warnf levels correct; `todo "later"` → exit 3 `... not implemented
  yet: later (at main.fs:25)`. Compile error → printed on stdout by dotnet run, exit 1.
- First attempt had a PDB on Adv.FSharp: locations read `(at Adv.fs:75)`; fixed with
  `DebugType none` + `inline` notImplemented/todo. Remaining: `NoAnswerException` and a one-line
  `notImplemented` part report `(at Solution.cs:154)` (the host's frame).
- `git status --short --ignored`: only my paths untracked; output only under ignored `.adv/` and
  `solutions/lang-dev/`.

### Catalog corrections
- Effort for phase A: S (matches).
- Use the fsproj ProjectReference route, not fsi + `#r`: it rebuilds on SDK changes and is no slower
  (~2 s warm, ~4 s after an edit).
- ArtifactsPath in the solution's own project needs `<Project>` with explicit `Sdk.props` /
  `Sdk.targets` imports (it must precede Sdk.props); avoids a Directory.Build.props per solution.
- `Printf.ikprintf` does not exist in FSharp.Core 10; `kprintf` it is.
- A PDB on a wrapper library makes the host's "(at file:line)" point into the wrapper; build
  wrappers with `DebugType none` (relevant for VB.NET too).

### Requests for integration
- C# host: make the `hello` SDK name settable (e.g. a `Solution.SdkName` static, or a
  parameter), so guests can send `"sdk":"fsharp/0.1.0"`; today `Emitter.SdkName` is a `const`, so F#
  sends `csharp/0.1.0`.
- C# host: `Solution.Where()` should skip frames from the SDK's own sources (`Solution.cs`), so an
  exception with no user frame gets no location instead of `(at Solution.cs:154)`.
- None needed for `.gitignore` (output lives under `.adv/`).

### Known limitations
- `hello` names `csharp/0.1.0`; some error locations read `Solution.cs:154` (above).
- `Logf` formats even when logs are off.
- Inherited from the host: uncatchable stack overflow, shared SDK/lib output dir for concurrent
  first builds, `Ctx` not thread-safe. Tier 1 only (no views, kit = `lines`).
