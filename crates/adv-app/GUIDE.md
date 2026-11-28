# adv-app — guide
**Purpose / where it fits:** the engine behind the interactive front ends (`adv-tui`, `adv-gui`).
`AppCore` owns a tokio runtime on a background thread and wires together discovery
(`adv_core::Registry`), the watcher (`adv-watch`), the runner (`adv_core::run`), the provider
(`adv-provider`), credentials (`adv-auth`), timelines (`adv-viz`) and `.adv/state.toml`. Front ends
send `Command`s, drain `Event`s once per tick/frame, and read the `TreeModel` and the
`PuzzleSession`s synchronously.

## Module map
| file | key items |
|---|---|
| [src/lib.rs](src/lib.rs) | contract types (`Command`, `Event`, `RunKey`, `RunRecord`, `PuzzleSession`, `TreeModel`…, `AppOptions`); `AppCore` (`start`, `start_with`, `start_with_services`, `send`, `drain_events`, `tree`, `open_sessions`, `with_session`, `with_scene`, `scene_for`, `provider_labels`, `parts_per_puzzle`, `web_url`, `registry`, `templates`, `select_set`); `Services`; `AocValidator`; helpers `RunRecord::new`, `PuzzleSession::{run, runs_for, is_running, visible_parts}` |
| [src/engine.rs](src/engine.rs) | `Shared` (UI-visible locks), `Slot` (session + run generations + scene cache), `Inner` (command handlers, provider calls, discovery, watcher, state saving), `run` (main loop) |
| [src/runs.rs](src/runs.rs) | `batch` (runs a list of inputs for one part/solution), `Sink` (folds `RunEvent`s into a `RunRecord`, coalescing), `THROTTLE` |
| [src/tree.rs](src/tree.rs) | `build` (the `TreeModel`), `aggregate` (badge verdict) |
| [tests/app.rs](tests/app.rs), [tests/bin/fake.rs](tests/bin/fake.rs) | integration tests and their helper solution binary |

## Using AppCore from a UI
```rust
let core = AppCore::start(project, AppOptions { waker: Some(Arc::new(move || ctx.request_repaint())), ..Default::default() })?;
// every frame / tick:
for ev in core.drain_events() {
    match ev {
        Event::AuthRequired => show_login = true,          // then core.send(Command::Login { token })
        Event::Error(m) | Event::Notice(m) => toast(m),
        Event::Submitted { outcome, .. } => toast(format!("{outcome:?}")),
        Event::Scaffolded { dir } => toast(format!("created {}", dir.display())),
        _ => {}                                             // TreeChanged / SessionChanged / Run: just redraw
    }
}
draw_tree(&core.tree());
for id in core.open_sessions() {
    core.with_session(&id, |s| draw_tab(s));               // keep the closure short
}
core.with_scene(&part, &key, Some(frame), |scene| draw_scene(scene));   // timeline scrubbing
```
A crossterm TUI can instead block on its input stream with a short timeout (e.g. 50 ms) and drain
events each tick; the waker is optional.

### Reading
* `tree()` clones the tree (a few hundred small nodes). Sets are **newest first**. Each set lists
  every puzzle `1..=puzzles_in_set` (locked ones have `locked = true`) plus any puzzle a solution
  claims. Every puzzle lists parts `1..=parts_per_puzzle`.  solutions. Parts without solutions have empty
  `solutions`. `stars` is `None` while the set has no progress data (see "Progress" below), otherwise
  the higher of the provider's progress and the number of parts known solved locally. `downloaded`
  says whether the description is cached ("read"); `TreeSet.progress` / `fetched_at` describe the
  set's progress data. `sample_verdict` is the **worst** verdict over the latest sample runs of that solution
  (Fail > KnownWrong > NoAnswer > Unknown > Pass).
* `with_session(id, f)` locks one session; run tasks wait for that lock, so do not do slow work in
  `f`.
* `with_scene(part, key, frame, f)`: `frame = None` gives the live scene. `Some(i)` gives the scene
  after frame `i`, and the last reconstructed scene is cached per run, so a paused scrubber costs
  nothing. `scene_for` is the cloning variant.
* `RunRecord.verdict` is `Some` only for runs that exited (with any exit code). It is `None` for
  build failures, timeouts, cancels and spawn failures; check `outcome.status`.

