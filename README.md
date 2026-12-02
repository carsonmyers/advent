# adv: your Advent of Code companion

Solve [Advent of Code](https://adventofcode.com) in whatever language you like, without the
busywork. adv brings the puzzle, your input and your answers into one place. It re-runs your code
on the examples every time you save, draws what your algorithm is doing, and submits only when you
say so.

![The desktop app: the day's puzzle on the left, its example passing, and a breadth-first search through the real input, drawn step by step](docs/images/gui.png)

<sub>The screenshots show an invented demo puzzle. Advent of Code's own puzzle text isn't redistributed.</sub>

## Why use it

- **The puzzle next to your code.** adv downloads the description and your input, and finds the
  example input and its expected answer in the text for you.
- **Instant feedback.** Save your file and the examples run again: a green ✓ or the wrong answer.
- **Any language.** Ready-made templates for Python, JavaScript, TypeScript, Go, Rust, C#, F#,
  Dart, Erlang and Elixir. Each comes with a toolkit for the usual puzzle chores: parsing input,
  grids, BFS/Dijkstra/A*, intervals, cycle detection and more. Other languages work too: printing
  the answer is enough.
- **See your algorithm.** Put a grid, graph, map or array on screen with one call, then scrub
  through every step.
- **Safe submissions.** Nothing is sent until you confirm. Answers adv already knows are wrong
  (rejected before, or outside a "too high"/"too low" you were told) are refused, so a typo never
  costs you a lockout.
- **Stars and leaderboards.** Your progress for every year, and where you stand on your team's
  private leaderboards.
- **Three ways in.** A desktop app (`advent`), a terminal UI (`adv`) and a command line
  (`adv check`, `adv solve`, …), all working on the same files.

## Install

You need the toolchain of the language you'll solve in (for example Python 3.10+, Node 23.6+,
Go 1.24+, .NET 10 or Rust). adv itself needs nothing else.

**Windows** (PowerShell):

```powershell
irm https://github.com/carsonmyers/advent/releases/latest/download/install.ps1 | iex
```

**macOS and Linux:**

```sh
curl -fsSL https://github.com/carsonmyers/advent/releases/latest/download/install.sh | sh
```

This installs `adv` and `advent` and puts them on your PATH. It also installs the language SDKs and
templates your solutions build on. On Windows you also get an **Advent** entry in the Start menu.
Run the same command again to update.

<details>
<summary>Can't use the one-liner?</summary>

Download the archive for your platform from the
[Releases page](https://github.com/carsonmyers/advent/releases) (you need to be signed in to
GitHub while the repository is private), unpack it, and run the installer inside it:
right-click `install.ps1` → **Run with PowerShell** on Windows, or `sh install.sh` on macOS and Linux.

To build from source instead, see [Install from source](docs/REFERENCE.md#from-source).
</details>

## Your first day

From December 1st, a new puzzle unlocks every day at midnight US Eastern time: 12 puzzles a year
since 2025, 25 before that. Each puzzle has two parts, and the second one appears once you've
solved the first. Here's a day with adv.

### 1. Log in and pick a folder

Start the desktop app (**Advent** in the Start menu, or `advent` in a terminal). The first time, it
asks where to keep your solutions and for your adventofcode.com login. From a terminal instead:

```sh
adv config add-dir ~/advent   # where your solutions will live
adv auth login                # log in on the site, then paste your session cookie
```

Advent of Code has no API keys, so adv uses the `session` cookie your browser gets when you log in.
`adv auth login` opens the site and shows where to copy it from (your browser's developer tools →
Application/Storage → Cookies). adv checks it and keeps it in your system's keychain.
`adv auth login --browser` signs you in through a small window instead; GitHub and Reddit sign-in
work there.

### 2. Read the puzzle

Click today's day in the list (desktop app), or select it and press Enter (`adv`). In a plain
terminal, `adv challenge` prints it. adv picks out the examples as *samples*, with their expected
answers.

### 3. Create a solution

In the desktop app, right-click the day → **New solution…**. In the terminal UI, press `n`. Or:

```sh
adv new python    # or: javascript, typescript, go, rust, csharp, fsharp, dart, erlang, elixir
```

You get a small project in your solutions folder with `part1` and `part2` to fill in. Open it in
your usual editor:

```python
def part1(inp, ctx):
    lines = inp.lines()     # also inp.grid(), inp.ints(), inp.sections(), inp.parse_lines("{:w} {:d}")…
    return len(lines)

def part2(inp, ctx):
    raise NotImplementedError
```

### 4. Make the examples pass

Every time you save, adv runs your code on the samples again. The app and the terminal UI show the
result live. In a plain terminal:

```text
$ adv check --watch
▶ pydemo · 2015 day 1 part 1 · 1 sample(s)
  │ [info] 3 lines
sample 1  PASS  3  (244.6 ms)
all 1 sample(s) passed
```

If an example wasn't picked up, add it in the samples panel. If you have the
[Claude Code](https://claude.com/claude-code) CLI signed in, **✨ Find samples** can also have it
read the text for you.

### 5. Run your input and submit

Click **Run real input**, then **Submit…** in the app. In the terminal UI, press `R`, then `S`. Or
run `adv solve`. Your input is downloaded once and kept. Nothing is submitted until you confirm.
A correct answer earns a star and unlocks part 2: back to step 4.

### 6. See how your colleagues are doing

Ask whoever runs your team's private leaderboard for its join code:

```sh
adv leaderboard join 123456-0a1b2c3d
adv lb                                 # where you stand
```

In the app, use 🏆 **Leaderboards**; in the terminal UI, press `L`. You join a leaderboard once and
stay on it every year; the standings are per year. adv refreshes them at most once every 15
minutes, as Advent of Code asks.

## A tour

### Desktop app (`advent`)

The year's days are on the left, with your stars. Each open puzzle gets a tab:

- the description;
- the samples and their results;
- the run you're looking at, with its visualization and a timeline to play or scrub;
- the log.

![The leaderboards window: your position on each board and the standings, with your row highlighted](docs/images/gui-leaderboard.png)

### Terminal UI (`adv`)

The same, in a terminal. It's handy over SSH or next to your editor.

![The terminal UI: the list of days, and the real input's shortest path through the maze](docs/images/tui.svg)

![The terminal UI's description view](docs/images/tui-description.svg)

| key | does |
|---|---|
| ↑ ↓, Enter | move in the list; open a day (and run its samples) |
| `1` `2` `3` `4` | Description · Output · Log · Runs |
| `r` · `R` · `S` | run the samples · run the real input · submit (asks first) |
| `n` · `p` | new solution · pick another solution |
| ← → · space | step through the visualization · play/pause |
| `<` `>` · `L` | previous/next year · leaderboards |
| `?` · `q` | all keys · quit |

![The leaderboards in the terminal UI](docs/images/tui-leaderboard.svg)

### Command line

Without flags, every command works on the puzzle you're on: it moves to part 2, then to the next
day, as you solve them. Add `-y 2024 -d 5 -p 2` to choose another.

| command | does |
|---|---|
| `adv check [--watch]` | run the samples (again on every save with `--watch`) |
| `adv solve` | run your real input and offer to submit the answer |
| `adv submit [ANSWER]` | submit an answer (asks first) |
| `adv challenge` | print the puzzle |
| `adv new [LANGUAGE]` | create a solution |
| `adv progress` · `adv list` | your stars for a year · your solutions |
| `adv leaderboard` · `adv lb join CODE` | your private leaderboards · join one |
| `adv auth login` · `adv auth status` | log in · check your login |

Every command has `--help`; the [reference](docs/REFERENCE.md#cli) lists them all.

## Visualize your solution

Samples run with visualization on, so one call is enough to watch your algorithm work. In Python:

```python
from adv.kit import bfs

def part1(inp, ctx):
    g = inp.grid()
    g.show(ctx, "map")                   # the grid, live: later g[p] = v updates it
    start, goal = g.find("S"), g.find("E")
    r = bfs(start, lambda p: [q for q in g.neighbors4(p) if g[q] != "#"],
            lambda p: p == goal, viz=(ctx, "map"))   # animates the search, then the path
    return r.dist[goal]
```

Every language's toolkit has the same functions. For Rust, the
[tutorial](crates/adv-sdk/TUTORIAL.md) walks through every kind of view, step by step.
Visualization costs nothing when it's off. Real
inputs don't visualize unless you ask: set `real_verbosity = 2` in your configuration
(`adv config set real_verbosity 2`).

## Good to know

- **Be kind to the site.** Advent of Code asks that you don't share your input or the puzzle text,
  and that tools don't hammer the server. adv caches everything, keeps requests a few seconds
  apart, and never re-downloads your input. It also asks for a contact address to send with its
  requests, as the site requests.
- **Your solutions are yours.** They live in your own folder, one small project per solution, so
  you can version them with git like anything else. Several solutions per puzzle are fine.
- **More detail:** [docs/REFERENCE.md](docs/REFERENCE.md) covers configuration, solution manifests,
  samples, every command and key, and the per-language SDK guides.

## Contributing

adv is a Rust workspace. [ARCHITECTURE.md](ARCHITECTURE.md) explains how the pieces fit, every
crate has a `GUIDE.md`, and the [reference](docs/REFERENCE.md#development) lists the test commands.
`cargo xtask screenshots` re-renders the images above, and `cargo xtask dist` builds a release
archive.
