# adv — a puzzle-solving companion suite (Advent of Code first)

## Context
`C:\Projects\adv` is a fresh `cargo new` (single `src/main.rs` "Hello, world", edition 2024, no commits). The goal is a Rust workspace that lets each puzzle solution be a tiny, independent program in any language (Rust, Python, TypeScript and Go to start). The companion finds the solutions, runs them, watches their files, shows their output (including step-by-step views of their data structures), and talks to Advent of Code: it fetches descriptions, inputs and samples, tracks progress and submits answers after you approve. There are two binaries. `adv` opens the ratatui TUI when run with no arguments and acts as a simple CLI when given a verb such as `adv check`. `adv-gui` is the egui app. All shared logic lives in library crates. Naming uses "adv", not "aoc", because the design should later cover other competitive-programming events. AoC is the first **provider**.

Decisions confirmed with the user:
- The folder layout is arbitrary. Any folder with an `adv.toml` is a solution, and that manifest says which puzzles and parts it solves. A puzzle can have any number of solutions. If it has only one, it is used without asking.
- The CLI remembers the last solution used for each puzzle. After an answer is accepted, it moves on to the next part or day. If there is exactly one candidate it runs it; if there are several it asks.
- Visualizations are composable built-in primitives, plus a Rust trait for **custom view renderers**: bespoke drawing code for unusual structures such as the asm VM. These are separate from the `kit` utility library (input parsing and algorithms).
- There is one terminal binary, `adv`. With no verb it starts the TUI; with a verb it runs the CLI.
- New solutions can be scaffolded from templates in both the CLI and the UIs.
- The plan covers everything and is built in phases, each of which can be used on its own.

## Workspace layout
```
Cargo.toml                 # virtual workspace; exclude = ["solutions", "templates"]
crates/
  adv-protocol/            # wire types + NDJSON codec (also used by the Rust SDK)
  adv-core/                # config, manifests, discovery, registry, runner, state, cursor logic
  adv-provider/            # Provider trait, doc model; `aoc` module (HTTP, cache, parse, submit)
  adv-watch/               # notify-based debounced watcher → solution-level change events
  adv-viz/                 # view-state model, timeline, ViewKind plugin registry (renderer-agnostic)
  adv-viz-tui/             # ratatui renderers for primitives + TuiRenderer trait
  adv-viz-egui/            # egui renderers for primitives + EguiRenderer trait
  adv-viz-custom/          # custom view renderers (first: `asm` VM view); register_all(&mut Registries)
  adv-app/                 # shared interactive-front-end core (tree model, sessions, commands/events)
  adv-tui/                 # ratatui screens/widgets as a library (run_tui(core))
  adv-auth/                # AoC credential acquisition/storage (paste, file, keyring, optional webview)
  adv-sdk/                 # Rust SDK for solutions (depends on adv-protocol only)
apps/
  adv/      (bin `adv`)    # no verb → TUI (adv-tui); verb → CLI (clap)
  adv-gui/  (bin `adv-gui`, eframe)
sdk/python/adv.py  sdk/typescript/adv.ts  sdk/go/adv/   # dependency-free SDKs
templates/{rust,python,typescript,go}/                  # scaffold sources with adv.toml.tmpl
solutions/                 # user's solutions (any structure); excluded from workspace
.adv/                      # project root marker: config.toml, state.toml, cache/ (gitignored)
docs/PLAN.md  docs/LOG.md  docs/log/<wp-id>.md
ARCHITECTURE.md  README.md # written at the end
<every package>/GUIDE.md   # per-WP code guide
```
The current `src/main.rs` moves to `apps/adv`, and the root `Cargo.toml` becomes a virtual workspace with shared `[workspace.dependencies]`. Main dependencies: tokio, serde/serde_json/toml, clap, inquire (prompts), ignore + globset (discovery), notify-debouncer-full, reqwest (rustls, cookies), scraper, keyring, directories, chrono + chrono-tz, ratatui + crossterm, eframe + egui_dock, command-group (killing whole process trees on Windows), thiserror/anyhow, tracing.

