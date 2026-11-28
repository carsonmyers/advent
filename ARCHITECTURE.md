# adv — architecture

adv is a companion for puzzle events, with Advent of Code as the first. Each solution is a small
independent program in any language. adv finds solutions, runs them against sample or real input,
watches their sources, visualizes their step-by-step output, and talks to the event's website for
descriptions, inputs, progress and submissions.

This document explains how the pieces fit. Each package has a `GUIDE.md` with module maps and
extension recipes; links are at the end.

## Crate map

```
                    ┌──────────────────────────────────────────────────────────┐
  binaries          │  apps/adv  (bin adv)            apps/adv-gui (bin advent)  │
                    │   ├─ no verb → adv-tui           eframe + egui_dock        │
                    │   └─ verb    → cli/*                                       │
                    └──────┬───────────────┬──────────────────────┬─────────────┘
                           │               │                      │
  front-end libs     adv-tui ──┐      (cli uses core,       adv-viz-egui
                     adv-viz-tui     provider, auth,            │
                           │     │   watch, viz directly)       │
                           │     └──────► adv-app ◄─────────────┘
                           │               │   (engine: runtime thread, sessions, tree)
                           │     ┌─────────┼──────────┬───────────┐
  services                 │  adv-core  adv-provider  adv-auth  adv-watch
                           │     │          │ (AoC)    (tokens)  (notify)
  model                    └──► adv-viz ◄── adv-viz-custom (asm kind + renderers)
                                 │
  contract                 adv-protocol  ◄── adv-sdk (Rust SDK)
                                 ▲
                                 └── sdk/go, sdk/python, sdk/typescript (re-implementations)
```

| layer | crate | responsibility |
|---|---|---|
| contract | `adv-protocol` | invocation flags/env, NDJSON messages, view schemas, answer resolution |
| model | `adv-viz` | view states for 9 primitives, `Scene`, frame `Timeline` with keyframes |
| | `adv-viz-custom` | custom kinds (`asm`) and their renderers |
| services | `adv-core` | project/config, `adv.toml` manifests, discovery/registry, runner, verdicts, state, cursor, samples, scaffold, input shape, plus the `Provider` trait and `Doc` model |
| | `adv-provider` | `AocProvider`: HTTP, throttle, cache, unlock rules, HTML → `Doc`, sample extraction, progress, submit |
| | `adv-auth` | session token from env, file or keyring; paste login; optional webview login |
| | `adv-watch` | debounced file watcher mapping changes to solutions |
| engine | `adv-app` | `AppCore`: background tokio runtime driving everything for interactive UIs |
| renderers | `adv-viz-tui`, `adv-viz-egui` | draw a `Scene` with ratatui or egui, sharing one style table |
| front ends | `adv-tui`, `apps/adv` (CLI), `apps/adv-gui` | user interfaces |
| tooling | `apps/adv-screens` (not shipped) | renders the README screenshots headlessly from an invented demo year (`cargo xtask screenshots`) |
| | `xtask` | `install`, `dist` (release archives for `.github/workflows/release.yml`), `screenshots`, SDK and language checks |
| SDKs | `adv-sdk`, `sdk/{go,python,typescript}` | protocol helpers plus the `kit` utility library, per language |
| | `sdk/csharp` | .NET 10 class library `Adv.csproj`, wired into file-based apps by `#:project`; host for fsharp; static `Kit` + file-based conformance runner (tier 3) |
| | `sdk/fsharp` | guest of csharp: `Adv.FSharp.fsproj` F# wrapper over `Adv.csproj`, per-solution `.fsproj`; curried kit facade + F# conformance runner (tier 3) |
| | `sdk/dart` | Dart 3.14 library `adv.dart` imported by relative path (no pubspec); invocation, emitter (UTF-8 bytes), Ctx, Input, views (T2 lite), camelCase kit + `conformance.dart` (tier 3) |
| | `sdk/erlang` | OTP 27+ modules `adv`, `adv_*` compiled by `build.escript` into the shared beam cache `.adv/erlang/lib`; escript solutions; views via `adv_view` + one `adv_<kind>` module per kind; immutable kit (`adv_kit`, `adv_grid2d`, `adv_search`, …) + `conformance.escript`; host for elixir, gleam (tier 3) |
| | `sdk/elixir` | guest of erlang: `Adv` / `Adv.Input` over `:adv`, compiled by `build.exs` into `.adv/elixir/{sdk,user}/ebin`; views as `Adv.<Kind>` wrappers over the host; `Adv.Kit` facade over the host kit + `conformance.exs`; `.exs` solutions (tier 3) |
| | `sdk/javascript` | guest of typescript: template + probe only, solutions import the TS SDK and kit; own plain-JS conformance runner (tier 3) |

## The run lifecycle