### Events
| event | meaning |
|---|---|
| `TreeChanged` | `tree()` changed: discovery, progress data **and every `ProgressStatus` transition** (Unknown/Known → Loading → Known/Failed), titles, `downloaded`, a badge, solved parts |
| `SessionChanged(id)` | something in that session changed: description, samples, selection, `last_error`, run output. Also sent after `Close(id)` (the session is then gone) |
| `Run { part, key, event }` | lifecycle of a run: `Started`, `BuildFinished`, `Spawned`, `Truncated`, `Finished`. The state is already applied. **Output events are not forwarded**: `Line`, `Stderr` and `BuildOutput` are folded into the record, and a `SessionChanged` is emitted at most every 30 ms while output keeps arriving (plus once when it stops). A queued input of a cancelled batch gets a synthetic `Finished(Cancelled)` |
| `Submitted` | the provider answered; the state is already recorded |
| `Scaffolded { dir }` | a new solution was created; the tree is rediscovered right away |
| `AuthRequired` | the provider said not logged in / session expired, or a progress fetch was wanted (startup, `select_set`, `RefreshSet`) but there is no token. Emitted **once per occurrence**: not again until a `Login` succeeds or an authenticated call (submit, fetch, progress) succeeds |
| `LoggedIn { user }` | `Login` validated and saved the token |
| `Notice` / `Error` | user-facing messages (`Locked` provider errors and "nothing to run" are notices) |

### Commands
| command | behaviour |
|---|---|
| `Open(id)` | creates the session immediately (user samples, selection from `state.last_solution` else the first candidate, `has_real_input`), persists `open_tabs`, then in the background sniffs the cached input, loads the description (cache or fetch; skipped when locked or offline), merges extracted + user samples, and **runs the samples** of the first unsolved, visible part that has a selection (else the highest selected part). Accepted answers shown on the page are copied into `state.solved` |
| `Close(id)` | cancels its runs, removes it, persists `open_tabs` |
| `RunSample { part, solution, sample }` | runs the part's samples (all, or one merged index) with `sample_verbosity`. Inputs run **in order in one task**, building only for the first. Records of sample indices that no longer apply to the part are dropped |
| `RunReal { part, solution }` | fetches the input if needed (offline: cache only), then runs it with `real_verbosity`. **Only ever started by this command** |
| `Cancel { part }` | cancels every in-flight run of that part |
| `Submit { part, answer }` | judged locally first: KnownWrong (rejected before / outside bounds) and Fail (differs from the accepted answer) are refused with `Error`; an already accepted answer gives a `Notice` and is not sent. Otherwise `provider.submit` → `state.record_submission` (+ `cursor`) → `Submitted`. On Correct/WrongLevel: description refresh (part 2 appears), progress re-fetch, tree rebuild |
| `Fetch(id)` | force-refreshes the description and fetches the input |
| `PickSolution { part, solution }` | updates the selection and `state.last_solution`, re-runs the samples |
| `SetSample { puzzle, index, sample }` / `RemoveSample { part, index }` / `ResetSamples(puzzle)` | edit `.adv/puzzles/<event>/<set>/<dd>/samples.toml` through `SampleSet::{set_sample, remove_sample, reset}` (indices are merged-list indices; editing a fetched sample hides it and stores a copy with `replaces`; removing hides a fetched sample for that part or takes the part off a user sample; reset un-hides and drops the copies). The session samples are re-merged and **nothing runs**: results follow their sample to its new index (`Merged::index_map`); a changed answer re-judges the stored answer (and the tree badge), a changed input sets `RunRecord::stale`, a sample gone from the part drops its results. In-flight runs whose index moves are cancelled. A description re-fetch remaps results the same way |
| `Scaffold(req)` | `adv_core::scaffold::scaffold`, `Scaffolded`; the dir is remembered (`State::record_scaffold`: `known_solutions`, `last_template`, `last_solution_parent`), `new_solution_defaults` refreshed, watcher restarted, rediscovery |
| `AddSolutions(dir)` | `adv_core::registry::scan` (the dir itself if it is a solution, else every solution below it); each is remembered in `known_solutions`; a `Notice` (or `NoSolutionsFound(dir)` when none, which the GUI turns into a dialog and the TUI into an error), watcher restart, rediscovery |
| `ForgetSolution(dir)` | drops the remembered solutions at or below `dir` from `known_solutions`; a `Notice` (or `Error` when none), watcher restart, rediscovery |
| `ReloadConfig` | `Project::reload` into `Shared::project` (root and kind never change); new-solution defaults, watcher and discovery follow the new solution roots. A changed `aoc.*` gives a `Notice` (the provider keeps its settings until restart). A broken file gives an `Error` and the previous configuration stays |
| `Login { token }` | `adv_auth::login_with_token` (keyring; if the keyring is unavailable, the default token file), then forced progress of the open sets, the startup fetches that needed a token (missing sets, the daily check) and missing descriptions |
| `Refresh` | `ReloadConfig` (or, if the configuration does not load, plain rediscovery) + forced progress re-fetch (`refresh_progress`) for the sets of open puzzles |
| `RefreshSet(set)` | manual per-set refresh: `Loading` at once (cached stars stay visible), a forced `refresh_progress` at the front of the fetch queue, then `Known` (new `fetched_at`) or `Failed(msg)`. The rebuild re-derives the set list (`provider.sets(now)`) and `locked` (`is_unlocked(now)`), so newly released puzzles appear. Offline: a `Notice`, nothing fetched |