## Puzzle model (generic, AoC-shaped)
In `adv-core`: `EventId` ("aoc") → `PuzzleId { event, set: u32, puzzle: u32 }` → `Part(u8)`. Each provider supplies labels ("Year"/"Day") and the arguments passed to a solution (AoC: `--year Y --day D --part P`). A future event only needs a new `Provider` implementation.

## Solution manifest: `adv.toml`
```toml
name = "bfs-flood"            # display name (required, unique per puzzle)
language = "python"           # informational only
description = "flood fill w/ frontier viz"
[build]                       # optional; shown as a build failure if it fails
command = ["cargo", "build", "--release", "--quiet"]
[run]
command = ["python", "main.py"]   # cwd = manifest dir
env = { PYTHONPATH = "${ADV_ROOT}/sdk/python" }   # ${ADV_ROOT}, ${ADV_SOLUTION_DIR} expanded
[watch]                       # optional; default = manifest dir, honoring .gitignore
include = ["**/*"]
exclude = ["target/**", "node_modules/**"]
[[solves]]                    # one or more
event = "aoc"                 # default "aoc"
year = 2025
day = 3
parts = [1, 2]
```
**Discovery** (`adv-core::discovery`) walks the configured roots (default `solutions/`) with `ignore::WalkBuilder` and collects every `adv.toml` into a `Registry: BTreeMap<(PuzzleId, Part), Vec<SolutionRef>>`. The walk is re-run when the watcher sees `adv.toml` files created or deleted, so new solutions appear in the tree live. The project root is the nearest ancestor containing `.adv/`, created by `adv init`.

## Protocol (`adv-protocol`)
**Invocation:** `<run cmd> --year Y --day D --part P --verbosity N --format ndjson --input sample|real`. The same values are also exported as env vars (`ADV_YEAR`, …). The puzzle input arrives on **stdin**.

**Output:** stdout is read line by line. Any line that is a JSON object with a `"$adv"` field is a message; every other line is plain log text. The answer is the `answer` message if one was sent, otherwise the last non-empty plain line. This means a bare `print(answer)` program complies with zero SDK use. stderr is captured as a log. NDJSON is used instead of LSP's `Content-Length` framing because it is a single `println` in every language and is just as rich.

Message types (`"$adv": <type>`, versioned with `hello {protocol: 1, sdk}`):
- `log {level, msg}`, `progress {done, total?, label?}`, `value {name, value}` (watched scalars)
- `view {id, kind, title?, props}` declares a view. `kind` is a built-in primitive or a plugin name.
- `snapshot {id, data}` sets the full state. `patch {id, ops}` sends kind-specific incremental ops (grid `set`/`fill`/`highlight`, array `set`/`push`/`swap`/`pointer`, map `set`/`del`, tree/graph `add_node`/`add_edge`/`remove`, code `pc`/`edit_line`).
- `frame {label?}` marks a step boundary. Updates between frames make up one timeline step.
- `layout {split tree of view ids}`, `answer {value: string}`, `error {msg}`

Built-in primitive kinds: `text`, `grid` (char/int cells, palette, highlights, overlay markers; efficient for large grids), `array`, `map` (key/value table, which also covers registers), `tree`, `graph` (optional positions), `code` (listing + PC/annotation highlights, used for self-modifying assembly), `memory` (hex/int strip), `series` (numeric chart over steps).

**Verbosity:** 0 = answer only; 1 = + logs, progress, values; 2 = + snapshots at frames; 3 = + every patch. The SDKs check the level so serialization is skipped when it isn't needed. By default the companion runs samples at verbosity 2 and real input at verbosity 1, and both are configurable per run.

