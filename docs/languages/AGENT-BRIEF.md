# Language agent brief

You are adding support for **one programming language** to *adv*, a puzzle-solving companion
(Advent of Code first). You work in an isolated git worktree. Several agents run in parallel on
other languages, so stick to the paths you own.

**You do not need to understand adv itself.** A solution is a standalone program. adv starts it
with a few flags, writes the puzzle input to its stdin, and reads its stdout line by line. Your
job is to make writing such programs pleasant in your language: a project template, an SDK that
speaks the protocol, and (by tier 3) a utility kit. Everything you need is in the reading list
below. Don't read the Rust crates under `crates/` or `apps/`: the harness tells you whether your
work integrates.

The integrator fills in these values when starting you:

| | |
|---|---|
| language id | `{{ID}}` (the directory name under `templates/`, `sdk/` and `lib/`) |
| display name | {{DISPLAY}} |
| phase | {{PHASE}}: **A** core (→ T1), **B** views (→ T2), **C** kit (→ T3) |
| current tier | {{TIER}} |
| T2 style | {{T2}} (`full` or `lite`; see phase B) |
| host | {{HOST}} (empty, or the language whose SDK this one reuses; see "Guests") |
| catalog notes | {{NOTES}} |

## Rules
1. **Paths you own.** Create or modify only:
   - phase A: `mise.{{ID}}.toml`, `templates/{{ID}}/`, `lib/{{ID}}/`, `sdk/{{ID}}/`
   - phase B: `sdk/{{ID}}/` (view and emitter code; probe; GUIDE; lang.toml `tier`/`t2`)
   - phase C: `sdk/{{ID}}/` (kit and conformance runner; GUIDE; lang.toml `tier`/`conformance`)
   - always: `docs/log/lang-{{ID}}-{{PHASE}}.md` (your log), and scratch files under
     `solutions/lang-dev/{{ID}}/` (gitignored: put any test solutions you make there).

   Never edit other languages, `crates/`, `apps/`, `xtask/`, `docs/languages/*`, `README.md`,
   `ARCHITECTURE.md`, `.gitignore`, `Cargo.*` or the specs under `sdk/spec/`. If you need a change
   there (a spec ambiguity, a harness bug, a missing `SKIP_COPY` entry, a `.gitignore` line), **don't
   make it**. List it under "Requests for integration" in your report, and work around it if you can.