| `ViewLeaderboards(set)` | the user looks at the set's private leaderboards: the first time per set, the provider caches (`cached_memberships`, `cached_leaderboard`) fill `leaderboards(set)` at once; then, unless everything is younger than 15 min (`LbModel::due`), a background task fetches the boards list and each board's standings one at a time (`Loading` → `Known`; per-board errors are kept on the board). Offline / already loading: nothing. No token: `AuthRequired` |
| `RefreshLeaderboards(set)` | the same, but a `Notice` says when nothing may be fetched yet ("updated 4 min ago … next in 11 min"), when it is already loading or offline, and fetch errors are also `Error`s |
| `JoinLeaderboard { code, set }` | `provider.join_leaderboard`, `joining` while in flight; on success a `Notice` ("joined …") and the new board's standings for `set` are fetched; a rejected code is an `Error` |

Leaderboards are read with `AppCore::leaderboards(set) -> LeaderboardsView` (a clone, no IO): `status`,
`listed` (the boards list is known; until then an empty `boards` means "don't know"), `me` / `user`
(your member id and progress-page name, to find you), `boards: Vec<BoardView>` (`board`, `data`,
`fetched_at`, `error`, `position(view)`), `oldest()`, `next_refresh(now)` and `best_position()`. Every
change emits `Event::LeaderboardsChanged`. Nothing is fetched until some front end sends
`ViewLeaderboards`. The model lives in `Shared::leaderboards` ([src/leaderboards.rs](src/leaderboards.rs)),
written only by the engine and never while `Inner::st` is held.

A new run in the same `(part, RunKey)` slot cancels the batch that owned the slot. Because a batch
is cancelled as a whole, re-running sample 0 alone while all samples are running also cancels the
queued ones (they end `Cancelled`).

## Data flow & concurrency model
* **Threads.** `start` builds a 2-worker multi-thread runtime and a thread `adv-app` that runs
  `engine::run` in `block_on`. Commands travel over an unbounded mpsc channel; the loop also
  `select!`s over the watcher channel. Handlers do their synchronous part in the loop (so commands
  apply in order) and `tokio::spawn` anything that awaits (provider calls, runs, scaffolding).
* **Shared state** (`engine::Shared`): `events: Mutex<Vec<Event>>` (each push calls the waker
  outside the lock), `tree`, `tabs` and `registry` behind `RwLock`s, and
  `sessions: RwLock<HashMap<PuzzleId, Arc<Mutex<Slot>>>>`. **Lock order:** engine state
  (`Inner::st`) → a session slot → the shared UI locks. Nothing is held across `.await`.
* **Runs.** `start_batch` takes a generation number. Under the engine lock and then the slot lock,
  it registers a cancel switch (`watch::Sender<bool>`) for every key, cancelling the previous owner,
  and inserts fresh `RunRecord`s. The batch task applies events only while the slot's generation
  still matches, so a superseded run can never write into its successor's record. Events already
  queued are folded in under one lock (up to 4096).
* **Verdicts.** Samples are judged against `Sample.expected`. Real runs are judged against
  `state.expected_real(part)`, falling back to the description's "Your puzzle answer was",
  evaluated when the run finishes.
* **Watcher.** `SolutionsChanged(ids)` re-runs the samples of every part whose selected solution is
  in `ids`. `ManifestsChanged` → rediscover → `watcher.set_registry` → fix selections (keep valid
  ones, else last used, else first) → `TreeChanged`. Manifest errors are reported once each.
* **Progress.** See "Progress: cache, fetch and refresh policy" below.
* **Read/unread.** `EngineState::downloaded` is filled at startup from
  `provider.has_cached_description` for every puzzle in the tree, extended after each successful
  `description()` (Open, Fetch, Login, Submit) and re-scanned for a set after its progress is fetched.
  A change emits `TreeChanged`.