## SDKs (dependency-free, same shape in each language)
They parse arguments and env vars, read stdin, and provide `ctx.log`, `ctx.progress`, `ctx.value`, `ctx.grid(id, rows)` / `ctx.array` / `ctx.map` / `ctx.tree` / `ctx.graph` / `ctx.code` / `ctx.custom(kind, id, props)` view handles with snapshot and patch methods, `ctx.frame(label)`, and `run(part1, part2)`, which dispatches on `--part` and emits the stringified answer. Example (Python):
```python
from adv import run
def part1(inp, ctx):
    g = ctx.grid("map", inp.splitlines())
    for step in range(10):
        g.set(x, y, "#"); ctx.frame(f"step {step}")
    return total
run(part1, part2)
```
How templates link to the SDK:
- **Rust:** path dependency on `crates/adv-sdk`.
- **Go:** a `replace` directive pointing at `sdk/go`.
- **TypeScript:** a relative import of `sdk/typescript/adv.ts`, run with `node` (Node ≥ 23.6 strips types natively).
- **Python:** `PYTHONPATH` set in the manifest's `env`.

The scaffolder computes the relative paths.

## Puzzle toolkit: `kit` (shipped with every SDK)
Each SDK has two layers:
- **`adv`:** the protocol layer described above.
- **`adv.kit`:** an import-and-go utility library, one module per language (`adv_sdk::kit`, `adv/kit.py`, `kit.ts`, `adv/kit`), so solutions skip boilerplate.

The API is the same in every language, with each language's own naming conventions.

**1. Input shaping.** The solution passes in the stdin text, or the SDK hands it over pre-wrapped as `Input`:
- Text splitting: `lines()`, `blocks()` (split on blank lines), `words()`, `chars()`.
- Number extraction: `ints()` / `uints()` / `floats()` pull every number out of the text with a regex, which handles most AoC inputs. `int_rows()` returns one list of numbers per line.
- Grids: `grid()` gives a char grid and `digit_grid()` a digit grid.
- Pattern parsing: `parse("{x},{y} -> {x2},{y2}")` gives scanf-style typed captures, and `parse_lines(pattern)` applies one per line.
- Sections: `sections()` gives several blocks with different shapes, for example `(rules, updates)`.

**2. Data structures:**
- `Grid<T>`: bounds, get/set, `neighbors4/8`, `find`/`find_all`, rows/cols, transpose and rotate, wraparound, and `parse_with(f)`.
- Geometry: `Point`/`Vec2`, `Dir` (turn L/R and arrow parsing), and Manhattan distance.
- Collections: `Counter`, `DefaultMap`, `Interval`/`IntervalSet` (merge, intersect, split), and `UnionFind`.

**3. Algorithms:** generic `bfs`/`dfs`/`dijkstra`/`astar` over a `neighbors` callback, `flood_fill`, `topo_sort`, `memoize`, `find_cycle` (state hashing, then skipping ahead to step N), `gcd`/`lcm`/`crt`, `shoelace` + Pick's theorem, combinations/permutations, and `binary_search` on predicates.

**4. Instrumentation (the reason to build this into adv rather than leave it to third-party libraries):**
- Kit types know how to visualize themselves. `grid.show(ctx, "map")` declares a `grid` view, and later mutations through `Grid.set` emit patches automatically.
- Search functions accept an optional `ctx=` argument. With it, they emit the frontier, the visited cells and the final path as frames.
- Visualizing an algorithm then costs one argument, and at verbosity below 2 it costs nothing at runtime.

**5. Input hints in the companion:** when an input is fetched, `adv-core::shape` sniffs it: rectangular char grid (W×H), digit grid, number rows, blank-line sections, repeated line pattern. This has two uses:
- The UIs show the result next to the input, for example "140×140 char grid".
- `adv new` pre-fills the template's parse line, for example `g = inp.grid()`.

**6. Your own growing library:** `lib/<lang>/` at the repo root is created by `adv init` and wired into every template by default (Rust path dep `adv-user`, `PYTHONPATH`, a TS relative import, a Go `replace`). Helpers you write while solving accumulate in one place per language and are importable by every solution.

**7. Cross-language conformance:** `sdk/spec/kit/*.toml` holds shared cases (input text → expected parse or algorithm result as JSON). Each SDK has a tiny runner that executes them, and `cargo xtask sdk-test` runs all four. This keeps the four kits behaving the same, and new utilities are added spec-first.