2. **Standard library only.** The SDK, kit and template must not need third-party packages or
   network access at solve time. Hand-roll what's missing (a JSON encoder is ~40 lines). If a
   dependency is truly unavoidable (the language can't read stdin without one), record it in
   `lang.toml` `dependencies` with a justification in `sdk/{{ID}}/GUIDE.md`.
3. **Pin one language version.** Develop against one specific toolchain version and record it in
   `lang.toml` (`language_version`, and `min_version` if you know an older one works) and at the
   top of `GUIDE.md`. Don't use features newer than `language_version`. A future pass will
   update the SDK when new versions come out.
4. **Windows first.** This machine is Windows 11, and solutions must also work on Linux/macOS.
   Watch out for path separators in path lists (`:` vs `;`), `.exe` suffixes, CRLF input, and
   console encoding: write UTF-8 to stdout explicitly when the runtime doesn't.
5. **Commit once** at the end: `git add` only your paths, then
   `git commit -m "lang/{{ID}}-{{PHASE}}: <summary>"`. End the message with the line
   `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`. Don't push, merge or tag.
6. **Shell hygiene.** Write file content with your file-writing/editing tools, never with shell
   heredocs or PowerShell here-strings. Use the shell only to run commands. For commit messages,
   write the message to a file and use `git commit -F <file>`.

## Toolchain (mise)
Toolchains come from [mise](https://mise.jdx.dev). Each language has its own profile file, so
installing yours never touches anyone else's.

1. If `mise` isn't on PATH, it is at
   `%LOCALAPPDATA%\Microsoft\WinGet\Packages\jdx.mise_Microsoft.Winget.Source_8wekyb3d8bbwe\mise\bin\mise.exe`.
2. Phase A: create `mise.{{ID}}.toml` at the repo root:
   ```toml
   # MISE_ENV={{ID}}: toolchain for the {{DISPLAY}} SDK (see sdk/{{ID}}/lang.toml).
   [tools]
   <tool> = "<exact version>"     # `mise registry <tool>` names the backend
   ```
   Then run `mise trust --all` (once per worktree) and `MISE_ENV={{ID}} mise install`. Run every
   command that needs the toolchain as `MISE_ENV={{ID}} mise exec -- <command>`. In PowerShell,
   set `$env:MISE_ENV = '{{ID}}'` first.
3. If mise can't install the tool on Windows, try a `github:<org>/<repo>` backend if the project
   publishes Windows release assets. Otherwise install it into `.tools/{{ID}}/` (gitignored), put
   that directory on PATH for your commands, and write the exact download source and version as
   comments in `mise.{{ID}}.toml`, so the integrator and future users can reproduce it.
4. Don't install anything system-wide, and don't modify the user's global PATH or profile.

## Reading list
Read only what your phase needs:
- **Always:** [`crates/adv-protocol/GUIDE.md`](../../crates/adv-protocol/GUIDE.md) (the protocol,
  one page) and [`sdk/spec/PROBE.md`](../../sdk/spec/PROBE.md) (what `lang-check` tests).
- **Reference implementation:** the Python SDK: [`sdk/python/GUIDE.md`](../../sdk/python/GUIDE.md),
  `sdk/python/adv/` and `templates/python/`. Python is the most readable, and its file layout maps
  directly onto the tiers: `_invocation.py` + `__init__.py` (T1), `_emit.py` + `_views.py` (T2),
  `kit/` + `conformance.py` (T3). Look at the TypeScript or Go SDK too if your language is closer
  to them. The four SDKs behave identically.
- **Phase C:** [`sdk/spec/KIT.md`](../../sdk/spec/KIT.md) (the kit API) and
  [`sdk/spec/GUIDE.md`](../../sdk/spec/GUIDE.md) (the conformance case format and adapters).
- **Guests:** read the host's `sdk/<host>/GUIDE.md` instead of Python's.

## The files a language consists of
```
mise.{{ID}}.toml               toolchain profile (phase A)
templates/{{ID}}/              what `adv new {{ID}}` copies into a new solution
  adv.toml.tmpl                the solution manifest (required)
  <main>.tmpl                  the solution's main file, plus any project files the language needs
lib/{{ID}}/                    the user's own helper library, wired into every template
sdk/{{ID}}/
  lang.toml                    metadata read by the harness (below)
  GUIDE.md                     language version, how wiring works, module map, testing, limitations
  probe/<main>.tmpl            the protocol probe (sdk/spec/PROBE.md)
  ...                          the SDK itself, laid out idiomatically
```

### Templates
Files ending in `.tmpl` are rendered and the suffix is dropped. Other files are copied as they
are. Placeholders: `{{name}}`, `{{name_snake}}`, `{{year}}`, `{{day}}`, `{{day2}}` (zero-padded),
`{{parts}}` (TOML array), `{{event}}`, `{{adv_root}}` (absolute, `/` separators), `{{sdk_rel}}`
(relative path from the solution to the repo root, `/` separators, e.g. `../../..`) and
`{{parse_hint}}` (the detected input shape: `lines`, `grid`, `ints`, …, or empty). Unknown
placeholders are left as they are.

The manifest (`adv.toml.tmpl`). Copy the structure of `templates/python/adv.toml.tmpl`:
```toml
name = "{{name}}"
language = "{{ID}}"
[build]                        # optional; runs before every run (keep it incremental/cached)
command = ["..."]
env = { ... }
lock = "..."                   # optional: a lock name; steps sharing it never run concurrently
[run]
command = ["..."]              # adv appends --event --year --day --part --verbosity --format --input
env = { ... }                  # values expand ${ADV_ROOT}, ${ADV_SOLUTION_DIR}, ${ENV:NAME}
[watch]
include = ["**/*.ext"]
exclude = ["build-output/**"]
[[solves]]
event = "{{event}}"
year = {{year}}
day = {{day}}
parts = {{parts}}
```
- `command[0]` is resolved through PATH (`PATHEXT` on Windows) or relative to the solution dir.
  There is **no shell**: no globs, no `&&`, no `$VAR` other than the `${...}` above. Commands run
  in the solution directory.
- adv appends its flags directly to `[run] command`. If the command is a launcher that parses
  flags after its subcommand itself (`dotnet run`, `cargo run`, `npm run`, `stack run`, ...), end
  it with `"--"`. adv rejects the known ones without it; for others, check that
  `--verbosity`/`--part` reach your program.
- Build cache paths must be unique per solution when several solutions compile at once. If a
  shared part (the SDK, `lib/{{ID}}`) must be compiled into one shared output folder, split the
  build into `[build]` with a `lock` name (guests share their host's: the .NET languages use
  `"dotnet"`) and a `[run]` that doesn't rebuild. See `templates/csharp/adv.toml.tmpl`.
- Solutions can live at **any depth** below the repo root, so reach the SDK and `lib/{{ID}}`
  through `${ADV_ROOT}` (manifest) or `{{sdk_rel}}` (source files). Both work; `lang-check`
  scaffolds at depth to test this.
- TOML can't build an OS-specific path list. If your language needs one (a classpath, say),
  either have the SDK add `lib/{{ID}}` to its own search path at startup (as the Python SDK
  does), or ship a small launcher written in the language itself.
- Build output goes outside the solution dir when the toolchain allows it (e.g.
  `${ADV_ROOT}/.adv/{{ID}}/...`, which is gitignored and shared between solutions). Otherwise
  exclude it in `[watch]` so rebuilds don't retrigger the watcher.
- Per-solution build cache paths: `{{event}}_{{year}}_{{day2}}_{{name_snake}}` is a good key.
- The main file: copy the shape of `templates/python/main.py.tmpl` (a header comment, the kit
  cheat-sheet matching `{{parse_hint}}`, the visualization hints, `part1` that logs and returns
  the line count, `part2` as a not-implemented stub). Until the kit exists (T3), the cheat-sheet
  lists what the SDK offers so far. The harness requires the stub's part 1 to answer `3` for
  `x\ny\nz\n`.

### `lib/{{ID}}`
This is the user's own library: one small example helper (say, `sum`) with a doc comment
explaining what the library is for and how solutions import it. Model it on `lib/python` /
`lib/go`. The probe calls the helper. `cargo xtask install` copies `lib/` to users only once and
never overwrites it, so keep it tiny.

### `sdk/{{ID}}/lang.toml`
```toml
name = "{{ID}}"
display = "{{DISPLAY}}"
tier = 1                         # the tier actually reached (1, 2 or 3)
language_version = "x.y"         # the version you developed and tested against
min_version = "x.y"              # optional: oldest known to work
toolchain = "mise.{{ID}}.toml"
requires = ["<exe>", ...]        # programs that must be on PATH (the harness skips if missing)
dependencies = []                # third-party packages: should stay empty
host = ""                        # guests: the host language id
host_version = ""                # guests: the host's language_version you tested against
t2 = "full"                      # phase B: "full" or "lite"
main = "main.ext"                # the template's main file (relative to the solution dir)

[conformance]                    # phase C: the kit conformance runner
cwd = "."                        # relative to the repo root
cmd = ["<exe>", "sdk/{{ID}}/conformance.ext"]
```

## Phase A: core (→ T1)
Build:
1. `mise.{{ID}}.toml`, and install the toolchain.
2. The SDK's protocol layer, ported from `sdk/python/adv/_invocation.py` and
   `sdk/python/adv/__init__.py`:
   - Invocation: flags (`--flag value` and `--flag=value`) beat `ADV_*` env vars, unknown flags
     are ignored, and `--year`/`--day` default to 0.
   - `run(part1, part2)`: read all of stdin as UTF-8, call the requested part with `(input, ctx)`,
     and stringify the result as the answer. In `plain` format, print only the answer. In
     `ndjson`, send `hello` (`"sdk": "{{ID}}/0.1.0"`) first, then the output, then `answer`.
   - `ctx`: `log` (+ levels), `value`, `progress`; verbosity gating (0 answer only, ≥1 logs,
     values and progress).
   - Errors: a part that raises/throws/panics or returns an error → an `error` message with its
     text, and exit code 1. Bad arguments → 2. Not implemented → 3, with a clear message.
   - Compact one-line JSON per message, correct string escaping (`"`, `\`, control characters),
     non-ASCII written as UTF-8, and stdout flushed at the end.
   - Deep recursion: if the runtime's default stack is small, do what the Python SDK does (run on
     a big-stack thread) when the language allows it.
   - Input helpers: at least `lines()` with the kit's semantics; more come in phase C.
3. `templates/{{ID}}/` and `lib/{{ID}}/`, as described above.
4. `sdk/{{ID}}/probe/<main>.tmpl` (sdk/spec/PROBE.md, without the tier 2 view step).
5. `sdk/{{ID}}/lang.toml` (`tier = 1`) and `sdk/{{ID}}/GUIDE.md`: the language version, how the
   import wiring works and why, the module map, a usage example, testing, and known limitations.

**Done when:** `MISE_ENV={{ID}} mise exec -- cargo xtask lang-check {{ID}}` passes every case,
including the template stub. `--verbose` shows the full output of every case. Also check by hand
that the scaffolded solution runs without adv, `<run command> --part 1 < input.txt`, from a
shell in `solutions/lang-dev/{{ID}}/a/b/probe`.

## Phase B: views (→ T2)
Port `sdk/python/adv/_emit.py` and `_views.py`: every view kind and op in the protocol guide, the
builders (`title`, `palette`, …), lazy declaration, patch coalescing (one `patch` line holds up to
1024 consecutive ops for the same view), `frame`, `layout`, the 50 ms flush, and the progress
throttle.
- **`full`**: also port the per-kind shadows, so verbosity 2 sends a snapshot per frame instead of
  every patch (exactly as `_emit.py` describes).
- **`lite`**: no shadows. At verbosity 2, send every patch as at verbosity 3. Document this in
  GUIDE.md. adv replays patch streams correctly at every verbosity.

Add the tier 2 step to the probe (PROBE.md part 1, step 6), and set `tier = 2` and `t2` in
`lang.toml`. **Done when:** `lang-check` passes every case, including the three grid view cases.

## Phase C: kit (→ T3)
Implement everything in `sdk/spec/KIT.md`, using the per-language naming conventions it gives.
Then write the conformance runner, which reads every `*.json` in `$ADV_SPEC_DIR` (default
`sdk/spec/kit`), runs each case through an adapter, and prints `PASS`/`FAIL` lines plus a summary.
It exits non-zero on any failure **or on an unknown adapter**. Port the adapters from
`sdk/python/conformance.py`. Add `[conformance]` to `lang.toml`, set `tier = 3`, and update the
template's cheat-sheet to show real kit calls. Also add the kit to the GUIDE module map.

If an adapter can't be expressed idiomatically (an array language with no generic BFS, say),
implement the closest honest equivalent, and list the deviation in GUIDE.md and in your report.
Don't silently skip cases. **Done when:**
`MISE_ENV={{ID}} mise exec -- cargo xtask sdk-test {{ID}}` passes and `lang-check` still passes.

## Guests (a `host` is set)
The host's SDK already speaks the protocol. Reuse it rather than reimplementing it:
- **Phase A**: a template that compiles or loads against the host SDK in its shared build cache,
  plus a thin idiomatic `run` wrapper in `sdk/{{ID}}/`. The probe is written in the guest
  language.
- **Phase B**: often nothing to do if the host's view API is usable as it is. Otherwise add a thin
  facade. Still pass the grid cases.
- **Phase C**: an idiomatic facade over the host kit (extension functions, pipelines, options),
  plus the guest's own conformance runner, which goes through the facade so the guest is tested
  as users see it.
- `hello` must name the guest (`{{ID}}/<version>`), not the host; `lang-check` checks this. The
  .NET host has a settable `Emitter.SdkName`, and the TypeScript host takes a `sdk` run option. A
  host without such a hook needs one: request it.
- Set `host` and `host_version` in `lang.toml`. Never modify the host's files: if the host needs
  a change (a missing hook, a visibility problem), request it.

## Your final report (returned to the integrator)
1. What you built: the files, the public API summary, and how the wiring works.
2. Test results: the `lang-check` / `sdk-test` summary lines.
3. The **toolchain**: the exact versions, how they were installed, and any Windows workarounds.
4. **Catalog corrections**: the real effort for this phase (S/M/L/XL) versus the catalog's
   estimate, the gotchas, and anything a later agent for a similar language should know. Keep it to
   one line each.
5. **Requests for integration**: changes needed outside your paths (`.gitignore`, `SKIP_COPY`
   build dirs, spec questions).
6. Known limitations and deviations from KIT.md or PROBE.md.

Also write the same content, with dated entries (`## 2026-11-28 · lang/{{ID}}-{{PHASE}}`), the
commands you ran and their outcomes (failures included), to `docs/log/lang-{{ID}}-{{PHASE}}.md`.
