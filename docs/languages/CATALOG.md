# Language catalog

The languages adv could support, how much work each one is, and the order to add them in.
Run **`/add-language`** to see what's next and pick up to 3 languages to work on, or
`cargo xtask langs` for the bare status list.

**This file is yours to edit.** Reorder the priority list, delete lines, and add languages. A
language's *status* is never written here. It comes from `sdk/<id>/lang.toml` (`tier`), so
partly finished languages stay in the list, in their position, until they reach T3. The skill
removes a language once its run brings it to T3. It asks before removing any other T3 language
it finds, and offers to write a catalog row for any language that lacks one.

## Priority
An unordered list, one item per language: `* <id>` (= its `templates/<id>` / `sdk/<id>` directory
name), in the order to add them. Anything after the id (` — …`) is a note. Languages with a host
(→) need it at the same tier first. The skill adds the host to a run automatically, and the host
counts toward the limit of 3. Every language here should have a row in the catalog below.

* dart
* ruby
* erlang — host for elixir, gleam
* elixir — → erlang
* haskell
* ocaml
* java — host for kotlin, scala, groovy, clojure
* kotlin — → java
* cpp — header-only SDK
* julia
* lua
* zig
* nim
* c
* scala — → java
* clojure — → java (T1+T2 shared, own kit)
* swift
* racket
* uiua — array language; kit scoped down
* perl
* php
* gleam — → erlang
* bqn
* prolog
* crystal
* deno — → typescript (template-only)
* bun — → typescript (template-only)
* hy — → python (template-only)
* coconut — → python (template-only)
* groovy — → java
* d
* odin
* r
* raku
* janet
* fennel — → lua
* common-lisp
* scheme
* powershell
* fortran
* lean
* j
* apl
* k
* purescript
* koka
* tcl
* vbnet — → csharp
* awk
* bash
* haxe
* v
* ada
* pascal
* forth
* factor
* smalltalk
* elm
* roc
* unison
* cobol
* sql

## How to read the catalog
**Tiers** are the depth of support. Each is a separate phase in its own worktree, built by a
fresh agent (see [AGENT-BRIEF.md](AGENT-BRIEF.md)):
- **T1**: the template, `lib/<id>` wiring and the protocol SDK (`run(part1, part2)`, flags/env,
  NDJSON logs/values/answer/error). Checked by `cargo xtask lang-check`.
- **T2**: views (grid, map, graph, …) with the emitter. **T2-lite** skips the per-view shadows,
  so verbosity 2 sends every patch like 3 does. That's about a third less code, and only that
  language's v2 runs get slower.
- **T3**: the full kit ([sdk/spec/KIT.md](../../sdk/spec/KIT.md)) plus its conformance runner.

**Effort** per phase (T1 / T2 / T3):
- **S**: stdlib JSON, imports by flag or relative path, good Windows toolchain.
- **M**: one hurdle: hand-rolled JSON, a build step or launcher, a path-list separator, or a weak
  Windows toolchain.
- **L**: two or more hurdles, or a package manager or network is needed.
- **XL**: the kit fights the language (no generics, closures or hash maps; manual memory; array
  semantics), so T3 may be scoped down.
- **—**: shared with the host.

**JSON**: whether the stdlib can encode it (protocol) and parse it (the T3 conformance runner
only). "enc" means an encoder must be hand-rolled (~40 lines). "no" means the runner also needs a
hand-rolled parser (~150 lines).

**mise**: the registry backend (`mise registry <tool>`), as of mise 2026.11. Windows support is
only confirmed once an agent has installed the toolchain (✓). "none" means use `github:<org>/<repo>`
if the project publishes Windows release assets, else install into `.tools/<id>/` (see the brief).

**Popularity**: ●●● mainstream, ●● established niche, ● experimental or esoteric. This is a guess at
how often the language shows up in Advent of Code and other puzzle communities.

Original SDKs, for reference: Rust, Go, Python and TypeScript are all at T3 with full T2.

## Catalog