## Core services (`adv-core`)
- **Runner:**
  - Takes `RunRequest { solution, puzzle, part, input: Sample(idx) | Real, verbosity }`.
  - Runs the optional build step, then spawns the program in its own process group, writes stdin and streams `RunEvent`s over an mpsc channel. The events are Started, Build output/failure, Message, Log, Exit(answer, duration, status).
  - Supports a timeout and cancellation. A new run of the same session kills the previous one.
  - Caps message rate and size so a runaway program can't exhaust memory.
- **Verdict:** compares the answer to the expected answer (sample answer, known-correct real answer, or the history of wrong answers / too high / too low bounds) and returns Pass, Fail or Unknown.
- **State** (`.adv/state.toml`): the last-used solution per puzzle and part, the CLI cursor, the submission history and the UI's open tabs.
- **Cursor logic** (used by the CLI, reusable by the UIs):
  1. Explicit arguments win.
  2. Otherwise, take the remembered cursor. If its part is accepted, advance to the next part, then to the next day's part 1.
  3. Otherwise, use the current event day in America/New_York, at the highest implemented part.
  4. Candidates are the solutions registered for that target: one runs directly, several prompt (pre-selecting the last used), none offers to scaffold.
- **Scaffold:** `templates/<lang>/` is copied with `{{name}} {{year}} {{day}} {{sdk_path}}` substitution into a user-chosen folder (default `solutions/<year>/<day>/<name>`, though any path works).

## Watcher (`adv-watch`)
It uses notify-debouncer-full (about 150 ms) on the solution roots and maps changed paths to the solutions that own them through their watch globs, emitting `SolutionChanged(id)` and `ManifestsChanged`. Front ends respond by running the **sample** input for open or active sessions straight away. The real input is never run automatically.

## AoC provider (`adv-provider`)
- **`Provider` trait:** labels, arguments, `unlock_time`, `parts_per_puzzle`, `fetch_description`, `fetch_input`, `progress(set)`, `submit`.
- **Doc model:** `Vec<Block>` (Para, Code, List, Heading) with inlines (Text, Em, Code, Link), so the TUI and egui render descriptions the same way.
- **Auth:** see the Credentials section below.
- **Etiquette:** the User-Agent is configurable in `.adv/config.toml` (no personal details hardcoded; the user is prompted to add contact info, as AoC asks automated tools to). Requests are throttled globally, for example to one every 3 s.
- **Cache** (`.adv/cache/aoc/<y>/<d>/`, gitignored because AoC asks people not to redistribute inputs or text): the input is downloaded once and never re-fetched. The description is re-fetched only when local state says part 2 should now be visible.
- **Unlocks:** a puzzle unlocks at midnight in America/New_York, December 1..N. N is 25 for years up to 2024 and 12 from 2025 onward. N is data-driven and confirmed from the calendar page. Locked or future puzzles are never requested.
- **Progress:** parsed from the `/{year}` calendar (star classes) and from day pages ("Your puzzle answer was …", which also gives known-correct answers for local verification).
- **Sample extraction:** within each part's `article.day-desc`, the sample is the first `<pre><code>` after a paragraph mentioning "example", and the expected answer is the last `<code><em>`/`<em><code>`. The results are written to `samples.toml`. A sample lists the parts it applies to (`expected = { "1" = "58", "2" = "34" }`); nothing is copied from part 1 into part 2. Your changes go in `.adv/puzzles/aoc/<y>/<d>/samples.toml` and sit on top of the fetched samples: added samples are appended, removed fetched samples are hidden per part, and an edited fetched sample is hidden and replaced by your copy in the same position. A re-fetch therefore updates the fetched samples and keeps your additions. The UIs edit this file (see `adv_core::samples`).
- **Submit:** only after explicit confirmation. It POSTs `level` and `answer` and parses the response into Correct, Wrong {too high/low}, RateLimited {wait} or WrongLevel. Already-wrong answers and answers outside the known bounds are refused locally. An accepted answer refreshes progress and the description.

## Credentials (`adv-auth`)
Credential sources, checked in this order:
1. Env `ADV_AOC_SESSION`.
2. A token file at `ADV_AOC_SESSION_FILE`, or `<user config dir>/adv/aoc-session`. This is the "copy the cookie into a file" workflow.
3. The OS keyring.

