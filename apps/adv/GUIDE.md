# adv (CLI) — guide
**Purpose / where it fits:** the `adv` binary. With no verb, [`main.rs`](src/main.rs) starts the TUI
(`adv_tui::run`). With a verb, it calls [`cli::run`](src/cli/mod.rs), which is the plain-text CLI covered here.
The CLI is a thin front end over `adv-core` (project, registry, runner, verdict, state, cursor, samples,
scaffold, shape), `adv-provider` (AoC), `adv-auth` (credentials), `adv-watch` (`check --watch`) and `adv-viz`
(the `-vv` scene render). It does not use `adv-app`; the TUI and GUI do.

## Module map
| file | key items |
|---|---|
| [src/cli/mod.rs](src/cli/mod.rs) | `Cli`/`TargetArgs`/`Verb`/`AuthAction` (clap; `TargetArgs` is flattened into the puzzle verbs only, and the top-level copy is for the TUI: `Cli::parse_args`/`try_parse_args` reject it before a verb), `run` (error printing and exit codes), `dispatch`, `Ctx` (runtime, project, registry, state, provider, flags), `make_provider` (token from `DefaultStore` on demand), `Exit`, `OFFLINE_ENV`, `hint_for`/`provider_hint`, `interactive`, `part_label` |
| [src/cli/style.rs](src/cli/style.rs) | global color switch (`init`, `enabled`), `Tone`, `paint`, `paint_with` (pure) |
| [src/cli/target.rs](src/cli/target.rs) | `query` (flags → `TargetQuery`), `resolve_run` (Run / Choose prompt / NoSolution → scaffold offer), `resolve_part`, `remember` (cursor + last solution) |
| [src/cli/check.rs](src/cli/check.rs) | `extracted_samples` (provider, with an offline fallback hint), `merged_samples`, `user_samples_path`, `no_samples_help`, `run_samples`, the `--watch` loop (`watch_loop`, `on_event`, `prepare`) |
| [src/cli/solve.rs](src/cli/solve.rs) | `solve`, `submit_verb`, `submit_answer` (judge → confirm → submit → record → advance), `expected_real` (history + answer from a cached page), `LastAnswers` (`.adv/cli-last.toml`), `outcome_message`, `submission_result` |
| [src/cli/output.rs](src/cli/output.rs) | pure: `event_line`, `verdict_line`, `is_failure`, `status_problem`, `fmt_duration`, `render_scene`; async `stream_run`; `print_scene` |
| [src/cli/render.rs](src/cli/render.rs) | pure: `render_doc` (Doc → wrapped `StyledLine`s), `line_to_string`, `doc_to_string` |
| [src/cli/challenge.rs](src/cli/challenge.rs) | `render_description`, `render_samples`, `wrap_width` |
| [src/cli/list.rs](src/cli/list.rs) | `tree_lines` (set → day → part → solutions, ★, registry errors) |
| [src/cli/progress.rs](src/cli/progress.rs) | `star_table` (25 or 12 days, 5 per row), `local_stars` (offline fallback) |
| [src/cli/leaderboard.rs](src/cli/leaderboard.rs) | `adv leaderboard [BOARD] [-y YEAR] [--all]` (alias `lb`) and `adv leaderboard join CODE`: pure `board_lines` (header with your position, freshness, the top `TOP` = 10 plus your row after `…`, or everyone for `--all` / one named board), `freshness`, `pick` (id or name substring); the provider debounces fetches to one per 15 min, and on a fetch error the cached list/standings are shown with a note |
| [src/cli/new.rs](src/cli/new.rs) | `scaffold_flow` (shared with check/solve), `parse_parts` |
| [src/cli/fetch.rs](src/cli/fetch.rs) | `samples_summary` |
| [src/cli/auth.rs](src/cli/auth.rs) | `AocValidator` (the `TokenValidator` adapter), `map_validation_error`, login/status/logout |
| [src/cli/init.rs](src/cli/init.rs) | `adv init` (a local `.adv/` project), `user_agent_with_contact`, `ask_contact` |
| [src/cli/setup.rs](src/cli/setup.rs) | `adv setup [--from DIR] [--no-shortcut]`: `adv_core::bundle::install_data` from the release bundle next to the binary (`share/`), the Windows Start-menu entry for `advent`, next-step hints. `main.rs` also runs `bundle::ensure_installed` before any other verb, so an unpacked release works without the install script |
| [src/cli/config.rs](src/cli/config.rs) | `adv config`: `LevelArgs` (`--local`/`--user`/`--system`, default `Project::default_level`); `show` (levels, every key with its origin, unknown keys, templates, solution roots in effect and overridden ones, remembered solutions), `keys`, `get [--show-origin]` (exit 1 when unset), `set`, `unset`, `add-dir` (warns when a more specific level's list applies), `remove-dir` (every level that lists it, plus remembered solutions at or below it), `path`, `init`, `edit` |
| [src/cli/solution.rs](src/cli/solution.rs) | `adv solution [--dir PATH]`: `manifest_path` (a dir, the file, or the nearest `adv.toml` at or above the cwd); `show` (fields, and how the project discovers it: under a root, remembered, not loaded, or not discovered), `keys`, `get`, `set`, `unset`, `solves add\|remove`, `path`, `edit` |
| [src/cli/editor.rs](src/cli/editor.rs) | `open_for_editing`: `$VISUAL`, else `$EDITOR` (waited for), else `open::that_detached` |
| [tests/e2e.rs](tests/e2e.rs), [tests/bin/echo.rs](tests/bin/echo.rs) | e2e tests and the `adv-e2e-echo` helper solution |

## Data flow & concurrency model
- **One runtime per invocation.** `Ctx::load` builds a multi-thread tokio runtime. Verbs are synchronous code
  that `block_on`s the async parts (provider calls, runs). Prompts (`inquire`) run outside `block_on`.
  `Runner::start` spawns onto the current runtime, so it is always called *inside* `block_on`.
- **Target resolution:** `-y/-d/-p/-s` → `TargetQuery` → `adv_core::cursor::resolve`, with
  `CursorContext { today: provider.current(now), puzzles_in_set: days_in_year, parts_per_puzzle: 2 }`.
  - `Choose` → `inquire::Select` with the preselection. Without a terminal it is an error that lists the
    candidates and asks for `-s`.
  - `NoSolution` → offer `scaffold_flow`. Without a terminal it prints an `adv new -y … -d …` hint and exits 1.
  - After resolving, `check` and `solve` save `state.cursor` and `last_solution`.
- **Samples (check):** `provider.description(id, false)` (cache-first) supplies the extracted samples, which are
  merged with `.adv/puzzles/aoc/<y>/<dd>/samples.toml` via `SampleSet::merged`. If the provider fails (not logged
  in, locked, offline), only the user samples are used and a note is printed on stderr. With no samples at all,
  the overrides path and the TOML format are printed and the exit code is 2.
- **Runs:** `stream_run` prints events as they arrive:
  - build output is dimmed (`build │`);
  - plain stdout lines are printed as `│ text`;
  - `log` messages as `│ [level] msg`;
  - stderr in red.

  With `-vv`, protocol messages also go into an `adv_viz::Timeline::with_builtins()`, and the live scene is
  printed compactly (grids as rows, arrays inline, maps as `k = v`, text verbatim, anything else as clipped
  JSON, then `values:`).
  Verbosity is `max(config.sample_verbosity | real_verbosity, -v count)`. The scene render needs `-vv`
  explicitly.
- **Exit codes:**
  - 0 = ok;
  - 1 = a failing sample, a run error, a rejected or known-wrong answer, or any error;
  - 2 = no samples.

  `run` never returns `Err` to `main`. It prints `error: …`, the `caused by:` chain and a `hint:`, then calls
  `process::exit`. `Exit(code)` is a silent exit for failures that were already reported.
- **solve / submit:** the answer is judged against `state.expected_real(part)`, plus the "Your puzzle answer
  was" answer from the description *only if it is already cached* (`day_cache_dir/description.html` exists).
  - `Pass`: nothing to do (and `solved` is recorded).
  - `Fail` / `KnownWrong`: never submitted, exit 1, even with `--submit` / `--yes`.
  - `Unknown`: confirm with `[y/N]` (default No; with no terminal → no submit, plus a hint), then
    `provider.submit`, then `record_submission`. On `Correct` the cursor moves to `next_part`.

  The last real-run answer per part is written to `.adv/cli-last.toml`, a CLI-owned file, because `State` is
  adv-core's contract. `adv submit` without an answer uses it.
- **`check --watch`:** `adv_watch::Watcher` runs on `project.solution_roots()`. Samples are run as a pinned future
  inside a `select!` that also listens to watcher events and `ctrl_c`.
  - `SolutionsChanged` containing our id → the future is dropped (which drops the `RunHandle` and kills the
    process tree), and the samples are re-run.
  - `ManifestsChanged` → re-discover, `set_registry`, re-run.
  - Ctrl-C → exit 0.

  The screen is cleared before each run, only when stdout is a terminal. User sample overrides are re-read on
  every run. The description is loaded once.
- **Credentials:** `make_provider`'s `TokenFn` calls `DefaultStore::default().load("aoc")` on every request.
  `ADV_OFFLINE=1` makes it return `None`, so nothing is ever sent to AoC (cached data still works; the tests use
  this).
- **Color:** turned off by `--no-color`, a non-empty `NO_COLOR`, or a stdout that is not a terminal. The pure
  renderers take `color: bool`.

## Extension points
### How to add a verb
1. Add a variant to `Verb` in [src/cli/mod.rs](src/cli/mod.rs). The doc comment becomes the `--help` text, and
   verb-local flags go in the variant.
2. Create `src/cli/<verb>.rs` with `pub fn run(ctx: &mut Ctx, …) -> anyhow::Result<()>`, and add `mod <verb>;`.
3. Dispatch it in `dispatch`. Verbs that need no project (like `init` and `auth`) go in the first `match`;
   everything else gets a `Ctx`.
4. Use `target::resolve_part` when you need only the puzzle, or `target::resolve_run` when you need a solution.
   Use `ctx.rt.block_on(...)` for provider calls. Return `Err(Exit(n).into())` for a failure you already
   printed, and plain `anyhow` errors otherwise. Wrapping a `ProviderError` keeps the login/unlock hints.
5. Put formatting in pure functions taking `color: bool`, with unit tests. Add an e2e test in
   [tests/e2e.rs](tests/e2e.rs) (it must run offline).

### Other extension points
- **New style:** add a `Tone` and its `content_style` arm.
- **New view kind in `-vv`:** add a downcast arm to `output::render_scene`.

## Testing
- `cargo test -p adv` runs:
  - **25 unit tests:** doc rendering (wrapping, tones, glued punctuation, code blocks, lists, links, rules),
    verdict and event lines, durations, the scene render, the star table (25/12), the list tree with registry
    errors, sample and description rendering (including the part 2 locked note), submit outcome text, the
    known-wrong guard, the `cli-last.toml` round-trip, part parsing, the validator error mapping, the UA
    contact, hints, and clap parsing.
  - **19 e2e tests** (`tests/e2e.rs`) that run the real binary in temp projects with `ADV_OFFLINE=1`,
    `NO_COLOR=1`, a null stdin (non-interactive), and `aoc.base_url = http://127.0.0.1:9`:
    - `init` (idempotent), `list` (with a broken manifest), the per-user config outside a project (`config add-dir`/`remove-dir`; every run is isolated with `ADV_CONFIG_DIR`/`ADV_DATA_DIR`/`ADV_SYSTEM_CONFIG_DIR`);
    - configuration levels: system < user < local precedence, `get --show-origin`, `set`/`unset` per level, refused
      keys/values, `-y` on `config` rejected, `show` (levels, origins, overridden roots, unknown keys), comments kept,
      `remove-dir` of a remembered solution and of a missing directory, `path`;
    - `adv solution`: show and discovery, `set`/`get`/`solves add|remove` keeping comments, invalid edits refused;
    - `check` pass/fail exit codes, the cursor saved and reused, `-vv` logs and the grid render, no samples
      (exit 2), several candidates (needs `-s`), no solution (`adv new` hint);
    - `solve` with no input, then from a cached input (no submit without a terminal), `submit` using the
      last answer, known-wrong answers and out-of-bounds answers refused even with `--yes`/`--submit`;
    - `progress` offline fallback (50/24 stars), `challenge` offline error, `challenge --sample` from user
      samples, `fetch` offline error;
    - `new` from a fixture template (including the cached-input `parse_hint`), `auth status`;
    - the Go demo (`examples/go-demo`, skipped without `go`) and the plain Python demo
      (`examples/plain-demo`, skipped without `python`). Both are used in place, by pointing
      `solution_roots` at their absolute path.
- **The `adv-e2e-echo` helper.** It is a plain `[[bin]]` of this crate (`test = false`, built automatically by
  `cargo test -p adv`, found through `CARGO_BIN_EXE_adv-e2e-echo`). That was simpler than a
  `required-features` gate, which `cargo test -p adv` would not build without `--features`. The downside: a
  `cargo install` of this package also installs it.
- `cargo clippy -p adv --all-targets` is clean.

## Known limitations / TODO
- **Untested paths.** Real submits, login, and the provider-success paths of `challenge`/`fetch`/`progress` are
  exercised only through unit-tested formatting (no network in tests). Interactive prompts are not covered by
  tests.
- **`list`** marks ★ from local state only (no provider progress lookup).
- **Scaffolding.** After `check`/`solve` offer to scaffold, the command stops. Run it again to use the new
  solution.
- **`init`** does not create `lib/<lang>/` (no source to copy it from). Templates are expected in `templates/`.
- **`--watch`**:
  - it does not react to edits of the user sample overrides file (it is outside the solution roots), but it
    re-reads that file on every run;
  - only the solution selected at start is followed.
- **Display width** counts chars, so wide CJK or emoji text in descriptions may wrap early or late.
- **`auth login --browser`** opens the embedded login window (`adv_auth::webview::login_browser_blocking`, cargo
  feature `webview-login`, **on by default**). It is called on the main thread outside the tokio runtime, as the
  webview's event loop requires. A build with `--no-default-features` prints a note and falls back to pasting the
  cookie. On Linux the feature needs the webkit2gtk/gtk dev packages.
