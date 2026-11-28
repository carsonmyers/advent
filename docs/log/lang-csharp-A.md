# lang/csharp, phase A (core, tier 1)

## 2026-11-28 · lang/csharp-A

### What was built
- `mise.csharp.toml`: `dotnet = "10.0.403"` (mise core:dotnet).
- `sdk/csharp/Adv.csproj`: a plain `net10.0` class library (assembly/namespace `Adv`, C# 14,
  nullable on, no PackageReference), so F#/VB.NET guests can reference the same project.
  `sdk/csharp/Directory.Build.props` sets `ArtifactsPath` to `.adv/csharp/artifacts` (gitignored)
  so no `bin/`/`obj/` appears in the source tree.
- `sdk/csharp/src/`: `Solution.cs` (`Solution.Run(part1, part2)`, `Execute`, `RunWith`, exit codes,
  1 GiB-stack worker thread, UTF-8 Console.Out/Error, invariant culture), `Invocation.cs` (port of
  `invocation.rs`), `Ctx.cs` (`Log`/levels/`LogsOn`/`Value`/`Progress`/`Flush`/`Send`),
  `Emitter.cs` (gating, 50 ms flush, 20 ms progress throttle, broken pipe), `Json.cs`
  (reflection-free compact encoder), `Input.cs`, `Kit.cs` (`Kit.Lines`).
- `sdk/csharp/probe/main.cs.tmpl`, `sdk/csharp/tests/selftest.cs` (38 unit checks),
  `sdk/csharp/lang.toml` (tier 1), `sdk/csharp/GUIDE.md`.
- `templates/csharp/`: `adv.toml.tmpl` (`["dotnet", "run", "main.cs", "--"]`), `main.cs.tmpl`
  (file-based app with `#:project {{sdk_rel}}/sdk/csharp/Adv.csproj` and
  `#:project {{sdk_rel}}/lib/csharp/User.csproj`).
- `lib/csharp/`: `User.csproj` + `Directory.Build.props` + `Helpers.cs` (`User.Helpers.Sum<T>`
  over `INumber<T>`).

### Commands and outcomes
- `mise ls-remote dotnet`: picked 10.0.403. `mise trust --all`, `MISE_ENV=csharp mise install`:
  installed in 50 s, `dotnet --info` shows SDK 10.0.403 / runtime 10.0.14.
- `dotnet build sdk/csharp/Adv.csproj`: first failure, CS1503 on `Raw(n.WriteTo)`
  (`JsonNode.WriteTo` has an optional options parameter, so the method group does not convert
  to `Action<Utf8JsonWriter>`); fixed with a lambda. Then 0 warnings, 0 errors.
- `MISE_ENV=csharp mise exec -- cargo xtask lang-check csharp`: `13 passed, 0 failed, 3 skipped
  (above tier 1)` on the first run and again at the end.
- By hand in `solutions/lang-dev/csharp/a/b/probe`: `dotnet run main.cs -- --part 1 < input.txt`
  prints `3`, exit 0 (about 2 s including `mise exec`). Part 2 in ndjson: correct escapes and raw
  UTF-8 bytes (checked with `od -c`). `--part 3` → exit 2, `--part x` → `adv: invalid value 'x'
  for --part`, exit 2. `FAIL` input → `error` message `part 1 threw InvalidOperationException:
  probe failure (at main.cs:15)`, stack on stderr, exit 1.
- Edited `lib/csharp/Helpers.cs` temporarily: the next cached run picked up the change
  (`lib=7`), so `#:project` references are rebuilt incrementally. Reverted.
- Scratch solution (`solutions/lang-dev/csharp/scratch`): `Console.WriteLine` interleaves as a
  plain line; dictionaries, tuples, NaN, BigInteger encode correctly; progress throttling sends
  first and last; 1,000,000-deep recursion succeeds; `NotImplementedException("todo later")` →
  exit 3 with the message. A compile error is printed by `dotnet run` on stdout, exit 1.
- `dotnet run sdk/csharp/tests/selftest.cs`: `38 passed, 0 failed`.
- `git status --short --ignored`: only my paths untracked; build output only under ignored
  `.adv/csharp/` and `solutions/lang-dev/`.

### Catalog corrections
- Effort for phase A: S (matches the catalog).
- The run command needs `--` (`dotnet run main.cs -- ...`), otherwise `dotnet run` eats
  `--verbosity`.
- Set `ArtifactsPath` in a `Directory.Build.props` next to each referenced .csproj, or `bin/`/`obj/`
  land in `sdk/` and `lib/`.
- Return type `object` for part methods: method groups returning `int` don't convert to
  `Func<…, object?>` (no boxing variance); lambdas are fine.
- Console.Out defaults to the OEM code page on Windows: replace it with a UTF-8 StreamWriter.
- For F#/VB guests: `Solution.Run(Func<Input, Ctx, object?>, Func<…>?)` and `Solution.RunWith`
  are plain static methods; `Kit` is `partial` for later phases.

### Requests for integration
- None required. Optional: `.gitignore` already covers `.adv/*`, where the build output goes.

### Known limitations
- Stack overflow kills the process without an `error` message (.NET cannot catch it).
- Concurrent first builds of several solutions share `.adv/csharp/artifacts` (the SDK/lib output).
- `Ctx` is not thread-safe.