```
 edit file ──► adv-watch ──SolutionsChanged──► adv-app / `adv check --watch`
                                                   │  RunRequest{solution, part, input, verbosity}
                                                   ▼
                                       adv-core Runner
             build step (optional) ─► spawn `<run cmd> --event aoc --year Y --day D --part P
                                             --verbosity N --format ndjson --input sample|real`
                                       in a process group / job object; input written to stdin
                                                   │ stdout lines
                                                   ▼
                                  adv_protocol::parse_line  →  Message | Text | Invalid
                                                   │
                     ┌─────────────────────────────┼───────────────────────────┐
                     ▼                             ▼                           ▼
           OutputCollector (answer)      adv-viz Timeline.push         log lines (stdout,
                     │                   (Scene per frame,             stderr, `log` msgs)
                     ▼                    keyframe + replay)
           verdict::judge(answer, Expected)      │
           Pass / Fail / KnownWrong / Unknown    ▼
                                         scene_at(frame) ─► TuiRegistry / EguiRegistry ─► screen
```

- **Samples run eagerly; the real input never runs implicitly.**
  - The engine runs a puzzle's samples when you open it, and again whenever its selected solution changes on disk.
  - The real input only runs on an explicit command: `adv solve`, `R` in the TUI, or the Run real input button in the GUI.
- **Submitting always asks first.** Every submission needs explicit confirmation. Answers known to be wrong are refused locally: ones already rejected, ones outside learned too-high/too-low bounds, and ones that differ from an already-accepted answer.
- **Cancelling kills the whole tree.** Cancelling a run, or starting a new run for the same slot, kills the solution and every process it started (a Windows job object, or a process group on Unix).

## The protocol, in brief

A solution is any program that:
1. **Reads its input:** the whole puzzle input arrives on stdin.
2. **Reads its options:** `--year/--day/--part/--verbosity/--format/--input`, or the matching `ADV_*` env vars. Unknown flags are ignored, and `--year`/`--day` default to 0 for manual runs.
3. **Prints its answer:** either a plain line, or NDJSON messages tagged with `"$adv"`.
   - The answer is the last `answer` message, or else the last non-empty plain line, so `print(answer)` is enough.
   - The other messages are `log`, `progress`, `value`, `view`, `snapshot`, `patch`, `frame`, `layout` and `error`.

Verbosity controls what a solution emits:
- **0:** the answer only.
- **1:** adds logs.
- **2:** adds views, with a snapshot at each frame.
- **3:** adds every patch.

The SDKs gate on this level, so visualization calls cost nothing when they're off.

The built-in view primitives are `text`, `grid`, `array`, `map`, `tree`, `graph`, `code`, `memory` and `series`. Anything else is a custom kind. The full specification is in [crates/adv-protocol/GUIDE.md](crates/adv-protocol/GUIDE.md).

## Provider and credentials

```
adv-auth DefaultStore          adv-provider AocProvider (impl adv_core::provider::Provider)
 env ADV_AOC_SESSION      ┐     ├─ never requests a locked puzzle (Dec N 00:00 America/New_York;
 file (ADV_AOC_SESSION_FILE│ token  │    25 days ≤ 2024, 12 days ≥ 2025)
   or <config>/adv/aoc-session)──►  ├─ process-wide throttle (config.aoc.throttle_secs)
 OS keyring               ┘     ├─ cache: input forever, description refreshed only when it can have
                                 │    changed, calendar 15 min
 login: paste (validated)        ├─ HTML → Doc; samples = first <pre><code> after an "example" paragraph,
        or --browser (webview,   │    expected = last <code><em>
        reads httpOnly cookie)   ├─ submit → Correct / Wrong{too high|low, wait} / RateLimited / WrongLevel
                                 └─ private leaderboards: boards list (account-wide) + standings per year,
                                      each fetched at most once per 15 min (AoC's limit); join by code
```

`adv-auth` knows nothing about HTTP. Validation is injected through a `TokenValidator` that wraps
`AocProvider::validate_token`. Tokens are never logged or printed.

Adding another event means implementing `Provider`, plus its HTML or API parsing, in `adv-provider`. The
`PuzzleId { event, set, puzzle }` model and the manifest's `event` field already carry the event id.

## On-disk layout

```
<project root>/            (nearest ancestor containing .adv/; created by `adv init`)
├─ .adv/config.toml        local configuration level (committed): overrides the user and system levels per key
│                          (solution roots, templates dir, verbosities, AoC UA/throttle); see adv_core::config
├─ .adv/state.toml         State: last solution per part, CLI cursor, submissions, solved parts, open tabs
├─ .adv/cache/aoc/<y>/<dd>/{input.txt, description.html, samples.toml}   (never commit: AoC content)
├─ .adv/cache/aoc/leaderboards.toml, aoc/<y>/leaderboards/<id>.json   private leaderboards (≤ 1 fetch / 15 min)
├─ .adv/puzzles/aoc/<y>/<dd>/samples.toml   your sample overrides / additions (take precedence)
├─ .adv/target/            shared CARGO_TARGET_DIR for Rust solutions
├─ solutions/**/adv.toml   your solutions, any folder structure
├─ templates/<lang>/       scaffolding templates (*.tmpl rendered with {{name}}, {{year}}, {{sdk_rel}}, …)
├─ lib/<lang>/             your personal utility library, wired into every template
├─ sdk/…, crates/adv-sdk   the SDKs
└─ examples/               demo solutions (one per SDK + vm-toggle), used by the e2e tests
```