Commands:
- **`adv auth login aoc`:** opens adventofcode.com in the default browser, prints how to copy the `session` cookie from DevTools, reads it with hidden input, **validates** it (fetches the calendar and checks for the logged-in username), then saves it to the keyring or `--file`.
- **`adv auth status`:** shows the user, where the token came from, and whether it still works.
- **`adv auth logout`.**

Expiry is detected when a fetch returns a logged-out page. adv then reports it clearly in the CLI or TUI, which offer re-login, instead of failing silently.

**Automatic browser login (optional, later phase, cargo feature `webview-login`):**
- `adv auth login aoc --browser` opens a small native webview window (wry; WebView2 on Windows) at the AoC login page.
- You sign in through GitHub, Reddit or another provider inside that window. When the window lands back on adventofcode.com, adv reads the `session` cookie from the webview's own cookie store, which a native webview API can do even for httpOnly cookies, then closes the window and stores the token.
- This needs no cooperation from AoC, because adv owns the browser rather than intercepting an OAuth redirect.
- Caveat: Google usually refuses sign-in inside embedded webviews. GitHub and Reddit generally work.
- Reading cookies out of your installed Chrome is deliberately left out. Chrome's app-bound encryption makes it fragile and invasive.

## Visualization (`adv-viz`, `adv-viz-tui`, `adv-viz-egui`, `adv-viz-custom`)
- `adv-viz`:
  - `trait ViewKind { name(); init(props) -> Box<dyn ViewState> }` and `trait ViewState: Any + Send { apply_snapshot; apply_patch; clone_box }`.
  - The `Timeline` stores a keyframe (full clone) every K frames plus the patches in between, so you can scrub to any step cheaply.
  - There is a memory cap with oldest-frame thinning.
- Backend crates: `trait TuiRenderer { kind(); render(&dyn ViewState, Rect, &mut Buffer, &mut Ctx) }` and `trait EguiRenderer { kind(); ui(&dyn ViewState, &mut Ui, &mut Ctx) }`. Built-in primitives use these same traits.
- `adv-viz-custom::register_all` adds bespoke view kinds. The first is `asm`: a code listing with the PC, a register map, a diff of self-modified lines and a jump-arrow gutter. It is the worked example for writing a custom renderer. A solution uses it with `ctx.custom("asm", id, props)`.
- An unknown kind falls back to a JSON tree view.

## Interactive core (`adv-app`)
- `AppCore` owns a tokio runtime (on a background thread for egui), the Registry, the Watcher, the Runner, the Provider and the State.
- It takes `Command`s: Select, Open, RunSample, RunReal, Submit, Fetch, Scaffold, Scrub, PickSolution.
- It exposes `drain_events()` and a ready `TreeModel` (set → puzzle → part → solutions, with stars, locked, pass/fail badges).
- Each open puzzle is a `PuzzleSession` holding its description, samples, latest runs per input and timeline.
- The TUI ticks on a crossterm event stream plus core events. egui calls `ctx.request_repaint()` from a core waker.

## Front ends
- **`adv` CLI verbs** (clap; every puzzle verb takes `[-y Y] [-d D] [-p P] [-s NAME] [-v…]`, and missing values are resolved by the cursor logic):

  | Verb | What it does |
  |---|---|
  | `adv check` | Runs the samples and shows the verdict against the expected answers. `--watch` re-runs on every change. |
  | `adv solve` | Runs the real input, after fetching it if needed. If the answer isn't already known to be right or wrong, it asks "Submit? [y/N]"; `--submit` skips the question. |
  | `adv challenge` | Shows the puzzle description, rendered for the terminal. `--sample` prints only the extracted samples and expected answers. |
  | `adv submit [ANSWER]` | Submits the answer given, or the last real-run answer, after confirmation. |
  | `adv list` | Shows the year/day/part/solution tree with stars. |
  | `adv progress` | Shows progress for a year. |
  | `adv new` | Scaffolds a new solution. |
  | `adv fetch` | Pre-downloads descriptions and inputs. |
  | `adv auth login\|status\|logout` | Manages AoC credentials. |
  | `adv init` | Sets up `.adv/` and `lib/<lang>/` in the project. |

  Output is plain text: logs, a compact final grid/array render for `-vv`, then the verdict.