### .NET
| id | language | runtime / host | pop | mise | import wiring | JSON | effort | notes |
|---|---|---|---|---|---|---|---|---|
| csharp | C# | .NET; **host** | ●●● | core:dotnet ✓ | .NET 10 file-based app: `dotnet run main.cs --` with `#:project <sdk_rel>/sdk/csharp/Adv.csproj` | yes | S / M / M | System has .NET 8, so pin 10 in mise. The first run is a compile; later cached runs take ~1.5–2 s. Library build output goes to `.adv/csharp/artifacts` via `Directory.Build.props`. |
| fsharp | F# | .NET → csharp | ●● | core:dotnet ✓ | a per-solution `solution.fsproj` with ProjectReferences to `sdk/fsharp/Adv.FSharp.fsproj` (→ Adv.csproj) and `lib/fsharp`; `dotnet run --project solution.fsproj --` (fsi + `#r` doesn't rebuild when the SDK changes) | yes | S / S / S | The kit is an F# module facade over the C# kit (pipelines, options). Runs take ~2 s cached, ~4 s after an edit. |
| vbnet | VB.NET | .NET → csharp | ● | core:dotnet | `.vbproj` with ProjectReference; `dotnet run` | yes | M / — / S | No script mode, so it needs a tiny project file per solution. |