## Choosing what to run (cursor)

`adv_core::cursor::resolve` is a pure function used by the CLI. The rules, in order:
1. Explicit `-y/-d/-p/-s` flags win.
2. Otherwise the remembered cursor, advanced while parts are solved: part 1 → part 2 → the next day.
3. Otherwise today's puzzle while the event runs, or else the latest puzzle that has solutions.

Then the solution:
- an explicit name,
- else the only candidate,
- else the last-used candidate,
- else a prompt.

## Extension models

| want to… | do | guide |
|---|---|---|
| visualize a new structure generically | add a primitive: schema in `adv-protocol::views`, state in `adv-viz`, renderers in both renderer crates, SDK handles | protocol / viz guides |
| visualize something bespoke (e.g. a VM) | add a **custom kind** in `adv-viz-custom`: serde shapes → `ViewState` → `TuiRenderer` + `EguiRenderer` → `register_*`; emit it with `ctx.custom(kind, id, props)` | [crates/adv-viz-custom/GUIDE.md](crates/adv-viz-custom/GUIDE.md) |
| add a utility to every language | spec-first: document it in `sdk/spec/KIT.md`, add JSON cases, implement it in all 4 SDKs, then run `cargo xtask sdk-test` | [sdk/spec/GUIDE.md](sdk/spec/GUIDE.md) |
| support a new language | pick it from the priority list in `docs/languages/CATALOG.md` and run `/add-language` (agents follow `docs/languages/AGENT-BRIEF.md`). By hand: `templates/<lang>/`, `sdk/<lang>/lang.toml` + probe, then `cargo xtask lang-check <lang>` (protocol) and `cargo xtask sdk-test <lang>` (kit) | [docs/languages/AGENT-BRIEF.md](docs/languages/AGENT-BRIEF.md), [sdk/spec/PROBE.md](sdk/spec/PROBE.md) |
| add a CLI verb / TUI key / GUI panel | see each front end's guide | below |
| support another event | implement `Provider` | [crates/adv-provider/GUIDE.md](crates/adv-provider/GUIDE.md) |

## Concurrency

| component | model |
|---|---|
| **CLI** | builds a tokio runtime per command. Browser login runs on the main thread, outside the runtime, because the webview's event loop needs it. |
| **`AppCore`** | owns a two-worker tokio runtime on its own thread. |
| **Front ends ↔ engine** | front ends send `Command`s and poll `drain_events()`. They read state synchronously through short locks (`tree()`, `with_session`, `with_scene`), so UI threads never await. |
| **Output events** | output lines arrive in bulk, so the engine coalesces them into `SessionChanged` at most every 30 ms. |
| **egui repaint** | the engine wakes egui through a waker that calls `request_repaint`. |
| **Watcher** | runs on notify's thread and forwards over an unbounded channel. |

## Package guides
- Contract and model:
  - [adv-protocol](crates/adv-protocol/GUIDE.md)
  - [adv-viz](crates/adv-viz/GUIDE.md)
  - [adv-viz-custom](crates/adv-viz-custom/GUIDE.md)
- Services:
  - [adv-core](crates/adv-core/GUIDE.md)
  - [adv-provider](crates/adv-provider/GUIDE.md)
  - [adv-auth](crates/adv-auth/GUIDE.md)
  - [adv-watch](crates/adv-watch/GUIDE.md)
- Engine and renderers:
  - [adv-app](crates/adv-app/GUIDE.md)
  - [adv-viz-tui](crates/adv-viz-tui/GUIDE.md)
  - [adv-viz-egui](crates/adv-viz-egui/GUIDE.md)
- Front ends:
  - [adv-tui](crates/adv-tui/GUIDE.md)
  - [CLI (apps/adv)](apps/adv/GUIDE.md)
  - [GUI (apps/adv-gui)](apps/adv-gui/GUIDE.md)
- SDKs:
  - [Rust (adv-sdk)](crates/adv-sdk/GUIDE.md)
  - [Go](sdk/go/GUIDE.md)
  - [Python](sdk/python/GUIDE.md)
  - [TypeScript](sdk/typescript/GUIDE.md)
  - [Dart](sdk/dart/GUIDE.md)
  - [Erlang](sdk/erlang/GUIDE.md)
  - [Elixir](sdk/elixir/GUIDE.md)
  - [kit spec](sdk/spec/GUIDE.md), [kit API](sdk/spec/KIT.md)
- History:
  - [docs/PLAN.md](docs/PLAN.md) (design and status)
  - [docs/LOG.md](docs/LOG.md) (the build log)
