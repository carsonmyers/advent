# adv reference

Everything about configuring and using adv in detail. For an introduction, installation and a
walkthrough of an Advent of Code day, start with the [README](../README.md).

- **One binary, two modes:** `adv` with no arguments is a terminal UI; `adv <verb>` is a plain CLI. `advent` (crate `adv-gui`) is a desktop app with the same features.
- **SDKs for Rust, Go, Python, TypeScript, C#, Dart, Erlang and Elixir**, each with a `kit` of puzzle utilities: input parsing, `Grid`, BFS/Dijkstra/A*, intervals, CRT, cycle detection and more. A cross-language test suite keeps them behaving identically. JavaScript solutions use the TypeScript SDK and kit directly (conformance-tested from plain JS). F# solutions get an idiomatic layer over the C# SDK and kit, and Elixir solutions one over the Erlang SDK and kit. Any other language works too: printing the answer is a valid solution.
- **Visualization:**
  - Built-in views: grids, arrays, maps, trees, graphs, code listings, memory and series.
  - A timeline to scrub through your algorithm's steps.
  - Custom renderers for weird puzzles, such as the `asm` view for self-modifying assembly.
- **Advent of Code integration:**
  - Puzzle descriptions, with the sample input and expected answer extracted automatically.
  - Your personal input and your progress, with puzzles that haven't unlocked yet never requested.
  - Submission with a confirmation step.
  - Private leaderboards: join with a code, see your position (fetched at most once per 15 minutes).

