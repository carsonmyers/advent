# adv

A companion for puzzle events, Advent of Code first. You write each day's solution as a tiny,
independent program in **any language**. adv finds those programs, runs them against the sample
input every time you save, and shows the data structures your algorithm builds, frame by frame.
When you're ready, it runs your real input and submits the answer (only after you confirm).

- **One binary, two modes:** `adv` with no arguments is a terminal UI; `adv <verb>` is a plain CLI. `adv-gui` is a desktop app with the same features.
- **SDKs for Rust, Go, Python and TypeScript**, each with a `kit` of puzzle utilities: input parsing, `Grid`, BFS/Dijkstra/A*, intervals, CRT, cycle detection and more. A cross-language test suite keeps them behaving identically. Any other language works too: printing the answer is a valid solution.
- **Visualization:**
  - Built-in views: grids, arrays, maps, trees, graphs, code listings, memory and series.
  - A timeline to scrub through your algorithm's steps.
  - Custom renderers for weird puzzles, such as the `asm` view for self-modifying assembly.
- **Advent of Code integration:**
  - Puzzle descriptions, with the sample input and expected answer extracted automatically.
  - Your personal input and your progress, with puzzles that haven't unlocked yet never requested.
  - Submission with a confirmation step.

> **Status:**
> - Everything is implemented and covered by automated tests: 341 Rust tests, plus 92 kit conformance cases in each of the 4 SDKs.
> - The GUI, the TUI (in Windows Terminal) and the browser-login window have been exercised on Windows. See [What still needs a manual check](#what-still-needs-a-manual-check) for what hasn't.

## Install

The tools you need:
- **Required:** Rust 1.90+ (edition 2024).
- **Per language you'll write solutions in:** Go 1.22+, Python 3.10+ or Node 23.6+ (Node runs `.ts` files directly).
- **Linux only:** browser login needs the webkit2gtk/gtk development packages. Without them, build with `--no-default-features`.

```sh
cargo build --release            # target/release/adv and target/release/adv-gui
# or install them onto your PATH:
cargo install --path apps/adv
cargo install --path apps/adv-gui
```

## Quick start

```sh
adv init                       # creates .adv/ and asks for a contact string for the AoC User-Agent
adv auth login                 # paste your adventofcode.com `session` cookie (or: adv auth login --browser)
adv new rust --name fast       # scaffold a solution for the current puzzle (templates: rust, go, python, typescript)
adv check --watch              # run the samples now and on every save
adv solve                      # run your real input; offers to submit an unknown answer
adv                            # the TUI: browse years/days, open puzzles, watch runs live
```

**Where your project lives:** a project is any directory containing `.adv/`, and adv looks for it upward from the current directory. Templates refer to the SDKs relative to the project root, so the simplest setup is to use this repository itself as your project and keep your solutions in `solutions/`.

**Logging in:** AoC has no API tokens, so adv uses your browser's `session` cookie. Choose how to provide it:
- **Paste it:** `adv auth login` opens the site and shows where to copy the cookie from (DevTools → Application/Storage → Cookies → `session`). The token is checked against the site, then stored in your OS keyring, or in a file with `--file`.
- **Sign in through adv:** `adv auth login --browser` opens a small login window and reads the cookie itself after you sign in. GitHub and Reddit sign-in work; Google usually blocks embedded browsers.
- **Without logging in:** set `ADV_AOC_SESSION=<token>`, or point `ADV_AOC_SESSION_FILE` at a file containing it.

`adv auth status` shows where the token came from and whether it still works.

## Solutions

A solution is a directory with an `adv.toml`, placed anywhere under `solutions/` in any structure
you like. A puzzle can have any number of solutions. If it has only one, adv uses it without
asking; with several, it remembers which one you used last.

```toml
name = "fast"                      # shown in the tree; unique per puzzle part
language = "python"                # informational
description = "BFS with pruning"   # informational

[build]                            # optional, e.g. for compiled languages
command = ["cargo", "build", "--release", "--quiet"]
env = { CARGO_TARGET_DIR = "${ADV_ROOT}/.adv/target" }

[run]                              # working directory = this folder
command = ["python", "main.py"]
env = { PYTHONPATH = "${ADV_ROOT}/sdk/python" }   # ${ADV_ROOT}, ${ADV_SOLUTION_DIR}, ${ENV:NAME}
timeout_secs = 60                  # optional

[watch]                            # optional; default = everything in this folder, minus .gitignore'd files
include = ["**/*.py"]
exclude = ["target/**"]

[[solves]]                         # one or more
event = "aoc"
year = 2025
day = 3
parts = [1, 2]
```

### Writing one
Every SDK has the same shape: you define `part1` and `part2`, then hand them to `run`.

```python
from adv import run
from adv.kit import bfs, Point

def part1(inp, ctx):
    g = inp.grid()                       # also: lines(), blocks(), ints(), int_rows(), parse("{:d}-{:d}")…
    g.show(ctx, "map")                   # live grid view; later g[p] = v updates it automatically
    start, goal = g.find("S"), g.find("E")
    r = bfs(start, lambda p: [q for q in g.neighbors4(p) if g[q] != "#"],
            lambda p: p == goal, viz=(ctx, "map"))   # animates the frontier and visited cells, then the path
    return r.dist[goal]

def part2(inp, ctx):
    return NotImplemented

run(part1, part2)
```

The SDK guides cover each language's API. Rust is [adv-sdk](crates/adv-sdk/GUIDE.md), plus
[Go](sdk/go/GUIDE.md), [Python](sdk/python/GUIDE.md) and [TypeScript](sdk/typescript/GUIDE.md).
The kit API shared by all four is in [sdk/spec/KIT.md](sdk/spec/KIT.md).

Helpers you write yourself go in `lib/<lang>/`. Every template is already set up to import them.

Working examples for every SDK are in [`examples/`](examples/), including `vm-toggle`, a
self-modifying VM shown with the custom `asm` view.

### Samples
- **Where they come from:** adv extracts each part's sample input and expected answer from the puzzle description.
- **When extraction misses:** sample extraction is a heuristic, so you can add or override samples. Use the Runs view in the TUI, the samples panel in the GUI, or edit `.adv/puzzles/aoc/<year>/<dd>/samples.toml`:
  ```toml
  [[part1]]
  input = "1 2\n3 4\n"
  expected = "10"
  source = "user"
  ```
- **Part 2:** it reuses part 1's sample input unless the description gives a new one.

## CLI

Every puzzle verb accepts `-y YEAR -d DAY -p PART -s SOLUTION -v…`. Without them, adv picks up
where you left off and moves on to the next part or day once a part is accepted.

| verb | does |
|---|---|
| `adv check [--watch]` | run the samples and compare them with the expected answers |
| `adv solve [--submit]` | run the real input (fetched once and cached); asks before submitting an unknown answer, and never submits known-wrong ones |
| `adv submit [ANSWER] [--yes]` | submit the given answer, or the last real-run answer |
| `adv challenge [--sample]` | the puzzle description, rendered for the terminal |
| `adv list` · `adv progress` | your solutions as a tree · stars for a year |
| `adv new [TEMPLATE] [--name N]` | scaffold a solution (the parse hint is chosen from your input's shape) |
| `adv fetch` | download the description and input ahead of time |
| `adv auth login [--browser] [--file [PATH]]` · `status` · `logout` | credentials |
| `adv init` | set up the project |

- `-v` shows logs, and `-vv` also prints the final grid/array/map views as text.
- `--no-color` (or `NO_COLOR`) turns off colors.
- `ADV_OFFLINE=1` never contacts the site.

## TUI (`adv`)

The left pane is a tree: years → days (★ stars, locks, titles) → parts → solutions, each with its
last sample result. The right pane has one tab per open puzzle, each with four views:
**1** Description · **2** Output (the visualization plus a timeline) · **3** Log · **4** Runs
(samples, real input, known answers).

| keys | action |
|---|---|
| ↑↓ ←→ / Enter | navigate the tree / open a puzzle, run a part's samples, pick a solution |
| Tab, `1`–`4`, Esc | move focus and switch views |
| `r` · `R` · `S` | run samples · run real input · submit (with confirmation) |
| ←→ `[` `]`, Home/End, space, `+`/`-` | scrub frames, jump to first / back to live, play/pause, speed |
| `p` · `t` · `i` | pick a solution · switch part · switch input |
| `n` · `f` · `e`/`a`/`x` | new solution · fetch · edit/add/remove samples (uses `$EDITOR` if set) |
| `c` · `v` | compact grid mode · focus the next view for scrolling |
| `?` · `q` | help · quit |

The full key map is in [crates/adv-tui/GUIDE.md](crates/adv-tui/GUIDE.md).

## GUI (`adv-gui`)

The GUI has the same model as the TUI:
- **Tree panel:** years, days and solutions. Right-click → New solution….
- **Puzzle tabs:** one per open puzzle, each with:
  - a resizable description panel
  - an editable samples panel
  - the output area: run selector, status line, zoomable and pannable visualization, and timeline (play/scrub)
  - a log panel
  - **Run real input** and **Submit…** buttons, where Submit shows the answer and asks for confirmation
- **Login dialog:** opens automatically when your session is missing or expired.

## Development

```sh
cargo test --workspace                 # all Rust tests (unit, integration, e2e with the example solutions)
cargo clippy --workspace --all-targets
cargo xtask sdk-test                   # kit conformance for rust, go, python, typescript
python -I -m unittest discover -s sdk/python/tests
node --test "sdk/typescript/tests/*.test.ts"
(cd sdk/go && go test ./...)
```

**Where to read next:**
- [ARCHITECTURE.md](ARCHITECTURE.md) explains how the crates fit together.
- Each crate has a `GUIDE.md` covering its internals and extension points.
- [docs/PLAN.md](docs/PLAN.md) has the design and the status of each work package.
- [docs/LOG.md](docs/LOG.md) is the full build log.

### What still needs a manual check
On Windows 11 these were checked interactively:
- **GUI:** tree, tabs, samples, the grid and `asm` views, timeline scrubbing, the login dialog, the light theme, resizing.
- **TUI (Windows Terminal):** tree navigation, opening a puzzle, the Output view (grid and `asm`), keyboard scrubbing, the help overlay, a clean exit.
- **Browser login:** the window opens the real AoC login page, and closing it cancels cleanly.

Not yet verified:
- **Finishing a real login** (with your account) and a real submission.
- **Interactive details:**
  - TUI: mouse support, the `$EDITOR` sample round trip, terminal restore after a crash.
  - GUI: dragging and docking tabs.
- **Platforms:** macOS and Linux builds and runs, including the webview login there.
- (Verified: login, the calendar/star parser, description and sample extraction work against the live site.)
- **Python 3.10:** the Python SDK was tested on 3.12 and 3.14 only.

### Etiquette
- **User-Agent:** AoC asks automated tools to identify themselves, so set `aoc.user_agent` in `.adv/config.toml` to include your contact details.
- **Request rate:** adv throttles requests (3 s apart by default), caches everything, and never re-downloads your input.
- **Don't commit `.adv/cache`:** puzzle text and inputs must not be redistributed. The default `.gitignore` already excludes it.