* **Titles.** At startup, puzzles in `downloaded` are read through `provider.description(id, false)`
  (no network for cached pages) to fill in titles.
* **State.** Every mutation marks the state dirty; a saver task writes it 150 ms later (debounced),
  and it is flushed on shutdown. Restored `open_tabs` are reopened before `start` returns.
* **Shutdown.** Dropping `AppCore` sends `Shutdown`, cancels all runs, drops the watcher, saves the
  state and shuts the runtime down (2 s), which kills any remaining process trees.

## Progress: cache, fetch and refresh policy
Implemented in [src/engine.rs](src/engine.rs) (`request_progress`, `enqueue`, `proactive_fetches`,
`fetch_worker`, `run_fetch`).
* **Startup (sync, in `start`):** `provider.cached_progress(set)` for every `provider.sets(now)` (no
  network, no TTL; AoC reads `progress.toml`). Cached sets are `Known` with their `fetched_at`, the
  rest `Unknown`. This also runs offline.
* **Proactive fetch (background, not offline):** every set without cached data is queued, newest
  first. Once per **local** day (`state.last_new_challenge_check != today`) the newest set is queued
  first as a forced `refresh_progress` (new puzzles appear there; AoC's `sets(now)` reveals a new year
  by itself); if that set is also missing it is fetched once, not twice. The date is recorded only after
  that fetch succeeds, so a failed check is retried at the next start. No release schedule is modelled
  beyond `sets(now)` / `is_unlocked`.
* **No token:** nothing is fetched, one `AuthRequired` is emitted, the sets stay `Unknown` and the daily
  check waits. A `Login` re-runs the proactive step.
* **One at a time:** a single worker task runs the queue (the provider throttles anyway). User requests
  (`RefreshSet`, `Refresh`, `select_set`/`Open` of an unknown set, a Correct/WrongLevel submit, Login) go
  to the **front**; startup jobs to the back. A job for a set already queued is merged (force/daily
  are or-ed) and moved; a request equivalent to the job in flight is dropped.
* **Non-forced requests** (`select_set`, `Open`) fetch only sets **without data** (cache-first), at most
  once per run. Known sets are refreshed only by `RefreshSet`, `Refresh` (open sets), a submit, or the
  daily check (newest set).
* **Failures:** the set becomes `Failed(msg)`, keeping cached stars and `fetched_at`; the error is
  reported as usual (`Error`, `Notice` for `Locked`, `AuthRequired` once for auth errors). If a startup
  job fails with a network or auth error, the remaining startup jobs are dropped (those sets stay
  `Unknown`; `select_set`/`RefreshSet` retry) so a down site isn't hit once per year.

| `ProgressStatus` | meaning | stars |
|---|---|---|
| `Unknown` | no data: never fetched, not cached (or waiting in the startup queue) | `None` (show `?`) |
| `Loading` | a fetch is in flight; for user requests, also while queued | cached values if any, else `None` (spinner) |
| `Known` | data from the cache or a fetch; `fetched_at` says when | `Some(n)`, `Some(0)` = really none |
| `Failed(msg)` | the last fetch failed | cached values if any, else `None` |

**Decision (local solves vs unknown stars):** while a set has no progress data, `stars` stays `None`
even when parts are solved locally (`state.solved`); those parts still show `solved = true`. Showing
the local count would turn "unknown" into a number that looks authoritative (e.g. `1` for a puzzle
solved twice elsewhere) and break "unknown ≠ 0". Once data exists, local solves can raise the count
(a Correct submit before the re-fetch lands). While a set is `Loading` (any refresh, including the daily check) its cached stars and `fetched_at` stay on the tree; UIs show `?`/a spinner only where `stars` is `None`.

## Extension points
* **Another provider/event:** implement `adv_core::provider::Provider` and start with
  `AppCore::start_with` / `start_with_services`. The engine assumes the provider cache layout
  `.adv/cache/<event>/<set>/<dd>/{input.txt,description.html}` for `has_real_input` and cached
  titles. The login service id is `provider.event()`.
* **Custom view kinds:** pass `AppOptions { kinds: Some(registry) }` (builtin +
  `adv_viz_custom::register_kinds`).
* **Coalescing policy:** `runs::THROTTLE` and the forwarded/not-forwarded split in `Sink::apply`.