> **Status:**
> - Everything is implemented and covered by automated tests: Rust tests across the workspace, plus 92 kit conformance cases in each of the 5 SDKs (and again from JavaScript and F# through their host kits).
> - The GUI, the TUI (in Windows Terminal) and the browser-login window have been exercised on Windows. See [What still needs a manual check](#what-still-needs-a-manual-check) for what hasn't.

## Install

### From a release (no Rust needed)
The README's install commands download the archive for your platform from the GitHub releases.
Each archive holds `adv`, `advent`, an install script and `share/`: the language SDKs, the Rust
SDK crates, the templates and the starter `lib/<lang>/` helpers.

- The install script copies the archive into a folder of its own (Windows:
  `%LOCALAPPDATA%\Programs\adv`, added to your PATH; macOS/Linux: `~/.local/lib/adv`, linked from
  `~/.local/bin`), then runs `adv setup`.
- `adv setup` copies `share/` into your per-user data directory (below), where scaffolded solutions
  import the SDKs from. It replaces the SDKs and templates, and copies `lib/<lang>/` only the first
  time, so your own helpers are never overwritten. On Windows it also adds an **Advent** Start-menu
  entry. If you skip it, the first start of `adv` or `advent` does the same (without the shortcut).
- Options of the scripts (environment variables): `ADV_VERSION=v0.2.0` for a specific release,
  `ADV_ARCHIVE=<file>` to install an archive you downloaded, `ADV_INSTALL_DIR` (Windows) or
  `ADV_PREFIX` (macOS/Linux, default `~/.local`) for the location.
- Linux release builds have no embedded login window (`adv auth login --browser`); paste the cookie
  instead.
- To update, run the installer again (close `advent` first on Windows). To uninstall, delete the
  install folder and, if you like, the data and config folders below.

Releases are built by `.github/workflows/release.yml` when a `v*` tag is pushed (`cargo xtask
dist` per platform). Running the workflow by hand builds the archives as artifacts without
publishing.

### From source
The tools you need:
- **Required:** Rust 1.90+ (edition 2024).
- **Per language you'll write solutions in:** Go 1.24+, Python 3.10+ or Node 23.6+ for TypeScript or JavaScript (Node runs `.ts` files directly), the .NET 10 SDK for C# and F#, Dart 3.14+, Erlang/OTP 27+, or Elixir 1.18+ (on OTP 27+).
- **Linux only:** browser login needs the webkit2gtk/gtk development packages. Without them, build with `--no-default-features`.

```sh
cargo xtask install              # install adv + advent, the SDK and templates (see below)
# or just build them:
cargo build --release            # target/release/adv (CLI/TUI) and target/release/advent (GUI)
cargo xtask dist                 # a release archive for this platform, in dist/
```

`cargo xtask install`:
- installs `adv` (CLI and TUI) and `advent` (GUI) into cargo's bin directory
  (`~/.cargo/bin`, which rustup puts on PATH; it warns if that directory is not on PATH);
- copies the SDKs, the Rust SDK crates and the templates into your per-user data directory
  (below), and `lib/<lang>/` the first time only, so your own helper edits are never overwritten;
- on Windows, adds an **Advent** entry to the Start menu.

Re-run it after pulling changes to update everything. Close `advent` first: Windows can't replace a
running exe. The Start-menu entry points at the installed exe, so it keeps working.

## Quick start

```sh
adv config add-dir ~/advent    # where your solutions live (asks for a contact for the AoC User-Agent)
adv auth login                 # paste your adventofcode.com `session` cookie (or: adv auth login --browser)
adv new rust --name fast       # scaffold a solution for the current puzzle (templates: rust, go, python, typescript, javascript, csharp, fsharp, dart, erlang, elixir)
adv check --watch              # run the samples now and on every save
adv solve                      # run your real input; offers to submit an unknown answer
adv                            # the TUI: browse years/days, open puzzles, watch runs live
```

**Configuration:** like git, adv reads up to three `config.toml` files and merges them **per key**.
The most specific file that sets a key wins: **local** (`.adv/config.toml` of a local project,
below) > **user** > **system** > built-in defaults. adv keeps its data (puzzle cache, state, the
installed SDK and templates) in the per-user data directory:

| platform | user config | system config | data |
|---|---|---|---|
| Windows | `%APPDATA%\adv\config\config.toml` | `%PROGRAMDATA%\adv\config.toml` | `%APPDATA%\adv\data` |
| Linux | `~/.config/adv/config.toml` | `/etc/adv/config.toml` | `~/.local/share/adv` |
| macOS | `~/Library/Application Support/adv/config.toml` | `/Library/Application Support/adv/config.toml` | same folder as the user config |

Relative paths in the local file are relative to the project; relative paths in the user and system
files are relative to the data directory. `ADV_CONFIG_DIR`, `ADV_DATA_DIR` and
`ADV_SYSTEM_CONFIG_DIR` override the locations (an empty `ADV_SYSTEM_CONFIG_DIR` disables the system
level).

```sh
adv config                                  # every file, and every value with the level it comes from
adv config keys                             # the keys and what they do
adv config get aoc.throttle_secs --show-origin
adv config set aoc.user_agent "adv (contact: me@example.com)" --user
adv config unset templates_dir --local      # fall back to the user/system value
adv config add-dir ~/advent [--user]        # a directory searched for solutions
adv config remove-dir ~/advent              # from every level that lists it; also forgets remembered solutions in it
adv config edit [--local|--user|--system]   # open the file in $VISUAL/$EDITOR (created with every key commented out)
```

Writes go to the local level inside a local project, else to the user level. Pass `--local`,
`--user` or `--system` to choose; the system level may need administrator/root rights. Edits keep the
file's comments, and an invalid value is refused before anything is written.

`solution_roots` lists the directories searched for solutions. List as many as you like, in any
layout: each solution's `adv.toml` says which puzzles it solves. Like every other key, the list comes
whole from one level: a local project's own list replaces the user's, and `adv config` shows the
others as overridden.

**Where solutions live:** besides the solution roots, adv remembers every solution you create and
every one you add with **Open folder…** (GUI) or `adv add DIR` (CLI), wherever it is. Opening a
folder that is itself a solution adds just that one; any other folder adds every solution below it.
A new solution is created in `<location>/<name>`, like a new project in an IDE: the folder name
is the solution's name unless you change it, and the location defaults to the folder you used
last. Without one, it defaults to `new_solution_dir` in the config, else the first solution root.
The template you used last is preselected too.

**Local projects:** a directory containing `.adv/` (made by `adv init`) is a self-contained project.
When you run adv at or below one, it uses that directory's cache and state instead of the per-user
ones, and its `.adv/config.toml` adds the local configuration level. `adv init` writes only
`solution_roots` there (with every other key listed, commented out), so your user settings, such as
the User-Agent contact, keep applying. This repository is one, which is how the tests and `examples/` run.

**Editing a solution:** `adv solution` shows a solution's `adv.toml` and whether adv discovers it.
It works on the nearest `adv.toml` at or above the current directory, or the one `--dir PATH` points at:

```sh
adv solution                                # show it, and how it is discovered
adv solution set description "BFS, part 2 reuses part 1"
adv solution set run.command "python -O main.py"     # lists: a TOML array, or words
adv solution set run.env.PYTHONPATH ../lib
adv solution solves add -y 2025 -d 4 -p 1,2
adv solution --dir solutions/fast edit      # open it in $VISUAL/$EDITOR
```

**Logging in:** AoC has no API tokens, so adv uses your browser's `session` cookie. Choose how to provide it:
- **Paste it:** `adv auth login` opens the site and shows where to copy the cookie from (DevTools → Application/Storage → Cookies → `session`). The token is checked against the site, then stored in your OS keyring, or in a file with `--file`.
- **Sign in through adv:** `adv auth login --browser` opens a small login window and reads the cookie itself after you sign in. GitHub and Reddit sign-in work; Google usually blocks embedded browsers.
- **Without logging in:** set `ADV_AOC_SESSION=<token>`, or point `ADV_AOC_SESSION_FILE` at a file containing it.

`adv auth status` shows where the token came from and whether it still works.

## Solutions

A solution is a directory with an `adv.toml`, placed anywhere under one of your solution
directories, in any structure you like. A puzzle can have any number of solutions. If it has only one, adv uses it without
asking; with several, it remembers which one you used last.

```toml
name = "fast"                      # shown in the tree; unique per puzzle part
language = "python"                # informational
description = "BFS with pruning"   # informational

[build]                            # optional, e.g. for compiled languages
command = ["cargo", "build", "--release", "--quiet"]
env = { CARGO_TARGET_DIR = "${ADV_ROOT}/.adv/target" }
lock = "cargo"                     # optional: steps with the same lock name never run at once

[run]                              # working directory = this folder
command = ["python", "main.py"]    # adv appends --part, --verbosity, ...: launchers such as
                                   # `cargo run` / `dotnet run` need a final "--" (adv checks)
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

The SDK guides cover each language's API. Rust has a step-by-step
[tutorial](../crates/adv-sdk/TUTORIAL.md), including visualizations, and a reference guide,
[adv-sdk](../crates/adv-sdk/GUIDE.md). There are also guides for
[Go](../sdk/go/GUIDE.md), [Python](../sdk/python/GUIDE.md) and [TypeScript](../sdk/typescript/GUIDE.md).
The kit API shared by all four is in [sdk/spec/KIT.md](../sdk/spec/KIT.md).

Helpers you write yourself go in `lib/<lang>/`. Every template is already set up to import them.

**Where a solution finds the SDK:** in adv's root, which is your per-user data directory (where
`adv setup` / `cargo xtask install` put the SDKs), or a local project's folder. Most templates
resolve it when the solution runs (`${ADV_ROOT}` in `adv.toml`, e.g. `PYTHONPATH =
"${ADV_ROOT}/sdk/python"`), so a solution keeps working wherever it is copied. The Rust and Go
templates write a relative path to it into `Cargo.toml` / `go.mod` when the solution is created;
a solution copied to a machine where the data directory sits elsewhere relative to it needs that
path updated.

Working examples for every SDK are in [`examples/`](../examples/), including `vm-toggle`, a
self-modifying VM shown with the custom `asm` view.

### Samples
- **Where they come from:** adv extracts each part's sample input and expected answer from the puzzle description.
- **When extraction misses:** sample extraction is a heuristic, so you can add or override samples. Use the Runs view in the TUI, the samples panel in the GUI, or edit `.adv/puzzles/aoc/<year>/<dd>/samples.toml`:
  ```toml
  [[sample]]
  input = "1 2\n3 4\n"
  source = "user"
  expected = { "1" = "10", "2" = "4" }   # the parts it applies to; "" = answer unknown
  ```
  Your file sits on top of the fetched samples: what you add is appended, what you remove from
  a part is hidden there, and an edited fetched sample is replaced by your copy in place. A
  re-fetch updates the fetched samples and keeps your changes. Each input appears once, whatever
  it came from (fetched, typed in, found by the LLM): adding an input that is already there
  only updates its answers, and the newer answers win.
- **Part 2:** a sample applies to part 2 only when the description says so (or you add it).
- **Find samples (LLM):** "✨ Find samples" in the GUI (`A` in the TUI Runs view) has an LLM read
  the description and add the examples it finds. By default it runs the Claude Code CLI
  (`claude -p` with a small model and no tools), so it uses whatever Claude account `claude` is
  signed in to. adv stores no keys. Only the description is sent, never your input. It always
  aims for at least one check per part. Answers the text states are copied. When the text only
  describes what an example does, the answer is worked out from the rules and the sample is
  marked "ai, worked out" (`≈` in the GUI), so check those. A suggestion whose input is not made
  of lines from the text is dropped, and a worked-out answer never replaces an answer that is
  already there. Use another tool by setting
  `ai.command`: it reads the prompt on stdin and prints JSON, and `{schema}` is replaced by the
  answer's JSON schema.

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
| `adv leaderboard [BOARD] [-y YEAR] [--all]` (`adv lb`) · `adv leaderboard join CODE` | your position on your private leaderboards (top 10 plus you; one board or `--all` in full) · join one |
| `adv new [TEMPLATE] [--name N] [--location DIR]` | create a solution in `DIR/N` (defaults: the template and location used last; the parse hint is chosen from your input's shape) |
| `adv add DIR` | remember the solution in `DIR`, or every solution below it |
| `adv fetch` | download the description and input ahead of time |
| `adv auth login [--browser] [--file [PATH]]` · `status` · `logout` | credentials |
| `adv init` | create a local project (`.adv/`) in the current directory |
| `adv setup [--from DIR] [--no-shortcut]` | install the SDKs and templates of a release download (the install scripts run it) |
| `adv config [show \| keys \| get \| set \| unset \| add-dir \| remove-dir \| path \| init \| edit]` | show the configuration (every level, every value's origin) or edit one level (`--local`/`--user`/`--system`) |
| `adv solution [--dir PATH] [show \| get \| set \| unset \| solves add\|remove \| path \| edit]` | show or edit a solution's `adv.toml` |

- The puzzle options `-y YEAR`, `-d DAY`, `-p PART`, `-s SOLUTION` and `-v` go after the verbs that
  use them (`adv check -y 2025 -d 3`). Without a verb, `adv -y 2025 -d 3` opens that puzzle in the TUI.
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
| `<` `>` · `y` · `u` | older/newer year · year picker · refresh the year's stars |
| `L` | private leaderboards of the shown year (←→ board, `u` refresh, `j` join) |
| `c` · `v` | compact grid mode · focus the next view for scrolling |
| `?` · `q` | help · quit |

The full key map is in [crates/adv-tui/GUIDE.md](../crates/adv-tui/GUIDE.md).

## GUI (`advent`)

Run `advent` (or pick **Advent** in the Start menu). It uses the local project at or above the
folder given as its argument (or the current directory), otherwise your per-user configuration. The
first time, it asks for a solution folder. Release builds have no console window, so starting it
from a terminal returns right away.

The GUI has the same model as the TUI:
- **Tree panel:** years, days and solutions. Right-click → New solution… (template, name,
  location with **Browse…**, folder name, puzzle and parts; the template and location are remembered).
- **Open folder…** (top bar): add the solution in a folder, or every solution below it. A folder with
  no solution in it offers to add it as a solution directory (at the level you pick) or to create a
  new solution there.
- **⚙ Config** (top bar, and on the first-run screen): the local, user and system files, each with
  **Create** (written with every key listed, commented out), **Open**, **Open with…** (Windows) /
  **Open in text editor** (macOS), **Show in folder** and **Terminal**. Below them: the values in
  effect and the level each comes from, the solution directories of every level (add and remove), and
  the remembered solutions (forget). Values themselves are edited in the files or with `adv config set`.
- **Puzzle tabs:** one per open puzzle, each with:
  - a resizable description panel
  - an editable samples panel
  - the output area: run selector, status line, zoomable and pannable visualization, and timeline (play/scrub)
  - a log panel
  - **Run real input** and **Submit…** buttons, where Submit shows the answer and asks for confirmation
- **Login dialog:** opens automatically when your session is missing or expired.
- **🏆 Leaderboards** (top bar): your private leaderboards for the year the list shows: your
  position on each, the standings with your row highlighted, ⟳ Refresh (at most once per 15
  minutes, as AoC asks) and a field to join one with its code.

## Development

```sh
cargo test --workspace                 # all Rust tests (unit, integration, e2e with the example solutions)
cargo clippy --workspace --all-targets
cargo xtask sdk-test                   # kit conformance for every SDK (sdk/<lang>/lang.toml)
cargo xtask lang-check python          # protocol probe: template wiring, flags, NDJSON, views
cargo xtask langs                      # language priority list and status (docs/languages/CATALOG.md)
python -I -m unittest discover -s sdk/python/tests
node --test "sdk/typescript/tests/*.test.ts"
(cd sdk/go && go test ./...)
cargo xtask dist                       # a release archive for this platform (dist/)
cargo xtask screenshots                # re-render the README images (docs/images/), headless
```

**Where to read next:**
- [ARCHITECTURE.md](../ARCHITECTURE.md) explains how the crates fit together.
- Each crate has a `GUIDE.md` covering its internals and extension points.
- [PLAN.md](PLAN.md) has the design and the status of each work package.
- [LOG.md](LOG.md) is the full build log.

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
- **Release workflow and install scripts:** the archive layout, `adv setup` and scaffolded
  Python/Rust solutions were checked from a Windows archive built locally; the GitHub workflow,
  `install.ps1` over the network, `install.sh`, and the macOS/Linux archives have not run yet.
- **Private leaderboards against the live site:** the logged-in private-leaderboard page's markup
  (list of boards, join form) was not available while building it; the JSON standings format is
  the documented one.
- (Verified: login, the calendar/star parser, description and sample extraction work against the live site.)
- **Python 3.10:** the Python SDK was tested on 3.12 and 3.14 only.

### Etiquette
- **User-Agent:** AoC asks automated tools to identify themselves, so set `aoc.user_agent` to include your contact details (`adv init` and the first `adv config add-dir` ask; or `adv config set aoc.user_agent "…" --user`).
- **Request rate:** adv throttles requests (3 s apart by default), caches everything, and never re-downloads your input.
- **Don't commit `.adv/cache`:** puzzle text and inputs must not be redistributed. The default `.gitignore` already excludes it.