- **`adv` with no verb runs the TUI** (from the `adv-tui` library crate; `-y`/`-d` flags still preselect a puzzle):
  - Left pane: the tree.
  - Right pane: tabs per open puzzle, with sub-views Description / Output (viz layout + timeline bar) / Log / Runs.
  - Keys: Enter opens or runs the sample, `R` runs the real input, `S` submits (confirm modal), ←/→ scrub, space plays, `n` scaffolds (modal), `f` fetches.
- **`adv-gui`:**
  - eframe with a left `SidePanel` tree and an `egui_dock` area holding one tab per puzzle.
  - Each tab has a description, a sample selector and editor, the viz layout with a timeline slider, a zoomable painter-based grid, a log, and Run real / Submit buttons with a confirm dialog.
  - Scaffolding happens in a dialog.

## Execution: parallel work packages
The work is split into **waves**. Wave 0 is done by me and fixes every interface between crates. Each later wave is a set of **work packages (WPs)** that can be built at the same time by sub-agents.

### How parallel work avoids collisions
- **Isolation:** each WP runs as a sub-agent with `isolation: "worktree"`, on its own git worktree and branch `wp/<id>` cut from `main`. Worktrees, not subtrees, are the right git tool here: subtrees embed one repository inside another, while worktrees give each agent its own checkout of the same repository.
- **Path ownership:**
  - Each WP may write **only** the paths it owns.
  - Wave 0 writes everything shared: the root `Cargo.toml` with every member listed and all `[workspace.dependencies]` pinned, each crate's `lib.rs` module list and its public trait and type signatures (left as `todo!()`), `.gitignore`, and `docs/PLAN.md`.
  - A WP that needs something shared changed asks for it in its report and does not edit it.
- **Merging:** after each wave I merge the `wp/*` branches into `main` one at a time. `Cargo.lock` is regenerated rather than hand-merged. I then run `cargo build --workspace`, `cargo test --workspace`, `cargo clippy` and the SDK conformance tests, fix any integration problems, and tag `wave-N`.
- **Definition of done** for every WP: it builds, its own tests pass, it touches only its owned paths, it writes or updates its code guide (below), and it makes a single commit with a summary of the public API it implemented.

### Documentation kept throughout
- **`docs/PLAN.md`:** this plan, with each WP's status (todo / in progress / merged) updated at every merge.
- **`docs/LOG.md`:** an append-only, chronological action log. Each entry has a date, the actor (`main` or `wp/<id>`) and what was done: files created, decisions made and why, commands run with their outcomes (including failing tests), merges and conflicts resolved, and deviations from the plan.
  - Each WP writes its entries to `docs/log/<wp-id>.md`, inside its own paths, so parallel agents never collide.
  - At merge, I fold those entries into `docs/LOG.md` in order.
- **Code guide per WP:** a `GUIDE.md` at the root of the package the WP owns, for example `crates/adv-core/GUIDE.md` or `sdk/go/GUIDE.md`. It covers:
  - the package's purpose and where it fits
  - a module-by-module map with key types and functions (as `path:line` links)
  - the data flow and threading/async model
  - the extension points (how to add a view kind, a kit function, a provider or a CLI verb)
  - how to test it, and its known limitations or TODOs
  
  It is written by the WP. Any later WP or merge fix that changes that package updates its guide in the same commit.
- **Final step, after wave 4 merges:** I write the following, then do a last pass to check that every GUIDE.md matches the code:
  - **`ARCHITECTURE.md`:** a crate dependency diagram, the run lifecycle (watch → build → spawn → NDJSON → timeline → render), the protocol summary, provider/auth flow, state and cache layout, the custom-renderer and kit extension models, and links to each GUIDE.md.
  - **`README.md`:** what adv is, install and build, `adv init`, the AoC auth options, scaffolding and a first solution in each language, the CLI verbs, TUI and GUI usage and keys, the `adv.toml` reference, and a protocol quick reference for writing a solution without an SDK.

