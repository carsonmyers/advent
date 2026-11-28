# sdk/dart — guide
**Language version:** Dart 3.14 (developed and tested with 3.14.1 stable; toolchain in
[`mise.dart.toml`](../../mise.dart.toml)). Only `dart:` libraries are used; no pubspec, no
packages.

**Purpose / where it fits:** the Dart SDK for adv puzzle solutions. [`adv.dart`](adv.dart)
speaks the solution protocol of [`crates/adv-protocol/GUIDE.md`](../../crates/adv-protocol/GUIDE.md):
it parses flags and env, reads stdin, dispatches on the part and emits NDJSON. It is a port of the
Python SDK's tier 1 ([`sdk/python/adv/_invocation.py`](../python/adv/_invocation.py) and
`__init__.py`). Tier: **1** (protocol, logs, values, progress, input `lines` and friends). Views
(tier 2, planned `lite`) and the kit (tier 3) come later.

## Using it
```dart
import '../../../sdk/dart/adv.dart';      // the template writes the right {{sdk_rel}}
import '../../../lib/dart/user.dart';     // your own helpers (optional)

Object? part1(Input inp, Ctx ctx) {        // inp.text is the raw input
  final rows = inp.intRows();
  ctx.log('${rows.length} rows');
  ctx.value('first', rows.first);
  for (var i = 0; i < rows.length; i++) {
    ctx.progress(i + 1, total: rows.length);
  }
  ctx.debug(() => 'expensive: ${rows.map(sum).toList()}');   // closure only called if logging
  return sum(rows.map(sum));
}

Object? part2(Input inp, Ctx ctx) => throw UnimplementedError();

void main(List<String> args) => run(args, part1, part2);
```
By hand: `dart main.dart --part 1 < input.txt` prints only the answer (`--year`/`--day` default
to 0; logs go to stderr with `--verbosity 1`). adv runs
`dart main.dart --event aoc --year 2025 --day 3 --part 1 --verbosity 2 --format ndjson --input sample`.

A part returns anything (stringified with `toString()`), or a `Future` of it. `null` is an error
(exit 1, "missing return?"). `throw UnimplementedError()` (or omitting `part2`) exits 3. Any other
throw (`Exception`, `Error`, `StackOverflowError`, ...) is reported as an `error` message
`part N failed: <e> (at main.dart:12)` with the trace on stderr, exit 1. Bad flags exit 2.

## Import wiring (and why)
Solutions import the SDK and `lib/dart` with **relative paths** rendered from `{{sdk_rel}}`:
`import '{{sdk_rel}}/sdk/dart/adv.dart';`. Dart resolves relative imports against the importing
file, so this works at any depth, needs no `pubspec.yaml`, no `dart pub get`, no
`.dart_tool/package_config.json`, no env vars, and no OS path lists. The `[run]` command is
just `dart main.dart` (`dart <file>` compiles to kernel in memory and runs on the JIT, about
0.2 to 0.5 s of startup; nothing is written into the solution dir). A `package:` URI scheme would
need a package config per solution, which is what this avoids.

The template's `adv.toml` shows an optional AOT variant in a comment (`dart compile exe main.dart
-o main.exe` in `[build]`, `./main.exe` in `[run]`). The binary goes into the solution dir because
`dart compile exe` does not create missing output directories and adv has no shell to `mkdir`
`${ADV_ROOT}/.adv/dart/<key>`. The name `main.exe` works on every OS.

## Module map
| file | key items |
|---|---|
| [`adv.dart`](adv.dart) | the library: re-exports everything below |
| [`src/run.dart`](src/run.dart) | `run(args, part1, [part2])` (argv/env, stdin, exit), `runWith` (testable core, returns the exit code), `Part`, `exitOk`/`exitError`/`exitUsage`/`exitNotImplemented` |
| [`src/invocation.dart`](src/invocation.dart) | `Invocation` (`parse`, `toArgs`, `toEnv`, `ndjson`), `InvocationError` (a port of `invocation.rs`) |
| [`src/emit.dart`](src/emit.dart) | `Emitter` (buffering, 50 ms flush, gating, progress throttle, `sdkName`, `writeErr`), `encode` (compact JSON), `protocolVersion`, `sdkVersion` |
| [`src/ctx.dart`](src/ctx.dart) | `Ctx` (`log`/`trace`/`debug`/`info`/`warn`/`error`, `progress`, `value`, `frame`, `layout`, `flush`, `send`, `silent`, `verbosity`, `part`, `isSample`, `logging`, `viz`), `Layout` (`view`, `hsplit`, `vsplit`) |
| [`src/input.dart`](src/input.dart) | `Input` (`text` + methods), `lines`, `blocks`/`sections`, `words`, `chars`, `ints`, `uints`, `intRows` (KIT.md semantics) |
| [`probe/main.dart.tmpl`](probe/main.dart.tmpl) | the protocol probe (`sdk/spec/PROBE.md`) |
| [`test/sdk_test.dart`](test/sdk_test.dart) | protocol unit tests (plain `main`, no `package:test`) |

## Output details
- Every message is one compact JSON line from `dart:convert`'s `JsonEncoder` (non-ASCII is not
  escaped; control characters are). Values JSON can't hold are written with `toString()`: sets
  and iterables become lists, `BigInt` and records become strings, NaN/infinity become strings,
  objects with `toJson()` use it.
- Output is encoded to UTF-8 bytes by the SDK and written with `stdout.add`, so
  `stdout.encoding` (the console code page on Windows) never matters and no CRLF is added.
  stdout writes are synchronous in the Dart VM, so the 50 ms flush makes output appear while a
  part is still computing.
- stdin is read fully as bytes and decoded as UTF-8 with replacement; a BOM is dropped and CRs are
  kept (`lines` strips them).
- `frame`/`layout` already exist and are gated on verbosity >= 2 (ndjson), so solutions written
  now keep working when views arrive.

## Testing
- `MISE_ENV=dart mise exec -- cargo xtask lang-check dart` (the probe and the template stub).
- `MISE_ENV=dart mise exec -- dart sdk/dart/test/sdk_test.dart` (invocation, input, encoding,
  `runWith` in both formats, error paths).
- `MISE_ENV=dart mise exec -- dart analyze sdk/dart lib/dart` and
  `dart format -l 100 sdk/dart lib/dart`.

## Known limitations
- **Recursion depth.** The Dart VM has no option to enlarge an isolate's stack, and isolates
  can't be spawned with a custom stack size, so there is no big-stack thread. A trivial recursive
  function overflows at roughly 13,000 to 15,000 frames on the JIT (macOS arm64, 3.14.1) and
  about 50,000 to 100,000 when AOT-compiled. The overflow is reported cleanly
  (`part 1 failed: Stack Overflow`, exit 1). Use an explicit stack, or the AOT build, for deep
  searches.
- JIT startup is about 0.2 to 0.5 s per run (the source is recompiled each time).
- Integers are 64-bit (`int`); overflow wraps silently.
- No views yet (tier 2), no kit (tier 3).