## Testing
`cargo test -p adv-app` (offline, ~1 s), `cargo clippy -p adv-app --all-targets` (clean).
* `tests/app.rs` (25 tests) uses a fake `Provider` (days 1–3 unlocked, canned description with
  samples written as a cached `description.html`, canned input written to the cache, scripted submit
  outcomes, authenticated iff the in-memory store holds a token; configurable sets, an in-memory
  progress cache, counters for `progress`/`refresh_progress`, a fetch log, max concurrency, a delay and
  a failure switch), a fake validator, and the real `adv-app-fake-solution` process
  (sum/max of stdin, a `text` view with one frame per number, stdout, stderr and log lines). Covered:
  * the tree (locked days, solutions, empty parts, labels)
  * Open → eager sample run → Pass, the timeline with frames, the log, scene scrubbing and its cache,
    the badge and title, the waker, `open_tabs` persisted and restored
  * run-event coalescing (only lifecycle events forwarded)
  * a watcher-triggered re-run after editing a source file (real FS, ≤ 10 s)
  * a real run only on `RunReal`
  * Submit: Correct (state, tree, part 2 appears; re-submit not sent), KnownWrong refused (too low,
    already rejected), RateLimited recorded
  * SetSample/RemoveSample/ResetSamples: adding runs nothing and keeps the fetched samples; an
    answer edit re-judges (Fail badge) and an input edit marks the result stale, both without a
    run; removals drop results and shift later indices; reset restores hidden fetched samples;
    a re-fetch keeps user additions and moves their results
  * Scaffold from a fixture template
  * AddSolutions (one folder, many, none → `NoSolutionsFound`) remembered across restarts;
    `ReloadConfig` picking up a solution root added through `Project::add_solution_root`, a broken file
    reported with the old configuration kept; `ForgetSolution`
  * AuthRequired emitted once with the fake provider, and with the real `AocProvider` without a
    token (no request is made), then Login (bad → Error, good → LoggedIn, descriptions reload)
  * offline mode makes no provider calls
  * PickSolution + `last_solution`, Cancel of a sleeping run, Close
  * progress: cached sets `Known` with stars and `fetched_at` and no fetch (online and offline, also
    after `select_set`); uncached sets `Unknown` → `Loading` → `Known` newest first, one at a time,
    `stars: None` until known; no token → `Unknown`, one `AuthRequired`, nothing called, then Login
    fetches and runs the daily check; the daily check once per local day (not on a second start, again
    the next day, a missing newest set fetched once); `RefreshSet` `Loading` (cached stars kept) →
    `Known` with a forced fetch; `Failed` keeps cached stars, and without a cache stays `None`;
    `downloaded` flips after Open and is known at the next start
* `src/tree.rs`: unit test for verdict aggregation.

## Known limitations / TODO
* Known sets other than the newest are not refreshed automatically (cache-first by design). Stars
  earned on another device show up after `RefreshSet`, `Refresh` (open sets) or the daily check.
* The daily check uses the local date, not AoC's Eastern-time release; a puzzle released later the same
  local day is picked up by `RefreshSet` (the unlock itself shows without a fetch, via `is_unlocked`).
* Sets are shown newest first, and the set label is just the number. UIs can prepend
  `provider_labels().set`.
* There is no "Select" command. Front ends call `select_set` so progress for a browsed set is
  fetched.
* Cancelling is per batch, so superseding one sample of a running batch cancels its queued siblings.
* A `RunReal` waits for the input fetch before its record appears, so a `Cancel` sent in that window
  is missed.
* `AuthRequired` is re-armed by a successful login, submit or fetch only. Fixing the token outside
  the app (CLI) doesn't re-arm it until one of those happens.
* `has_real_input` and cached titles assume the AoC-style cache layout (see Extension points).
* Sample run records keep the full log in memory (the runner caps lines at 2M).

## Simplified puzzle list (`days`)
[src/days.rs](src/days.rs) is the shared view-model for both front ends' puzzle lists:
- **One set (year) at a time:** `sets()` feeds the picker. `default_set(tree, preferred, today)` chooses the year to show: the preferred one, else today's, else the newest with solutions, else the newest.
- **One row per puzzle:** `day_rows(tree, set, part_override)`. Each row shows the puzzle's current part (`current_part`), which is the first unsolved part, or the last once all are solved. `part_override` lets the UI show the part chosen in an open tab, so going back to part 1 is possible.
- **Solutions:** a row with one solution shows it inline (`DayRow::single`). Only rows with several solutions are expandable (`DayRow::expandable`).