### Wave 0: skeleton and contracts (me, sequential)
- Write `docs/PLAN.md`, start `docs/LOG.md`, and write a GUIDE.md for `adv-protocol` and for `sdk/spec`.
- Make the initial commit of the existing files.
- Convert to the workspace layout, with stub crates and apps.
- Implement **`adv-protocol` in full**, since it is small and every other package depends on it: types, NDJSON codec, plain-line fallback and round-trip tests.
- Write the contract types and traits, which are signatures only:
  - `adv-core`: `PuzzleId`, `Part`, `Manifest`, `SolutionRef`, `RunRequest`/`RunEvent`, the `Provider` trait and the `Doc` model.
  - `adv-auth`: `CredentialStore`.
  - `adv-viz`: `ViewKind`/`ViewState`.
  - The backend crates: `TuiRenderer`/`EguiRenderer`.
  - `adv-app`: the `AppCore` `Command`/`Event` enums.
- Add **`sdk/spec/`**: the kit API reference (function names and semantics for each language) and the conformance cases, as `*.toml` files of input to expected JSON. This is the contract every kit is built against.

### Wave 1: independent foundations (7 WPs in parallel)
| WP | Owns | Builds |
|---|---|---|
| 1a core | `crates/adv-core` | manifest + `${ADV_ROOT}` expansion, discovery, registry, runner (build step, process group, streaming, timeout, kill), verdict, state, cursor/advance logic, scaffold engine, `shape` sniffing |
| 1b watch | `crates/adv-watch` | debounced watcher, glob mapping to solutions, manifest add/remove events |
| 1c auth | `crates/adv-auth` | env/file/keyring sources, `login` (paste + validate via an injected validator), status/logout |
| 1d provider | `crates/adv-provider` | AoC HTTP client, throttle, cache, unlock rules (25 vs 12 days), HTML→Doc, sample/answer extraction, progress, submit parsing; httpmock tests |
| 1e viz | `crates/adv-viz` | primitive view-state types, patch ops, timeline keyframes and memory cap, registry |
| 1f rust-sdk | `crates/adv-sdk`, `templates/rust`, `lib/rust` | Rust protocol layer and `kit` (input shaping, Grid, algorithms, `show(ctx)` instrumentation), conformance runner, template |
| 1g go-sdk | `sdk/go`, `templates/go`, `lib/go` | Go protocol layer and `kit` (same API, Go 1.22, so no range-over-func iterators), conformance runner, template |

### Wave 2: integration layers (4 WPs in parallel; needs wave 1)
| WP | Owns | Builds |
|---|---|---|
| 2a cli | `apps/adv` (CLI module only) | the verbs `check`/`solve`/`challenge`/`submit`/`list`/`progress`/`new`/`fetch`/`auth`/`init`, plus `check --watch`; terminal rendering of descriptions and of the final grid/array; e2e tests using Rust and Go demo solutions in `examples/` |
| 2b app-core | `crates/adv-app` | `AppCore` (runtime thread, registry + watcher + runner + provider wiring, sessions, `TreeModel`, eager sample runs) |
| 2c viz-tui | `crates/adv-viz-tui` | ratatui renderers for every primitive, plus the JSON fallback |
| 2d viz-egui | `crates/adv-viz-egui` | egui renderers for every primitive, zoomable painter grid |

### Wave 3: front ends (3 WPs in parallel; needs wave 2)
| WP | Owns | Builds |
|---|---|---|
| 3a tui | `crates/adv-tui` (+ the one-line no-verb hook in `apps/adv/src/main.rs`) | tree, puzzle tabs, timeline, modals (submit confirm, scaffold, solution picker) |
| 3b gui | `apps/adv-gui` | eframe app, dock tabs, sample editor, dialogs |
| 3c custom-viz | `crates/adv-viz-custom`, `examples/vm-*` | `asm` view-state plus TUI and egui renderers, an example self-modifying VM solution |

