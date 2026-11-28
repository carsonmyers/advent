# lang/dart, phase A

## 2026-11-28 · lang/dart-A

### What was built
- `mise.dart.toml`: `dart = "3.14.1"` (mise picked the `http:dart` backend: official
  `dartsdk-macos-arm64-release.zip`).
- `sdk/dart/`: `adv.dart` (library, re-exports `src/`), `src/run.dart` (`run(args, part1,
  [part2])`, `runWith`, exit-code constants), `src/invocation.dart` (`Invocation.parse`, Rust
  rules), `src/emit.dart` (`Emitter`: buffering + 50 ms flush, gating, progress throttle, UTF-8
  bytes via `stdout.add`; `encode`), `src/ctx.dart` (`Ctx` log levels/progress/value/frame/layout,
  lazy `String Function()` messages; `Layout`), `src/input.dart` (`Input` + `lines`, `blocks`/
  `sections`, `words`, `chars`, `ints`, `uints`, `intRows`), `probe/main.dart.tmpl`,
  `test/sdk_test.dart` (32 checks, no `package:test`), `lang.toml` (tier 1), `GUIDE.md`.
- `templates/dart/`: `adv.toml.tmpl` (`run = ["dart", "main.dart"]`, no build; commented AOT
  variant), `main.dart.tmpl` (relative `import '{{sdk_rel}}/sdk/dart/adv.dart';`, cheat-sheet,
  part1 counts lines, part2 throws `UnimplementedError`).
- `lib/dart/user.dart`: `sum(Iterable<int>)`.
- Wiring: relative imports from `{{sdk_rel}}`; no pubspec, no env, works at any depth.

### Commands and outcomes
- `mise trust --all`; `MISE_ENV=dart mise install`: dart 3.14.1 installed in 12.6 s.
- Checked that Dart stdout writes to a pipe are synchronous (a line written before a 2 s busy
  loop arrived 2 s before the next one), so buffered output does stream during a long part.
- `MISE_ENV=dart mise exec -- cargo xtask lang-check dart`:
  `13 passed, 0 failed, 3 skipped (above tier 1)` (first run and final run).
- `dart analyze sdk/dart lib/dart`: one warning in the test (`on T` with nullable `T`), fixed
  (`T extends Object`); then no issues. `dart format -l 100` applied.
- `dart sdk/dart/test/sdk_test.dart`: `32/32 checks passed`.
- Manual run in `solutions/lang-dev/dart/a/b/probe`: `dart main.dart --part 1 < input.txt` with
  CRLF input printed `2`, exit 0; part 2 at verbosity 1 printed the escape string to stderr (log)
  and stdout (answer); ndjson v1 gave hello/log/value/log/answer; `FAIL` input gave the error
  message `part 1 failed: Exception: probe failure (at main.dart:10)`, exit 1; `--part x` exit 2.
- Rendered template stub by hand: part 1 on `x\ny\nz\n` answered `3`; part 2 printed
  `error: part 2 is not implemented yet (at main.dart:27)`, exit 3. (First attempt used the wrong
  `../` depth: my mistake.)
- Recursion: a trivial recursive function works at depth 13,000 and overflows at 15,000 on the
  JIT; AOT (`dart compile exe`) works at 50,000 and overflows at 100,000. Reported cleanly as
  `part 1 failed: Stack Overflow`. No VM flag sets the stack size (`dart --help --verbose`).
- `dart compile exe main.dart -o ${ADV_ROOT}/.adv/dart/<key>/main` failed: the output directory
  must exist. `-o main.exe` in the solution dir works (also on macOS), so the template's comment
  shows that variant.
- Startup: `dart main.dart` on the stub took about 0.2 s wall.

### Catalog corrections
- Effort S, as estimated. Backend: `http:dart` works on macOS arm64 (vfox not needed).
- Gotcha: `dart compile exe -o` doesn't create directories, so `.adv/dart/<key>` needs a
  pre-existing dir; use `-o main.exe` in the solution dir instead.
- Gotcha: no big stack: about 13k frames on the JIT, ~50k+ AOT.
- JIT startup is ~0.2 s here, better than the catalog's 0.5 s.
- Encoding: write `utf8.encode(...)` bytes with `stdout.add` rather than relying on
  `stdout.encoding`.

### Requests for integration
- None required. Optional: if adv ever supports creating a build output dir (or a `mkdir` step),
  the AOT recipe could move to `${ADV_ROOT}/.adv/dart/<key>`.
- Windows not verified on this machine (macOS arm64); the code avoids `stdout.encoding`, CRLF
  translation and path lists, but a Windows run of `lang-check dart` is still worth doing.

### Known limitations
- Recursion depth (above). No views (T2) or kit (T3) yet. `BigInt` and records in `value` are
  sent as strings.