### JVM
| id | language | runtime / host | pop | mise | import wiring | JSON | effort | notes |
|---|---|---|---|---|---|---|---|---|
| java | Java | JVM; **host** | ●●● | core:java | A self-hosted `Build.java` launcher (single-file source mode) compiles the SDK + `lib/java` into `.adv/jvm/` and runs the solution, avoiding the `:`/`;` classpath separator in TOML | no | M / M / L | Hand-rolled JSON. Generics are verbose but fine. |
| kotlin | Kotlin | JVM → java | ●●● | github:JetBrains/kotlin | `kotlinc` against `.adv/jvm/` SDK classes (via the Java launcher) | — | S / — / S | Kit facade: extension functions, `Sequence`, data classes. kotlinc is slow (~3 s). |
| scala | Scala 3 | JVM → java | ●● | vfox:scala (+ github:VirtusLab/scala-cli) | scala-cli `//> using jar` / `//> using file` directives | — | S / — / M | Kit facade over Java collections, or partly its own. |
| groovy | Groovy | JVM → java | ● | vfox:groovy | `groovy -cp` (one path; the launcher adds lib) | — | S / — / S | Dynamic. The facade is mostly optional. |
| clojure | Clojure | JVM → java (T1+T2) | ●● | vfox:clojure | `clojure -Sdeps` with `:paths`, or `java -cp clojure.jar` via the launcher | — | M / — / M | Own kit (persistent data fights Java's mutable collections). Babashka is the alternative (fast startup, no Java SDK). |

### JS runtimes
| id | language | runtime / host | pop | mise | import wiring | JSON | effort | notes |
|---|---|---|---|---|---|---|---|---|
| javascript | JavaScript | Node → typescript | ●●● | core:node ✓ | `import … from "<sdk_rel>/sdk/typescript/adv.ts"` (Node strips types in imported `.ts`) | yes | S / S / S | Template, probe and a plain-JS conformance runner; no facade. Needs `"type": "module"` in the solution's package.json. |
| deno | TypeScript (Deno) | Deno → typescript | ●● | core:deno | the same relative imports; `deno run` | yes | S / — / — | Template variant. Check Deno's handling of the SDK's `node:` imports. |
| bun | TypeScript (Bun) | Bun → typescript | ●● | core:bun | the same relative imports; `bun main.ts` | yes | S / — / — | Template variant. |
| purescript | PureScript | JS → typescript (FFI) | ● | github:purescript/purescript | spago + FFI bindings to the TS SDK | yes | L / L / L | Typed FFI for every kit function. spago needs network on the first build. |
| coffeescript | CoffeeScript | JS → typescript | ● | none (npm) | `coffee` from a local npm install; imports the compiled JS | yes | M / — / — | Needs an npm package, so network once. Low value. |
| elm | Elm | browser only | ● | github:elm/compiler | — | — | XL | No stdin/stdout on Node without ports. Probably not viable. |

### BEAM
| id | language | runtime / host | pop | mise | import wiring | JSON | effort | notes |
|---|---|---|---|---|---|---|---|---|
| erlang | Erlang | OTP; **host** | ●● | core:erlang (macOS ✓; Windows unverified) | `[build]` `escript <sdk_rel>/sdk/erlang/build.escript` (lock `erlang`) compiles SDK + `lib/erlang` into `.adv/erlang/lib/{adv,user}/ebin` (an OTP lib dir); `escript main.erl` with `%%! -pa ...` on line 2 | yes (OTP 27 `json`) | S–M / M / M | Tier 3 (T2 lite). Kit Grid is `adv_grid2d` (`adv_grid` is the view). OTP 29.1.3 pinned, min 27. Guests load `-pa <root>/.adv/erlang/lib/adv/ebin` (or `ERL_LIBS`) and pass `%{sdk: "<guest>/0.1.0"}` to `adv:run/4`. User lib module can't be named `user` (OTP). |
| elixir | Elixir | OTP → erlang | ●●● | core:elixir (macOS ✓; Windows unverified) | `[build]` `elixir <sdk_rel>/sdk/elixir/build.exs` (lock `erlang`; runs the host's build.escript, then compiles sdk/elixir + lib/elixir into `.adv/elixir/{sdk,user}/ebin`); `elixir -pa <erlang adv ebin> -pa <elixir sdk ebin> -pa <user ebin> main.exs` | yes (1.18 `JSON`) | S / S / S | Tier 3 (T2 lite via host). Pin the `-otp-NN` build matching the host OTP (1.20.5-otp-29). `Adv` wraps `:adv` (sdk `elixir/0.1.0`); `use Adv.Kit` gives the pipe-friendly kit facade. |
| gleam | Gleam | OTP → erlang | ●● | aqua:gleam-lang/gleam | `gleam.toml` path dependency; `@external` declarations to the Erlang SDK | — | M / M / L | `gleam_stdlib` comes from hex (network once). Typed externals for every kit function. |

### C family and systems
| id | language | runtime / host | pop | mise | import wiring | JSON | effort | notes |
|---|---|---|---|---|---|---|---|---|
| cpp | C++ | native | ●●● | none (system g++ 13 / MSVC) | header-only `adv.hpp`; `[build]` `g++ -std=c++20 -O2 -I<sdk>` into `.adv/bin/`; run that path | enc / no | M / M / L | Check that the runner finds the extensionless path + `.exe` on Windows. |
| c | C | native | ●● | none (system gcc) | `-I` + compiling the SDK's `.c` files in `[build]` | no | M / L / XL | No generics: the kit is limited to int/char grids, intrusive hash maps, and callbacks with `void*`. |
| zig | Zig | native | ●● | core:zig | `zig run main.zig --dep adv -Madv=<sdk>/adv.zig` | yes (std.json) | M / L / XL | The language changes every release, so pin the version. Allocators make the kit verbose. |
| nim | Nim | native (via C) | ●● | http:nim | `nim r --path:<sdk> --hints:off main.nim` | yes (std/json) | S / M / M | Needs a C compiler (mingw is present). |
| d | D | native | ● | github:ldc-developers/ldc | `rdmd -I<sdk>` / `ldc2 -i -I<sdk>` | yes (std.json) | S / M / M | |
| odin | Odin | native | ● | github:odin-lang/Odin | `odin run . -collection:adv=<sdk>` | yes (core:encoding/json) | M / M / L | Odin on Windows needs MSVC link tools. |
| v | V | native | ● | vfox:v | `v run` with a relative module path | yes | M / M / M | The language is still unstable. |
| swift | Swift | native | ●● | core:swift | `swiftc` with the SDK as one file (no glob in TOML), or a SwiftPM path package | yes (Foundation) | M / M / L | The Windows toolchain is heavy (needs VS build tools). |
| crystal | Crystal | native | ● | github:crystal-lang/crystal | relative `require "<sdk_rel>/sdk/crystal/adv"` | yes | S / M / M | Windows support is still marked preview. |
| fortran | Fortran | native | ● | none (gfortran via winlibs?) | `gfortran -I` + SDK modules in `[build]` | no | M / L / XL | String handling is painful. T3 scoped down. |
| ada | Ada | native | ● | none (alire) | an `alr` project with a path dependency | no | L / L / XL | |
| pascal | Free Pascal | native | ● | none | `fpc -Fu<sdk>` | partial (fpjson) | M / M / L | |
| cobol | COBOL | native | ● | none (GnuCOBOL) | `cobc -x -I` | no | L / XL / XL | Novelty. T1 only is reasonable. |

### ML and typed functional
| id | language | runtime / host | pop | mise | import wiring | JSON | effort | notes |
|---|---|---|---|---|---|---|---|---|
| haskell | Haskell | GHC | ●●● | conda:ghc / aqua:ghcup | `[build]` `ghc -O2 -i<sdk> -i<lib> -outputdir .adv/ghc/<name>`; only boot packages (containers, bytestring, text) | no | M / L / L | No aeson in the boot packages, so JSON is hand-rolled. The view API takes careful typing. |
| ocaml | OCaml | native | ●● | github:ocaml/opam (no core:ocaml) | `ocamlfind ocamlopt -I <sdk>` in `[build]`, or toplevel `#directory`/`#use` | no | L / L / L | Windows opam 2.2+ works but is slow to set up. |
| lean | Lean 4 | native | ● | none (github:leanprover/elan) | `lake` path dependency | yes (Lean.Json) | M / M / L | Growing in AoC. lake builds are slow the first time. |
| koka | Koka | native | ● | github:koka-lang/koka | `koka -i<sdk>` | no | M / L / L | |
| roc | Roc | native | ● | none | platform-based I/O; the SDK would be a platform | — | XL | Pre-1.0 and breaking often. Not yet. |
| unison | Unison | UCM | ● | github:unisonweb/unison | codebase manager, not files | — | XL | Doesn't fit the files-on-disk model. |
| coconut | Coconut | Python → python | ● | pipx:coconut (not in the registry) | a Python superset, so `from adv import run` works with the Python template's `PYTHONPATH`; `[build]` `coconut main.coco <out dir>` then `[run]` `python <out>/main.py` (`coconut-run main.coco` recompiles every run) | — | S / — / — | Template only. Needs a pip/pipx install (network once). Keep the compiled `.py` out of the solution dir, or exclude it in `[watch]`. |
| idris | Idris 2 | native | ● | none | `idris2 -p`, `--source-dir` | no | L / L / XL | |

### Lisps
| id | language | runtime / host | pop | mise | import wiring | JSON | effort | notes |
|---|---|---|---|---|---|---|---|---|
| racket | Racket | Racket VM | ●● | aqua:racket/racket/minimal | relative `(require "<sdk_rel>/sdk/racket/adv.rkt")` | yes (json lib) | S / M / M | |
| common-lisp | Common Lisp (SBCL) | native | ●● | none | `sbcl --script main.lisp` with `(load (merge-pathnames …))` | no | M / M / M | |
| scheme | Scheme (Chez / CHICKEN) | native | ● | vfox:chezscheme, vfox:chicken | `(load "<sdk_rel>/…")` | no | M / M / L | Pick one implementation. Chez is the fastest. |
| janet | Janet | native VM | ● | github:janet-lang/janet | `(import "<sdk_rel>/sdk/janet/adv")` | no (spork/json is a package) | M / M / M | |
| fennel | Fennel | Lua → lua | ● | none (single-file fennel.lua) | `fennel --add-package-path` | — | S / — / S | Facade over the Lua SDK. |
| hy | Hy | Python → python | ● | none (pip) | `import adv` like Python | — | S / — / — | Template only. Needs `pip install hy` (network once). |
| clojure | (see JVM) | | | | | | | |

### Scripting
| id | language | runtime / host | pop | mise | import wiring | JSON | effort | notes |
|---|---|---|---|---|---|---|---|---|
| ruby | Ruby | CRuby | ●●● | core:ruby | `ruby -I<sdk> main.rb`; the SDK adds `lib/ruby` to `$LOAD_PATH` | yes | S / M / M | |
| perl | Perl 5 | perl | ●● | aqua:skaji/relocatable-perl | `perl -I<sdk> main.pl` | yes (JSON::PP core) | S / M / M | Git's perl is on PATH but is minimal; pin a real one. |
| raku | Raku | Rakudo | ● | none | `raku -I<sdk> main.raku` | no (JSON::Fast is a module) | M / M / M | Slow startup. |
| php | PHP | php-cli | ●● | vfox:php | `require __DIR__ . '/<sdk_rel>/sdk/php/adv.php'` | yes | S / M / M | |
| lua | Lua 5.4 | lua | ●● | vfox:lua | `LUA_PATH="${ADV_ROOT}/sdk/lua/?.lua;${ADV_ROOT}/lib/lua/?.lua;;"` (`;` on every OS) | no | M / M / M | Integer vs float subtype. Recursion is fine. |
| dart | Dart | Dart VM (JIT) | ●● | http:dart (macOS ✓; Windows unverified) | relative `import '<sdk_rel>/sdk/dart/adv.dart';`; `dart main.dart` (no pubspec needed for path imports). Optional `[build]` `dart compile exe main.dart -o main.exe` in the solution dir (`-o` won't create `.adv/...`) | yes (dart:convert) | S / S / S | Tier 3 (T2 lite). Typed, with generics, records and pattern matching, so the kit ports well. JIT startup ~0.2 s. No big-stack option: JIT overflows at ~13–15k frames, AOT ~50–100k. SDK writes UTF-8 bytes via `stdout.add`. |
| julia | Julia | JIT | ●● | http:julia | `include("<sdk_rel>/sdk/julia/Adv.jl")` | no (JSON3 is a package) | M / M / M | 1–3 s JIT latency per run. Avoid Pkg entirely. |
| r | R | Rscript | ● | none | `source()` relative to the script | no (jsonlite is a package) | M / M / L | |
| tcl | Tcl | tclsh | ● | none | `source [file join [file dirname [info script]] …]` | no | M / M / L | |
| powershell | PowerShell 7 | pwsh | ● | aqua:PowerShell/PowerShell | `. "$PSScriptRoot/<sdk_rel>/sdk/powershell/Adv.ps1"` | yes | S / M / L | Slow loops. T3 is doable but slow. |
| bash | Bash | Git Bash / bash | ● | none | `source "$(dirname "$0")/<sdk_rel>/sdk/bash/adv.sh"` | no | M / L / XL | Novelty. T1 only is reasonable. |
| awk | AWK (gawk) | gawk | ● | none | `gawk -i <sdk>/adv.awk -f main.awk` | no | M / XL / XL | Novelty. T1 only. |

### Array languages
| id | language | runtime / host | pop | mise | import wiring | JSON | effort | notes |
|---|---|---|---|---|---|---|---|---|
| uiua | Uiua | native | ●● | none (github:uiua-lang/uiua) | `~ "<sdk_rel>/sdk/uiua/adv.ua"` | yes (`json`) | M / L / XL | Popular in AoC. The kit should be scoped to idiomatic array helpers. |
| bqn | BQN (CBQN) | native | ● | none | `•Import "<sdk_rel>/sdk/bqn/adv.bqn"` | no | M / L / XL | CBQN has no official Windows build (MSYS2/WSL). |
| j | J | jconsole | ● | none | `load '<sdk_rel>/sdk/j/adv.ijs'` | addon | M / L / XL | |
| apl | APL (Dyalog) | Dyalog | ● | none | `⎕FIX` / `]link` | yes (`⎕JSON`) | M / L / XL | Free for non-commercial use only; check the license. |
| k | K (ngn/k) | native | ● | none | `\l <sdk>/adv.k` | no | M / XL / XL | No Windows build. |

### Logic, stack and other
| id | language | runtime / host | pop | mise | import wiring | JSON | effort | notes |
|---|---|---|---|---|---|---|---|---|
| prolog | Prolog (SWI) | swipl | ●● | none (Windows installer) | `:- use_module('<sdk_rel>/sdk/prolog/adv')` | yes (library(http/json)) | M / M / L | |
| forth | Forth (gforth) | gforth | ● | none | `include <sdk>/adv.fs` | no | L / XL / XL | Novelty. |
| factor | Factor | VM | ● | none | vocab roots | yes | L / L / L | |
| smalltalk | Smalltalk (Pharo) | image | ● | none | an image, not files | — | XL | Doesn't fit the files-on-disk model well. |
| haxe | Haxe | → many targets | ● | github:HaxeFoundation/haxe | `haxe -cp <sdk> --run Main` (interp target) | yes (haxe.Json) | M / M / M | |
| sql | SQL (SQLite) | sqlite3 | ● | conda:sqlite | `.read` the SDK views | yes (json1) | L / XL / XL | A novelty for some days. T1 only. |
| mojo | Mojo | native | ● | none | — | — | XL | No Windows support. |
| moonbit | MoonBit | native/wasm | ● | none | `moon` path deps | — | L | Pre-1.0. |
| pony | Pony | native | ● | none | `ponyc` path | no | L / L / XL | |
| inko | Inko | native | ● | none | — | — | L | No Windows support. |
| hare | Hare | native | ● | none | — | — | — | No Windows support. Not viable here. |
| carbon | Carbon | — | ● | none | — | — | — | No usable compiler yet. |
| nix | Nix | nix | ● | none | — | — | — | No Windows support (WSL only). |

## Corrections log
Agents report their real effort, gotchas and versions here, one line per finding, at merge time:
`- <id> (<phase>, <date>): <finding>`.

- elixir (C, 2026-11-28): effort S as estimated; conformance 92/92 through the `Adv.Kit` facade (host `undefined` → `nil`, `?` predicates, keyword opts; kit Grid is `Adv.Grid2D`). `Kernel.ParallelCompiler.require/2` fails when one file `use`s a module from another (use `compile/2`); an `.exs` that `import`s an SDK module must load the SDK in an earlier top-level expression.
- erlang (C, 2026-11-28): effort M as estimated; conformance 92/92 on the first run (also on OTP 27.3). OTP `json` + `re` cover the runner, `ints` and `parse`. Immutable kit: mutators return the new value; union-find by size without path compression. Erlang term order compares `{X,Y}` by X, so the kit sorts row-major explicitly. `adv_emit` now encodes `nil`/`undefined` as null (elixir-B request).
- elixir (B, 2026-11-28): effort S as estimated; wrappers only (emitter stays in the host). The host encodes Elixir `nil` as `"nil"` and reads a keyword list as a title, so the guest normalises values and converts opts to maps. `alias Adv.Map`/`Adv.Code` shadow Elixir's `Map`/`Code`.
- dart (C, 2026-11-28): effort S vs. M; conformance 92/92 on the first run, runner via dart:convert (records converted). Kit `Point` clashes with `dart:math`'s and the non-`dart:` import wins silently (`import 'dart:math' hide Point;`). No overloading: `Grid` has `(x, y)` methods plus `...At(Point)` twins. Memoized recursion overflows past ~5k levels on the JIT.
- erlang (B, 2026-11-28): effort M as estimated (full shadows would be L); output matches Python message-for-message at v3; 1M grid sets at v3 take 0.6 s. View state lives in the part process's dictionary, so view calls from other processes are ignored.
- erlang (B, 2026-11-28): handle-first functions and builders returning the handle make the raw `:adv_*` API pipe-friendly in Elixir. Gotchas: `fun name/1` on an `-import`ed function doesn't compile (use `fun mod:name/1`); a local `node/1` clashes with the auto-imported BIF.
- elixir (A, 2026-11-28): effort S as estimated; core:elixir 1.20.5-otp-29 installs in ~1 s (macOS arm64; Windows not yet verified). Pin the `-otp-NN` build matching the host's OTP.
- elixir (A, 2026-11-28): `[build]` holds one command, so `build.exs` runs the host's `build.escript` itself (lock `erlang`, since it writes the Erlang cache). `import Adv.Input` fails at compile time when the cache is missing, before `Adv.run` can print its hint.
- dart (B, 2026-11-28): effort S vs. M (records + patterns keep shape normalisation short); 1M grid sets: 974 ms at v2, 2 ms at v1. Dart can't mix optional positional and named params (initial data positional, `title:` named); chaining builders need self-typed `View<V extends View<V>>`.
- erlang (A, 2026-11-28): effort S–M vs. M; OTP 29.1.3 via core:erlang is a precompiled tarball (~5 s, macOS arm64; Windows not yet verified). Also works on OTP 27.3.
- erlang (A, 2026-11-28): escript reads `%%!` flags only from line 2 (3 after a shebang); `-pa` silently drops missing dirs, so running before the first build fails with `undefined function adv:run/3`.
- erlang (A, 2026-11-28): set stdio to latin1 + binary and write pre-encoded UTF-8 (else double encoding); non-ASCII binary literals need `/utf8`, format with `~ts`. `user` is an OTP module name. OTP 29 deprecates `catch Expr`. No big stack needed (BEAM stacks grow on the heap).
- dart (A, 2026-11-28): effort S as estimated; Dart 3.14.1 via `http:dart` installs in ~13 s (macOS arm64; Windows not yet verified). vfox isn't needed.
- dart (A, 2026-11-28): `dart compile exe -o` doesn't create missing directories, so an AOT build can't target `.adv/dart/<key>`; the template comment builds `main.exe` in the solution dir.
- dart (A, 2026-11-28): no stack-size flag; recursion overflows at ~13–15k frames on the JIT, ~50–100k AOT (reported cleanly). JIT startup ~0.2 s. Pipe writes are synchronous, so buffered output streams during a long part.
- csharp (C, 2026-11-28): effort M as estimated; kit as static `partial class Kit` (`using static Adv.Kit;` / F# `open type Adv.Kit`), conformance 92/92 via a file-based `conformance.cs`.
- csharp (C, 2026-11-28): several file-based apps in one dir share `ArtifactsPath` bin/obj and `dotnet run` can run the wrong build: key `ArtifactsPath` on `$(MSBuildProjectName)`.
- csharp (C, 2026-11-28): unconstrained `T?` isn't nullable for value types: `Grid.Get` takes a fallback (+ `TryGet`), search costs are `struct, INumber<T>`. Use `StringComparer.Ordinal` for the spec's natural string order (default comparer is culture-dependent).
- csharp (C, 2026-11-28): the encoder now writes generic `IDictionary`/`IReadOnlyDictionary` (F# `Map`, `dict`) as JSON objects (fsharp-B request).
- csharp (B, 2026-11-28): effort S–M vs. M: the Python shadows port almost line for line; update typed shadows directly (no op dicts) so verbosity 2 stays cheap. .NET 9+ `OrderedDictionary<K,V>` gives Python's dict ordering. Don't name a helper `JsonObject` (clashes with System.Text.Json.Nodes).
- csharp (B, 2026-11-28): guest hooks: `Emitter.SdkName` is settable (default `csharp/0.1.0`); the "(at file:line)" locator skips the SDK's own `src` frames.
- csharp (A, 2026-11-28): effort S as estimated; .NET SDK 10.0.403 via core:dotnet installs cleanly on Windows (~50 s).
- csharp (A, 2026-11-28): the manifest needs `dotnet run main.cs --`: without `--`, dotnet takes adv's `--verbosity` for itself.
- csharp (A, 2026-11-28): `ArtifactsPath` only works in a `Directory.Build.props` next to each referenced .csproj, not in the .csproj.
- csharp (A, 2026-11-28): part methods must return `object` (a method group returning `int` doesn't convert to `Func<…, object?>`); lambdas are fine.
- csharp (A, 2026-11-28): the Windows console defaults to the OEM code page, so the SDK installs its own UTF-8 stdout/stderr writers.
- csharp (A, 2026-11-28): a real StackOverflow kills the process without an `error` message (uncatchable in .NET); parts run on a 1 GiB-stack thread.
- fsharp (C, 2026-11-28): effort S as estimated (~400 lines facade + ~250 runner); conformance 92/92 through the facade via `sdk/fsharp/conformance/Conformance.fsproj`.
- fsharp (C, 2026-11-28): an F# module may share a name with a host C# type (`Grid`, `Point`, `Dir`, `Viz`); use `ModuleSuffix`. Accepting `Input` or `string` in let-bound functions needs an inline SRTP witness; neighbor callbacks need `'T -> #seq<'T>` (F# function types aren't covariant). `JsonObject.TryGetPropertyValue` needs an explicit byref call.
- fsharp (B, 2026-11-28): effort S (catalog "—"): ~125 lines of facade; no own emitter, so t2 is effectively `full` via the host. F# method calls do no variance/tuple conversion: `(x, y)` lists, `char[][]` etc. fail with FS0041 against value-tuple / `IEnumerable<IEnumerable<T>>` APIs, so add extension-member overloads (they overload cleanly with host methods).
- fsharp (A, 2026-11-28): effort S as estimated; same dotnet 10.0.403 as csharp; FSharp.Core comes from the SDK's offline library-packs (no network).
- fsharp (A, 2026-11-28): use a project file, not `dotnet fsi` + `#r`: fsi can't reference a project, so the DLL wouldn't rebuild on SDK edits.
- fsharp (A, 2026-11-28): to put a solution project's own bin/obj under `.adv/`, set `ArtifactsPath` before explicit `Sdk.props`/`Sdk.targets` imports (not `<Project Sdk=…>`).
- fsharp (A, 2026-11-28): build guest wrapper libraries with `DebugType=none` so the host's "(at file:line)" names the user's line, not the wrapper (applies to vbnet too). `Printf.ikprintf` doesn't exist in FSharp.Core 10; use `kprintf`.
- javascript (A, 2026-11-28): effort S as estimated; Node 25.9.0 via core:node installs cleanly on Windows.
- javascript (A, 2026-11-28): a plain `.js` main can import the host's `.ts` SDK directly (Node ≥ 23.6 strips types); the solution dir needs `"type": "module"` (package.json) or a `.mjs` main.
- javascript (A, 2026-11-28): the TS host has no way to override the `hello` SDK name, so guests report `typescript/0.1`. Harmless (nothing checks it); an optional `sdk` field in `RunOptions` would fix it.
- javascript (B, 2026-11-28): effort S (catalog "—"): the host's view API works unchanged from JS; T2 is just the probe step + lang.toml. Same for any TS-hosted guest.
- javascript (C, 2026-11-28): effort S (catalog "—"): no facade; a plain-JS conformance runner over `kit.ts` (92/92). A `.js` runner under `sdk/<id>/` needs its own `package.json` with `"type": "module"`.
- javascript (follow-up, 2026-11-28): the TS host now takes `run(p1, p2, { sdk })` and names a `.js` main `javascript/0.1.0`; lang-check enforces `<id>/` in `hello`.
- csharp/fsharp (follow-up, 2026-11-28): templates build with `dotnet build` under manifest `lock = "dotnet"` and run `--no-build --`: no more shared-output collisions, ~3 s faster runs.
- javascript (A, 2026-11-28): a `jsconfig.json` with `allowImportingTsExtensions` gives editor completions from the `.ts` SDK.