### Wave 4: remaining languages and browser login (3 WPs in parallel; can start any time after wave 1)
| WP | Owns | Builds |
|---|---|---|
| 4a python | `sdk/python`, `templates/python`, `lib/python` | Python SDK and kit, conformance runner, template, demo solution |
| 4b typescript | `sdk/typescript`, `templates/typescript`, `lib/typescript` | TypeScript SDK and kit (Node ≥ 23.6 type stripping; Node 25 is installed), conformance runner, template, demo solution |
| 4c webview-login | `crates/adv-auth/src/webview.rs` (feature-gated) | wry window, cookie capture, `--browser` flag (wired in at merge) |

**Critical path:** wave 0 → 1a/1d/1e → 2b → 3a. Wave 4 only depends on the protocol and the spec, so it can overlap with waves 2 and 3 if you want more parallelism.

## Verification
- **Unit tests:**
  - Protocol round-trips, plus plain-stdout fallback parsing.
  - Manifest parsing and `${ADV_ROOT}` expansion.
  - Discovery over a fixture tree (arbitrary nesting, several solutions per puzzle).
  - Cursor/advance rules.
  - Verdict bounds.
  - Timeline keyframe and patch replay equals a direct apply.
  - Kit conformance specs pass in every SDK (`cargo xtask sdk-test`).
  - Shape sniffing on synthetic inputs.
- **Provider tests:** handcrafted HTML fixtures that mimic AoC's structure (no copied puzzle text) for sample/answer extraction, calendar stars and submit responses, served through `httpmock` so the client's throttle, cache and unlock guards are exercised without touching the real site.
- **End-to-end:** `examples/` holds one tiny demo solution per language. `cargo test -p adv --test e2e` runs `adv check` against each with a local sample and asserts Pass. `adv check --watch` is checked manually by editing a file and watching it re-run.
- **Manual checks:**
  - Bare `adv` (TUI) and `adv-gui`: open the demo grid solution, scrub the timeline and confirm live updates on save.
  - Against the real site, with the user's token: `adv auth status`, `adv fetch`, `adv challenge` and `adv progress`. Submitting and browser login are only tested by the user.

---

## Status (updated at each merge)
| WP | status | notes |
|---|---|---|
| 0 skeleton/contracts | merged (`wave-0`) | protocol complete; contracts in place; kit spec + 92 conformance cases |
| 1a core | merged | 44 tests; process-tree kill via job objects; last-used runs directly |
| 1b watch | merged | 20 tests; lenient canonicalization; missing roots watched via parent |
| 1c auth | merged | 23 tests; keyring 4.2 default features; BaseDirs config dir |
| 1d provider | merged | 34 tests; process-wide throttle; invented-HTML fixtures |
| 1e viz | merged | 28 tests; interned u32 grid cells; segment keyframes |
| 1f rust-sdk | merged | 92/92 conformance; 256 MiB stack thread; unique bin names |
| 1g go-sdk | merged | 92/92 conformance; `go run .` template |
| 2a cli | merged | 35 tests (+ rust-demo e2e); all verbs |
| 2b app-core | merged | 17 tests; 30 ms coalesced SessionChanged |
| 2c viz-tui | merged | 18 tests; half-block compact grid; shared style table |
| 2d viz-egui | merged | 16 tests; texture path for huge grids |
| 3a tui | merged | 23 tests (headless); manual checks pending |
| 3b gui | merged | 21 tests (headless); manual checks pending |
| 3c custom-viz | merged | asm kind; vm-toggle example; 22 tests |
| 4a python | merged | 92/92 conformance; 37 unit tests; py-demo e2e |
| 4b typescript | merged | 92/92 conformance; console capture; ts-demo e2e |
| 4c webview-login | merged | wired to `adv auth login --browser`; not manually tested yet |

### Deviations from the plan
- Kit conformance cases are **JSON** (`sdk/spec/kit/*.json`), not TOML: Go and Node have no TOML in their
  standard libraries and the SDKs are dependency-free.
- The TUI hook in `apps/adv/src/main.rs` was wired in wave 0 (`adv_tui::run`), so WP 3a does not need to touch
  `apps/adv`.
- `adv-app` receives the view-kind registry through `AppOptions::kinds`, so it does not depend on `adv-viz-custom`.
