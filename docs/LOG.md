# adv — action log

Append-only, chronological. Format: `## <date> · <actor>` then bullets. Actor is `main` (integration) or `wp/<id>`.
Work-package agents write to `docs/log/<wp-id>.md`; entries are folded in here at merge time.

## 2026-11-27 · main
- Plan approved (see `docs/PLAN.md`). Planning decisions captured there: arbitrary folder layout with `adv.toml`
  manifests, single `adv` binary (TUI without verb, CLI with verb), composable views + Rust custom renderers,
  `kit` utility libraries per SDK, Go in wave 1 and Python/TS in wave 4, parallel WPs in git worktrees.
- Toolchain observed: rustc/cargo 1.99.1, go 1.22.0, python 3.14.0, node 25.0.0, git 2.45.1 (Windows 11).
- Copied plan to `docs/PLAN.md`; created this log.
- Disabled commit/tag signing in local repo config (`commit.gpgsign=false`, `tag.gpgSign=false`) at the user's request;
  local config overrides the global `commit.gpgsign=true`. Worktrees share this config.
- Initial commit `22a357e` (cargo skeleton + plan). Extended `.gitignore` (`target/`, `node_modules/`, `__pycache__/`,
  `.adv/*` except `.adv/config.toml` since the cache holds AoC inputs/text that must not be redistributed).
- Converted to a virtual workspace: 12 crates, 2 apps, `xtask`. Pinned all `[workspace.dependencies]` to latest
  crates.io versions (looked up with `cargo search`). Chose `process-wrap` (successor of `command-group`) for
  process-tree killing (Windows job objects).
- Implemented `adv-protocol` in full: `Invocation` (flags + env), `Message` (`"$adv"`-tagged NDJSON), view schemas
  for 9 primitives, codec + `OutputCollector`. `cargo test -p adv-protocol`: 8 passed.
- Wrote contract stubs (types complete, function bodies `todo!()`) for adv-core (ids, manifest, config, registry,
  run, verdict, state, cursor, samples, scaffold, shape, doc, provider trait), adv-auth, adv-provider (aoc),
  adv-watch, adv-viz, adv-viz-tui, adv-viz-egui, adv-viz-custom, adv-app, adv-tui, adv-sdk, apps/adv (clap verbs
  skeleton + no-verb → TUI dispatch), apps/adv-gui.
- Fixed `AppOptions`: removed an invalid `impl Debug for dyn Fn` (orphan rule) and added `kinds` so adv-app does not
  depend on adv-viz-custom.
- Wrote `sdk/spec/KIT.md` (kit API), `sdk/spec/GUIDE.md` (case format + 50 adapters) and 92 cases in 5 JSON suites.
  Checked the tricky expectations with a scratch script and fixed 3 wrong ones (lcm big → 21072338859899,
  find_cycle nth/mu values).
- Chose JSON instead of TOML for the spec (see the PLAN deviations).
- Added `xtask sdk-test` (it skips SDKs whose runner file does not exist yet) and the `.cargo/config.toml` alias.
- Wrote `docs/WP.md` (rules for WP agents) and GUIDE.md files for adv-protocol and sdk/spec.
- Added `/.idea/` to .gitignore (personal IDE files) and a `.gitattributes` normalizing line endings to LF.
- Tagged `wave-0` (commit 87b29b8). Launched the 7 Wave-1 work packages as parallel sub-agents in isolated worktrees
  (branches `wp/1a`..`wp/1g`): core, watch, auth, provider, viz, rust-sdk, go-sdk. Each was told to stay within its
  owned paths and to report any requests for integration.

# WP 1c (adv-auth) log

## 2026-11-27 · wp/1c
**Created / changed**
- `crates/adv-auth/src/lib.rs`: implemented all `todo!()`s (`DefaultStore::{load,save,clear,default_file}`, `login_paste`, `login_with_token`, `normalize_token`, `manual_instructions`).
- Added public items: `KEYRING_SERVICE`, `env_var_name`, `file_env_var_name`, `DefaultStore::token_file`, `PromptIo` trait, `TerminalIo`, `login_paste_with`, `auth_status`.
- `crates/adv-auth/src/tests.rs`: 23 unit tests.
- `crates/adv-auth/Cargo.toml`: `tokio` moved from dev-dependencies to dependencies (for `spawn_blocking`); the workspace features (`rt-multi-thread`, `macros`, `sync`, and so on) are enough.
- `crates/adv-auth/GUIDE.md`.
- Ran `rustfmt --edition 2024` on `lib.rs`/`tests.rs` only. The wave-0 code was not rustfmt-clean and the repo has no rustfmt config.

**Decisions**
- keyring 4.2.0: I read the source in `~/.cargo/registry`. 4.x splits into `keyring-core` plus per-platform stores. The default `v1` feature wires up Windows Credential Manager, macOS Keychain and zbus Secret Service, and exposes `keyring::Entry::new(service, user)` with `get_password/set_password/delete_credential` and `keyring::Error::NoEntry`. **No extra feature flags are needed.** `Entry::new` returns `NoDefaultStore` if platform init failed, which is treated as unavailable.
- Config dir: `directories::BaseDirs::config_dir()`, not `ProjectDirs`, which would give `%APPDATA%\adv\config` on Windows. This makes the path literally `<config dir>/adv/<service>-session`. Fallback is `.` if there is no home dir.
- `SaveTarget::File(None)` writes to `token_file`, which honours `ADV_<S>_SESSION_FILE`, so save and load agree. `default_file` stays the pure config-dir path.
- If `ADV_<S>_SESSION_FILE` is set but the file is missing, load does not fall back to the default file (the explicit override wins). It continues to the keyring.
- An empty env var or empty file counts as absent (fall through).
- `clear` removes token_file, default_file (if different) and the keyring entry. An unavailable keyring counts as absent.
- `login_with_token`: validator `Err(Invalid)` → `Invalid`. Other validator errors (network) pass through unchanged instead of being collapsed into `Invalid`, so callers can still tell "rejected" from "couldn't check". Empty token → `Validation("token is empty")`. The paste flow maps empty input and EOF to `Cancelled` before that point.
- Paste IO: `PromptIo` is an `async_trait` (`Send`). `TerminalIo::read_secret` runs `rpassword::prompt_password` on `tokio::task::spawn_blocking`.
- `normalize_token` also strips a trailing `;` and matches `session=` case-insensitively.
- Keyring error messages are mapped so that `BadEncoding`/`BadDataFormat`, which carry secret bytes, are never formatted.
- Test env lock: a static `tokio::sync::Mutex`, which avoids clippy's `await_holding_lock`.

**Commands**
- `cargo test -p adv-auth` → 23 passed.
- `cargo clippy -p adv-auth --all-targets` → no warnings.
- The first commit attempt was refused by the worktree guard (compound command); I re-ran it as separate commands.

**Deviations:** none to contract signatures (additions only).

**Requests for integration:** none required. At merge, `Cargo.lock` will pick up tokio as a normal dependency of adv-auth.

## 2026-11-27 · main
- Merged `wp/1c` (adv-auth): 23 tests pass, clippy clean. No integration requests. Note: non-Invalid validator errors pass through unchanged (by design), and tokio is now a normal dependency of adv-auth.

# WP 1b — adv-watch log

## 2026-11-27 · wp/1b
**Created / changed**
- `crates/adv-watch/src/lib.rs`: implemented `Watcher::start`, `Watcher::set_registry` and `Drop`,
  plus the notify plumbing. The private field of `Watcher` was replaced; no public signature changed.
  Added public items: `pub mod filter` and re-exports `PathFilter`, `ChangeKind`, `Hit` and
  `ALWAYS_IGNORED_DIRS`. Fixed a mojibake arrow in the `set_registry` doc comment.
- `crates/adv-watch/src/filter.rs`: the pure path → solution mapping (`PathFilter::classify`)
  and its unit tests.
- `crates/adv-watch/src/path.rs`: Windows-aware normalization (`\\?\` stripping, per-component
  case-insensitive keys, lenient canonicalization).
- `crates/adv-watch/tests/watch.rs`: 8 integration tests with real files.
- `crates/adv-watch/GUIDE.md`, this log.

**Decisions**
- Owner lookup is implemented locally over `registry.solutions` (deepest strict-ancestor dir),
  not with `Registry::owner_of`, which is still `todo!()` in WP 1a. Integration could switch to it,
  but the local version also handles Windows case and prefixes.
- A missing root is watched through its nearest existing ancestor **non-recursively**, by a helper
  thread, so the notify thread never touches the debouncer. Once the root appears it is watched
  recursively and `ManifestsChanged` is sent. Failing to watch an *existing* root is a hard `Err`
  from `start`.
- Renames are split into Removed(old) and Created(new). Editor temp files are dropped by name.
- `ManifestsChanged` also fires on create/remove of a solution dir or one of its ancestors, on
  creation of any directory outside solutions (folders moved in produce only one event), and on
  notify rescan. Over-reporting is cheap (rediscovery); under-reporting would miss solutions.
- Globs use `literal_separator(true)` (standard semantics: `*` stays within one component).
- Drop uses `Debouncer::stop()` (joins the thread), so no events arrive after drop.
- The debounce is clamped to at least 10 ms, because the debouncer rejects a zero tick rate.

**Commands**
- `git switch -c wp/1b`: ok.
- `cargo build -p adv-watch`: ok.
- `cargo test -p adv-watch`: 12 unit and 8 integration tests pass. The integration suite was run
  5 more times, all passing in about 2 s each, with one run at 5 s.
- `cargo clippy -p adv-watch --all-targets`: no warnings.
- `cargo fmt -p adv-watch`: applied.

**Deviations:** none to the contract.

**Requests for integration:** none required. Optional: once WP 1a lands, `Registry::owner_of`
could delegate to the same semantics (deepest strict ancestor, case-insensitive on Windows).

## 2026-11-27 · main
- Merged `wp/1b` (adv-watch): 12 unit + 8 integration tests pass, clippy clean. Follow-up for 1a merge: align `Registry::owner_of` with the watcher's rule (deepest strict ancestor, case-insensitive on Windows).

# WP 1d — provider · action log

## 2026-11-27 · wp/1d
**Created / changed**
- `crates/adv-provider/src/aoc.rs`: implemented `AocProvider`.
  - Guard, token, throttle and HTTP request with status mapping.
  - Cache, the `Provider` impl and `validate_token`.
  - Added public items: `FIRST_YEAR`, `CALENDAR_TTL`, `STALE_MARKER`, `unlock_time(y, d)`, `latest_year`, `current_puzzle`, `form_encode`, `AocProvider::{day_cache_dir, calendar_cache_path}`.
- `crates/adv-provider/src/aoc/parse.rs`: the `parse` module, moved from inline to its own file. The public path `adv_provider::aoc::parse::*` is unchanged.
  - Added `day_page_with_base`, `article_to_doc_with_base`, `resolve_url` and `DEFAULT_BASE_URL`.
- `crates/adv-provider/tests/{parse,unlock,client}.rs` and `tests/fixtures/*.html`: the fixtures are invented puzzles with no AoC text.
- `crates/adv-provider/GUIDE.md`.

**Decisions**
- **Throttle scope:** the throttle is process-global, keyed by base URL, so separate provider instances still share spacing. Separate httpmock servers in tests have separate keys.
- **Redirects:** login redirects are not followed. A 3xx response, or a final URL under `/auth/` or `/login`, maps to `SessionExpired`. 400, 401 and 403 all map to `SessionExpired`.
- **Form encoding:** the submit body is encoded by hand (`form_encode`) instead of enabling reqwest's `form` feature. This avoids touching features and the lock file.
- **Description refresh rule:** "re-fetch only when `refresh` and a part may have become visible" is read as: re-fetch when refresh is set and the page is not complete. A complete page shows both answers or `p.day-success`, so day 25 counts as complete once finished.
  - A cached page showing part 2 but only one answer will re-fetch on refresh. This catches a part 2 solved in the browser.
  - A stale marker (`description.stale`), written after a Correct or WrongLevel submit, forces one re-fetch even without `refresh`. WrongLevel was added because it means the cache is out of date (solved elsewhere).
- **Part 2 samples:** part 2 gets its own sample input only after an "example" paragraph that doesn't refer back ("above", "same", "previous", "earlier", "before"). Otherwise it reuses part 1's input.
- **Expected answers inside `<pre>`:** a `code>em` inside a `<pre>` is never taken as the expected answer, because those are highlighted bits of the sample.
- **Unlock checks before auth:** locked puzzles return `Locked` before the token is checked, so no token is needed to learn the unlock time.
- **Submit part validation:** a submit for a part outside 1..=2 returns `NotFound` with no request.
- **`progress(year)` bounds:** a year after `latest_year` returns `Locked(Dec 1)`; a year before 2015 returns `NotFound`.
- **No struct changes:** no fields were added to `AocProvider`. The client and throttle are statics, so struct-literal construction still works. The unlock logic is tested via pure `now`-taking functions; the "locked" client test uses year 2099.

**Commands**
- `cargo build -p adv-provider`: OK. reqwest 0.13.5 with `default-features = false, features = ["rustls", "cookies"]` compiles as-is, so no Cargo.toml change was needed.
- `cargo test -p adv-provider`: 34 passed (client 12, parse 18, unlock 4). The first run passed. httpmock's `assert_hits_async` is deprecated, so I switched to `assert_calls_async`.
- `cargo clippy -p adv-provider --all-targets`: one `type_complexity` warning, fixed with the `ThrottleSlot` alias. Now clean.
- `cargo fmt -p adv-provider`: applied.

**Deviations**
- `parse` now lives in `src/aoc/parse.rs` instead of inline; the paths and signatures are the same. The contract's existing signatures are unchanged.

**Requests for integration**
- None required.
- Optional: `adv-core`'s `AocConfig` could later expose `days_in_year` overrides if AoC changes the schedule again.

## 2026-11-27 · main
- Merged `wp/1d` (adv-provider): 34 tests pass, clippy clean. Interpretations accepted: refresh re-fetches unless the page is complete; WrongLevel also invalidates caches; part-2 samples reuse part-1 input unless the example paragraph is new. Open item: days_in_year is hardcoded, not confirmed from the calendar.

# wp/1e — adv-viz action log

## 2026-11-27 · wp/1e
- Created branch `wp/1e` from `wave-0`. Read `docs/WP.md`, the PLAN "Visualization" section, `adv-protocol/GUIDE.md` and `views.rs`.
- **Primitives:** split `src/primitives.rs` into child modules under `src/primitives/`. There is one per kind (text, grid, array, map, tree, graph, code, memory, series), plus `common.rs`.
  - Every state struct is public with private fields and accessor methods, so the internal invariants (interner, adjacency) cannot be broken by renderers.
  - Added `FnKind`, a function-backed `ViewKind`, together with `BUILTIN` and `register_builtin`.
  - Added `state_to_json` and a per-state `to_json()` to give a canonical comparison and debug dump.
- **Grid representation:**
  - Cells are stored as `Vec<u32>` symbol ids plus an interned symbol table, so each cell takes 4 bytes and has no per-cell `String`. Single ASCII characters go through a 128-entry table and need no hashing.
  - `get(x,y) -> &str` stays O(1) and borrows from the table. Renderers can also map ids to styles in one pass.
  - The table is compacted once it grows past about 2× the cell count. Without this, a grid of changing counters would leak symbols.
- **Highlights:** I wrote a generic `Highlights<K>` with a sequence number per `add`. `style_of` returns the most recently applied style, which implements the brief's "most recently added wins" rule. Lookups take `Borrow` keys, so `&str` works on `String` sets.
- **Fx hasher:** I wrote a small Fx hasher locally rather than add a dependency (`rustc-hash`), because WP rules discourage new deps. It is used for the per-cell highlight maps and the interner.
- **Patch error policy:** each op is applied independently. A bad op is skipped, leaving the state unchanged for that op, and the first error is returned with an `op #i` prefix. Snapshots are parse-then-swap, so a bad snapshot changes nothing.
  - Rationale: one bad op from an SDK shouldn't freeze the whole view.
- **Smaller semantic decisions:** each one is documented in GUIDE.md.
  - Tree `add_node` with a duplicate id is an error.
  - Graph `add_node` on an existing id is an upsert, and `add_edge` auto-creates missing endpoints.
  - An undirected graph treats `(a,b)` and `(b,a)` as the same edge.
  - Code insert and delete shift annotations and highlights, but not `pc`.
  - Memory `set` past the end grows the block, up to a cap.
  - Array pointers and highlights are positional.
  - A snapshot clears highlights, markers, pointers and annotations.
- **Scene::apply:**
  - Implemented per the brief.
  - An `init` error still declares the view, with `state: None`, and returns the error.
  - The fallback is the snapshot data, with patches appended to `"patches"`. It is capped at 1000 entries and counts the rest in `patches_dropped`. Non-object data is wrapped as `{"data": …}`.
  - Added `Scene::{view, state, state_as, approx_bytes, to_json}`.
- **Timeline:**
  - **Segments:** history is stored as segments, each a keyframe `Scene` plus a log of encoded messages (`Box<str>` compact JSON) and the offsets where each frame ends. Storing encoded JSON instead of `Message` clones makes memory about 5× smaller and makes the size accounting exact.
  - **Adaptive keyframes:** a new keyframe is taken every `keyframe_every` frames, or early once the segment log exceeds `max_bytes/16`.
  - **Thinning:** the oldest segments are dropped (never the newest), and `first_available` moves forward.
  - **Errors:** the first 1000 errors are kept, and `errors_dropped()` counts the rest.
  - **Added public API:** `with_builtins`, `registry`, `config`, `frame_label`, `is_available`, `first_available`, `approx_bytes`, `keyframe_count`, `values_at`, `errors_dropped`. `values_at` replays only `value` messages.
- **Tests:** 19 primitive tests and 9 timeline/scene tests, plus 1 ignored perf test.
  - A first run failed: `adaptive_keyframes_when_log_is_large` also triggered thinning. I fixed the test to use a cap that is large enough.
  - The property test took 20 s at first because of an O(n²) single-segment config. I changed the config, and it now takes about 5.5 s in debug.
- **Commands run:**
  - `cargo test -p adv-viz`: 28 passed, 1 ignored.
  - `cargo test -p adv-viz --release --test timeline -- --ignored --nocapture`: push of 1M patches took 519 ms, an average `scene_at` took 1.98 ms, about 128 MiB was tracked, and there were 313 keyframes.
  - `cargo clippy -p adv-viz --all-targets`: there were initially 4 warnings (`chunks_exact` → `as_chunks`, `sort_by_key`, and the `from_*` naming). I fixed them and it is now clean.
  - `cargo doc -p adv-viz --no-deps`: I fixed one redundant-link warning.
- **Deviations:** none to contract signatures. I removed only the `_private` field of `Timeline`, as instructed.
- **Requests for integration:** none.

## 2026-11-27 · main
- Merged `wp/1e` (adv-viz): 28 tests pass (+1 ignored perf: 1M patches in 519 ms release, scene_at ~2 ms), clippy clean. Note for 2c/2d/2b: state fields are private, so use the accessors; renderers should cache the last scrubbed scene.
- Started WP 2c (viz-tui) and WP 2d (viz-egui) early, since they depend only on the merged adv-viz. Sent both
  the same fixed style-color table (named styles + 12-color FNV-hashed list) so the TUI and GUI look consistent.
- The API usage limit interrupted WP 1a, 1f, 1g, 2c and 2d mid-task. After the reset they were resumed in place
  (their worktree state was kept) with instructions to continue from where they stopped.

# WP 1a (core) — action log

## 2026-11-27 · wp/1a
- `git switch -c wp/1a` from `wave-0`. Read `docs/WP.md`, `docs/PLAN.md`, `crates/adv-protocol/GUIDE.md`, all
  `adv-core` stubs and process-wrap 11's tokio API (job object, process group, kill-on-drop, creation flags).
- Implemented every `todo!()` in `crates/adv-core/src/*`:
  - **manifest:** `load`, `parse`, `validate`, `parts`, `expand`, `expand_with`, `path_to_slash`.
  - **config:** `find`, `open`, `init`, `save_config`, `config_path`, `templates_dir`.
  - **registry:** `discover`, `from_manifests`, `owner_of`.
  - **run:** `Runner::start`, `run_to_end`, `resolve_program`.
  - **verdict:** `judge`.
  - **state:** `load`, `save`, `record_submission`, `expected_real`, `set_last_solution`, `last_solution_for`.
  - **cursor:** `resolve`, `next_part`.
  - **samples:** `merged`, `load`, `save`.
  - **scaffold:** `list_templates`, `destination`, `variables`, `scaffold`, `render`.
  - **shape:** `sniff`, `describe`, `hint`.
  - Added a private `util` module (atomic write, lexical path helpers).
- Added `tests/bin/fake_solution.rs` as a `[[bin]]` (`test = false`, `doc = false`) and `tests/runner.rs` with 12
  integration tests that spawn it.
- Decisions:
  - **Runner, main-process exit.** The supervisor waits on the *main* process (`inner_mut().wait()`), not on the
    whole job or group. When it exits, the remaining tree is killed and the output drained within a 2 s grace
    period. Why: process-wrap's `JobObjectChild::wait` waits for the job to be empty, so a stray grandchild would
    otherwise keep a run alive forever, and Unix and Windows would behave differently.
  - **Runner, process wrappers.** Windows: `CreationFlags(CREATE_NO_WINDOW)` + `JobObject` + `KillOnDrop`, which
    gives a hidden console (no flashing windows in the GUI, no writes to the TUI console) and kill-on-job-close.
    Unix: `ProcessGroup::leader()` + `KillOnDrop`. A `Drop` guard on the child also calls `start_kill`, so an
    aborted run task can't leak a tree.
  - **Runner, cancellation.** Cancellation fires on `cancel()`, on a dropped `RunHandle` (the oneshot sender is
    dropped), or on a dropped event receiver (`tx.closed()`).
  - **Runner, expansion.** `${...}` expansion applies to command arguments as well as env values. Templates need
    `${ADV_ROOT}/.adv/target/...` in commands (see WP.md). `ADV_ROOT` and `ADV_SOLUTION_DIR` are also exported as
    env vars.
  - **Runner, command resolution.** `command[0]` is resolved with my own PATH/PATHEXT search. On Windows, an
    extensionless file is skipped unless its extension is in PATHEXT, so `npx` finds `npx.cmd` and not npm's sh
    script. std then runs `.cmd`/`.bat` via `cmd.exe` with proper escaping. The manifest env's `PATH` takes
    precedence over the process PATH.
  - **Runner, limits.** After `Truncated`, events are dropped but stdout is still parsed for the answer. Overlong
    lines are never buffered beyond `max_line_bytes`.
  - **Manifest.** The AoC calendar rules (year ≥ 2015, day ≤ 25, parts 1..=2) apply only to `event = "aoc"`. Every
    event needs day ≥ 1 and non-empty 1-based parts. An empty `[build].command` is invalid.
  - **Registry.** A name clash drops the whole later solution, not just the clashing part. Candidates are sorted by
    name, then id.
  - **Cursor.** Rule 2 advances repeatedly while parts are solved, and keeps the last part at the end of a set. The
    rule-3 "highest part with a solution" is capped at the first unsolved part. An unmatched explicit solution
    name gives `Choose` (never a silent substitute). `Choose::preselect` falls back to the last-used solution of
    another part of the same puzzle. Rule 4 per the doc comment: the last-used solution runs directly, whereas
    PLAN.md says "prompt with it preselected". See the report.
  - **Samples.** The part-2 fallback is implemented as: a part-2 sample with a blank input borrows part 1's input
    at the same index and keeps its own `expected`. With no part-2 samples at all, part 1's inputs are reused with
    `expected = None`.
  - **Scaffold.** Only template dirs containing `adv.toml.tmpl` are listed. `target/`, `node_modules/`, `.git/` and
    `__pycache__/` are never copied. `.tmpl` file *names* are rendered too. `{event}` is accepted in
    `scaffold_pattern`. Template names containing path separators are rejected.
  - **Project.** `init` also writes `.adv/.gitignore` (`*`, `!.gitignore`, `!config.toml`), because user projects
    may lack the repo-level ignore and the cache must not be committed.
  - **Shape.** Fixed-width records such as `47|53` are classified as `Pattern`, not as a char grid. Number rows
    with one row, or one number per row, hint `ints`. Everything is a linear scan with no regexes.
- Commands and outcomes:
  - The first `cargo test -p adv-core --lib` run had 1 failure: a test-fixture bug (a TOML key placed after
    `[run]`). Fixed.
  - The second run had 1 failure: a line-splitter test limit was smaller than its own last line. Fixed.
  - `cargo test -p adv-core`: 32 unit + 12 integration tests pass. The runner suite was run 9× in total, all
    green, 1.7–1.9 s per run, with one outlier at 7.7 s (likely an AV scan of the freshly built helper).
  - Checked with `Get-Process fake_solution` after the runs: 0 leaked helper processes.
  - `cargo clippy -p adv-core --all-targets`: the first run gave 8 warnings (test-style `field_reassign_with_default`,
    `zombie_processes` in the helper, `single_match`, `while_let_loop`). All fixed, and it is now clean.
  - `cargo fmt -p adv-core` with default settings would also reflow the untouched wave-0 files. I ran it with
    `max_width=120, use_small_heuristics=Max` (closest to the wave-0 style) and restored the untouched `doc.rs`,
    `ids.rs` and `provider.rs` with `git checkout`.
- No new dependencies. `Cargo.lock` is unchanged.
- Requests for integration: see the final report (consider a `rustfmt.toml`; decide the rule-4 last-used semantics).

# WP 1g · go-sdk — log

## 2026-11-27 · wp/1g

### Created
- `sdk/go/go.mod`: module `adv.local/sdk`, go 1.22, no dependencies.
- `sdk/go/adv/`: the protocol layer.
  - `run.go`: `Run`, `RunWith` and `Input`.
  - `invocation.go`: a port of `invocation.rs`.
  - `ctx.go`: `Ctx`, gating, buffering, the view registry, the v2 decorations tracker and layout.
  - `views.go`: handles for all 9 built-in kinds plus custom, each with a shadow state.
  - `adv_test.go`: unit tests.
- `sdk/go/kit/`: the whole KIT.md API.
  - `input.go` and `parse.go`.
  - `grid.go`: `Grid[T]` and its instrumentation.
  - `geom.go`, `collections.go`, `search.go`, `math.go`.
  - `viz.go`: search visualization.
  - `emitter.go`: the `Emitter` interface and `Obj`.
  - `conformance_test.go`: the runner.
  - `kit_test.go`: unit tests.
- `sdk/go/examples/demo/main.go`: the e2e demo. Part 1 sums the ints, part 2 sums the per-line maxima, and part 1 also shows a grid over one frame per line.
- `sdk/go/GUIDE.md`.
- `templates/go/{adv.toml.tmpl, go.mod.tmpl, main.go.tmpl}`.
- `lib/go/{go.mod, user.go, user_test.go}`: module `adv.local/user`, package `user`, with an example helper `Sum`.

### Decisions
- **Dependency direction: `adv` imports `kit`.**
  - Kit defines `kit.Emitter` (`Verbosity`, `Frame`, `DeclareView`, `PatchView`), and `*adv.Ctx` satisfies it.
  - Kit also owns `kit.Obj`, an ordered JSON object written as alternating key/value pairs. Both packages use it to encode ops in the same key order as serde, and it avoids vet's unkeyed-field warnings.
- **Verbosity 2 shadow state.**
  - Built-in handles keep a copy of their snapshot data. Kit structures act as their own shadow through a snapshot func.
  - Data ops mark the view dirty, and `Frame` re-sends the snapshot.
  - Sticky decoration ops (highlight, clear_highlight, marker, pointer, annotate) are tracked generically and re-sent as one coalesced patch after each frame snapshot. A snapshot clears highlights, so without this search visualizations would be invisible at verbosity 2.
  - At verbosity 3 no shadow is kept. Below verbosity 2, handles are inert.
- **Frames are sent only at verbosity ≥ 2**, so hot loops at verbosity 1 (the default for real input) do not spam output.
- **Plain format** caps the effective verbosity at 1. Logs and values go to stderr, and stdout carries only the answer.
- **Stdout buffering:** a 64 KiB `bufio.Writer`, flushed at least every 50 ms, at each frame and on exit. `Progress` is throttled to one message per 50 ms, but the last one is always delivered.
- **Errors:** a panic, a returned `error`, a `nil` result or a missing part sends an `error` message and exits 1. Bad arguments exit 2. A panic's stack goes to stderr.
- **Grid cells:** the char grid is `Grid[rune]` (idiomatic, and comparable with `'#'`), and the digit grid is `Grid[int]`. `Grid[T comparable]` is needed because `Find`/`Count` need `==`, and methods cannot add constraints.
- **`ParseLines`** returns `[]*Parsed`, with nil where a line does not match. `Parse` returns `(Parsed, bool)` as KIT.md specifies.
- **`CRT`** uses `math/big` internally, panics if the result overflows `int`, and has `CRTBig` as an escape hatch.
- **Template run command: `go run .`**, with `GOWORK=off` in the environment.
  - It is the simplest robust option on Windows: there is no `.exe` suffix to handle.
  - No binary lands in the solution directory, so the watcher never sees build output.
  - There are no binary-name collisions between solutions with the same name on different days.
  - Go's build cache keeps reruns fast.

### Commands
- `go vet ./...`, `gofmt -l .`: clean in `sdk/go` and `lib/go`.
- `go test -count=1 ./...` in `sdk/go`: ok. Conformance: **92 passed, 0 failed**.
- `ADV_SPEC_DIR=<tmp with a bogus adapter and a wrong expectation> go test ./kit/`: FAIL as intended, reporting the unknown adapter and the mismatch.
- `cargo xtask sdk-test go`: `[ ok ] go`.
- Rendered the templates by hand (Python substitution, `sdk_rel=../../..`) into `solutions/_tmp_check/tmp_check`:
  - `go vet .`: ok.
  - Plain mode printed `3`.
  - ndjson at verbosity 2 with CRLF input printed hello, log and answer `2`.
  - With `ADV_*` env only, part 2 printed answer `0`.
  - After uncommenting the kit and user imports, `user.Sum(...) + kit.GCD(4,6)` printed `8`, which confirms both replace directives resolve.
  - The directory was then deleted and not committed.
- `go run ./examples/demo` in plain mode and in ndjson mode at verbosity 2 produced the expected output.
- Earlier attempts to run compound shell commands were refused by the worktree guard. They were split into separate commands.

### Deviations
- None from the contracts.
- `--year`/`--day` are required, exactly as in `invocation.rs`, so a manual run needs them (or `ADV_YEAR`/`ADV_DAY`).

### Requests for integration
- WP 1a (scaffold/manifest): confirm that `[run].env` and `[watch].include` in `templates/go/adv.toml.tmpl` match the final manifest schema.
- adv-viz: the renderer's semantics are assumed in three places:
  - A snapshot clears highlights, markers and pointers.
  - When styles overlap, the later style is drawn on top.
  - A `resize` without `fill` uses the renderer's default fill.
- Optional: consider making `--year`/`--day` optional in the protocol, to make manual runs friendlier. All SDKs would need to agree.

## 2026-11-27 · main
- Merged `wp/1a` (adv-core): 32 unit + 12 runner integration tests pass, workspace builds, clippy clean.
- Merged `wp/1g` (Go SDK + kit): all 92 conformance cases pass via `cargo xtask sdk-test go`; go vet clean.
- Decision (1a request): the last-used solution **runs directly** (cursor rule 4), matching the user's requirement
  "remember which application was last used so the user doesn't have to always select". Preselect is only used
  when prompting is otherwise needed.
- Decision (1a request): added `rustfmt.toml` (`max_width = 120`, `use_small_heuristics = "Max"`). The whole-repo
  `cargo fmt` is deferred to the end so parallel WPs don't collide.
- Noted (1g): the SDK assumes snapshots clear sticky highlights and that the later style draws on top; this is
  consistent with adv-viz (1e). Making `--year/--day` optional for manual runs is left as a possible future change
  to the protocol.
- Open (1b/1a): watcher owner lookup is case-insensitive on Windows while `Registry::owner_of` is lexical. Fine
  for now because both receive canonicalized paths from the same sources; revisit if mismatches show up.
- Launched WP 2a (CLI verbs) and WP 2b (adv-app engine) now that core, provider, auth, watch and viz are merged.
  2a's e2e tests use the Go demo plus a zero-SDK helper; the Rust demo will be added once WP 1f merges.

# WP 1f (rust-sdk) — action log

## 2026-11-27 · wp/1f
- Branched `wp/1f` from `wave-0`. Read docs/WP.md, PLAN (SDKs, kit), adv-protocol GUIDE + sources, sdk/spec KIT.md/GUIDE.md and the 92 cases.
- **Created** in `crates/adv-sdk`:
  - **Protocol layer:** `run.rs`, `ctx.rs`, `views.rs`, `emit.rs`, `shadow.rs`, `input.rs`.
  - **Kit:** `kit/{text,parse,grid,geom,collections,search,math,combi,viz,hash}.rs`.
  - **Tests and example:** `tests/conformance.rs` (`harness = false`), `src/tests.rs`, `examples/demo.rs`, `GUIDE.md`.
- **Created** `templates/rust/{adv.toml.tmpl, Cargo.toml.tmpl, src/main.rs.tmpl}` and `lib/rust` (`adv-user`, own `[workspace]`, example `digits`).

### Decisions
- **Shared emitter:** one `Emitter = Rc<RefCell<Inner>>` is cloned into `Ctx`, the view handles, shown `Grid`s and `Viz`. All `Ctx` methods take `&self`, so instrumentation does not need `&mut ctx`.
- **Verbosity 2 needs a mirror.** The SDK keeps a `Shadow` per view (not per kit structure) and sends a snapshot of dirty views at `frame()`.
  - Snapshots reset highlights, so a decorations patch follows. Changes that only touch highlights send just that patch.
  - Highlights mirror "latest style per target".
  - Custom kinds queue their opaque ops until the frame.
- **Lazy view declaration**, so that builders like `.title()` and `.palette()` chain for free.
- **Output performance:** a 64 KiB BufWriter, a time-based flush (50 ms), and same-view patch ops coalesced into one line (max 1024 ops). Ops are serialized directly from typed ops. Progress is throttled to 20 ms. 1M grid patches take about 0.19 s in release (1.8 s in debug).
- **`run` executes the parts on a 256 MiB-stack thread**, because the Windows main stack is 1 MiB. This adds a `Send + 'static` bound to `part1`/`part2`; fn items satisfy it.
- **Manual runs:** `--year`/`--day` default to 0 so `cargo run < input` works.
- **Exit codes:** 2 for usage errors, 3 for `todo!()`, 101 for panics. A panic hook records the location only on SDK threads.
- **Kit:** `Pos` trait (Point or `(x, y)` tuples) for grid arguments; `Neighbors` iterator that does not borrow the grid.
  - Searches have `*_viz` twins taking `impl Into<Viz>`; `(&ctx, "map")` works, as does `Viz::new(ctx, id).every(n)`.
  - `memoize` is a fix-point `Memo` (`rec` callback).
  - Fx hasher (`FastMap`) is used internally.
  - `parse` caches compiled patterns per thread.
- **Template run command:** `cargo run --release --quiet --` with `CARGO_TARGET_DIR=${ADV_ROOT}/.adv/target` in both the build and run env. This is robust to `.exe` and does not depend on the runner expanding `${ADV_ROOT}` in argv; `Command.command` docs say argv[0] is resolved via PATH, and the expansion is only documented for env.
- **Template parse hint:** templating is plain substitution, so `main.rs.tmpl` shows the hint in a comment next to a table of hint → kit call. The code defaults to `inp.lines()`.

### Commands and outcomes
- `cargo build/test -p adv-sdk`:
  - first errors (fixed): a UnionFind borrow, and a memoize lifetime in the runner (switched to `String` keys).
  - now: 19 unit tests, 4 doc tests and 92/92 conformance cases pass.
- `cargo xtask sdk-test rust`: `[ ok ] rust`.
- `cargo clippy -p adv-sdk --all-targets`: 3 warnings fixed (`as_chunks`, `is_multiple_of`, a type alias). Now clean.
- **Template check:**
  - Rendered into `solutions/_tmp_check/a` and `/b` with a scratch script. Both ran `cargo build --release` and `cargo run` with the shared target dir: OK.
  - **Workspace inheritance works:** a standalone solution path-depending on `adv-sdk` (`version.workspace = true`) resolves the adv workspace root.
  - **Found a bug:** two solutions with the same package name in the shared target dir overwrite `target/release/<name>.exe`, because bins carry no hash. Solution b ran a's binary.
  - **Fix:** the template declares `[[bin]] name = "{{event}}_{{year}}_{{day2}}_{{name_snake}}"`; the package name stays `{{name_snake}}`. Re-verified: each solution runs its own binary.
  - Deleted `solutions/_tmp_check` and `.adv/` afterwards.
- `lib/rust`: `cargo test` passes (target and lock removed afterwards).

### Deviations
- `run` requires `Send + 'static` on the part closures (big-stack thread).
- The template adds a `[[bin]]` with a puzzle-qualified name (see above).

### Requests for integration
- None required. FYI for WP 1e (adv-viz):
  - The SDK assumes a "latest style per cell" highlight model.
  - It assumes a `snapshot` resets highlights, markers and pointers.
  - It emits `clear_highlight` with `"style": null` (serde's `Option` default).
- FYI for WP 1a: the Rust template relies on `[build].env`/`[run].env` expansion of `${ADV_ROOT}`; `{{day2}}` is used in `Cargo.toml.tmpl`.

## 2026-11-27 · main
- Merged `wp/1f` (Rust SDK + kit): 19 unit + 4 doc tests pass, 92/92 conformance (`cargo xtask sdk-test` gives rust ok,
  go ok), workspace clippy clean. Path-dependency workspace inheritance confirmed for standalone solutions. The template
  uses `cargo run --release --quiet --` plus a unique `[[bin]]` name so solutions sharing `CARGO_TARGET_DIR` can't collide.
- Harmonized the protocol: `--year`/`--day` now **default to 0** instead of being required, in `adv-protocol` and the
  Go SDK (tests and GUIDEs updated). Reason: the Rust SDK already allowed manual runs and WP 1g suggested the same.
  The Python/TS SDKs must follow it. Protocol tests 8/8 pass; Go tests pass.
- **Wave 1 complete** → tagged `wave-1`.
- Launched WP 4a (Python SDK) and WP 4b (TypeScript SDK), both told to mirror the merged Rust/Go SDK designs. Told
  WP 2a about the merged Rust demo and the optional year/day change.

# wp/2c — adv-viz-tui action log

## 2026-11-27 · wp/2c
- I created `wp/2c` from `main` in the original agent worktree and read `docs/WP.md`, the PLAN sections "Visualization" and "Front ends", the protocol `views.rs`, the adv-viz GUIDE and the state accessors, and the contract `crates/adv-viz-tui/src/lib.rs`. I also checked the ratatui 0.30.2, ratatui-core 0.1.2 and ratatui-widgets 0.3.2 sources in the cargo registry for `Buffer::cell_mut`, the public `Cell.fg/bg/modifier`, `Block::bordered().title()/title_style()/inner()`, `Canvas`, `Chart`, `Dataset` and `Sparkline`.
- **Interruption:** a rate limit interrupted the session before any file had been written, and the original worktree was removed. I re-created the worktree at `.claude/worktrees/wp-2c` on the existing `wp/2c` branch and fast-forwarded it to `main`, whose new commits change docs only.
- **Coordinator addition:** the shared style table must match WP 2d (egui) exactly. Named styles map to fixed hex values, `#rrggbb` is parsed, and any other name uses `FNV-1a32 % 12` into a 12-color list. Everything returns `Color::Rgb`. This is implemented in `src/style.rs`, exposed as `NAMED_STYLES`/`HASH_PALETTE`/`fnv1a32`, documented in GUIDE.md as the shared style table, and tested against FNV vectors.
- **Implemented:**
  - `TuiRegistry::builtin` registers renderers for all 9 kinds, one module each under `src/kinds/`.
  - `render_view` draws a bordered block titled `title|id · kind`, with a focus color.
  - `render_scene` does a recursive weighted split and shows the values/progress bar on the top line, with placeholders for unknown ids and a depth guard.
  - Also added: `render_fallback` (pretty JSON with scrolling), `style_color`, the helper widgets `TimelineBar` and `ValuesBar`, the public `util` drawing helpers, and `split_area`.
- **Decisions:**
  - *Grid compact mode* is used automatically when the grid does not fit 1:1 and every symbol in the symbol table other than blank has a palette entry. A pigeonhole check keeps this O(palette). `ctx.compact` overrides the choice. Grid scroll is counted in grid cells. When the grid does not fit, a status line on the bottom row shows the position.
  - *Highlights* are drawn as a background with a black or white contrast foreground. The palette sets the foreground.
  - *Split weights* are ratios. A missing or invalid weight counts as the mean of the valid ones. Space is distributed by largest remainder, so the children tile the area exactly.
  - *The values bar* goes on the top line of the scene area, which leaves the bottom free for the app's TimelineBar.
  - *Code auto-scroll* needs to know whether the user has scrolled. `TuiCtx` cannot express that, so I added `TuiCtx::auto_scroll: Option<(u16,u16)>`: following continues while `scroll` still equals the value the renderer last set.
  - *Renderers* clamp `ctx.scroll` and write it back.
  - *Dependency:* I added `unicode-width = "0.2"` crate-locally for display widths. It is already in the lock through ratatui, so no new download is needed.
- **Commands:**
  - `cargo build -p adv-viz-tui`: OK after one unused-`mut` warning was fixed.
  - `cargo test -p adv-viz-tui`: the first run had 6 failures. All of them were wrong test expectations or too-narrow test areas, except a real wrap bug: an overflowing space broke the line at the previous space. That bug is fixed, and the final run is 18 passed with 1 ignored.
  - `cargo test -p adv-viz-tui --release --test render -- --ignored --nocapture`: for a 1000×1000 grid in a 200×60 viewport with 1000 highlights, a frame took 0.16 ms in 1:1 mode and 0.22 ms in compact mode.
  - `cargo clippy -p adv-viz-tui --all-targets`: two test-only lints were fixed, and it is now clean.
  - `cargo fmt -p adv-viz-tui`.
- **Deviations (additive only):** `TuiCtx` gained the public fields `auto_scroll` and `compact`. Construction with `..Default::default()` still works. No existing signature changed.
- **Requests for integration:**
  - `Cargo.lock` gains the `unicode-width` entry for `adv-viz-tui`. I did not commit it, per the rules, so please regenerate it at merge.
  - `adv-tui` should persist a `TuiCtx` per view id and render `TimelineBar` under the scene. To resume pc-following, for example on a key press, it should set `ctx.auto_scroll = None`.

## 2026-11-27 · main
- Merged `wp/2c` (adv-viz-tui): 18 tests pass (+1 ignored perf: 1000×1000 grid viewport ~0.2 ms/frame), workspace clippy clean. Regenerated Cargo.lock for unicode-width. Additive contract change: TuiCtx gained `auto_scroll` and `compact`. Notes for 3a: keep one TuiCtx per view id and draw TimelineBar under the scene.

# wp/2d — adv-viz-egui action log

## 2026-11-27 · wp/2d
- Ran `git switch -c wp/2d` in the assigned worktree, from `main` at `2f86e89`. Read `docs/WP.md`, the PLAN sections "Visualization" and "Front ends", `adv-protocol/GUIDE.md` and `views.rs`, `adv-viz/GUIDE.md`, the `adv-viz` sources and the contract in `crates/adv-viz-egui/src/lib.rs`.
- Checked the egui 0.37 API in the cargo registry (`egui-0.37.0`, `epaint-0.37.0`). Things that differ from older egui:
  - `Context::run_ui(RawInput, |ui| …)` hands over a root `Ui`, and `CentralPanel::show(ui, …)` now takes a `&mut Ui` (`show_inside` is deprecated).
  - Id salts are `impl AsIdSalt`, meaning any `Hash + Debug`.
  - `Painter::rect_stroke` needs a `StrokeKind`, and corner radii are `CornerRadius` with `u8` values; `Margin::same` takes an `i8`.
  - `scroll_area::State::offset` is deprecated in favor of `clamped_offset()`.
  - `InputState::smooth_scroll_delta` is still a pub field, so the zoom/pan handler can consume it.
  - epaint **panics** when a `TexturesDelta` is dropped with unapplied deltas, so the tests clear `textures_delta` explicitly.
- **Interruption.** An API rate limit interrupted the session. On resume the original worktree (`agent-a1f7…`) was gone, but branch `wp/2d` still existed with no commits; nothing had been written yet. I created a new worktree, `.claude/worktrees/wp-2d`, on `wp/2d` with `git worktree add` and continued there. The main checkout was not touched.
- **Created:**
  - `src/style.rs`: the fixed named palette (exactly as briefed), `#rrggbb` parsing, the FNV-1a-32 → 12-color hash list, a contrast helper and a blend helper.
  - `src/layout.rs`: weighted `split_sizes` and `split_rects`.
  - `src/nav.rs`: `zoom_about` and the shared drag / ctrl+scroll / pinch / scroll handler.
  - `src/grid.rs`, `src/graph.rs`, `src/simple.rs` (the other seven kinds) and `src/widgets.rs` (`timeline_ui`, `kind_badge`, `json_ui`, `values_strip`).
  - The `view_ui` and `scene_ui` bodies in `src/lib.rs`.
  - `tests/helpers.rs` (8 tests) and `tests/render.rs` (8 tests plus 1 ignored perf test).
  - `GUIDE.md`.
- **Decisions:**
  - **Grid zoom semantics:** I kept the contract's "cell size multiplier", with cell = 16 pt × zoom. Large grids would open showing only their top-left corner at zoom 1, so the renderer fits them once on first display. This is tracked by a temp flag per view salt, and only applies while zoom is still 1 and pan is still zero, so a caller's saved zoom is respected.
  - **Grid has two paint paths.** The first is one culled `Mesh` of cell rects. Shape-per-cell was avoided because tessellation would dominate. The second is a cached `ColorImage` texture for small cells or more than 60k visible cells. The texture cache is keyed by a content hash, because `GridState` has no generation counter. It lives in the renderer (a `Mutex`) rather than in egui temp data, so stale entries can be evicted after 600 passes and their texture handles dropped. I did not use `load_texture_cached` because it compares and clones the full `ImageData` every frame.
  - **Unpaletted grid symbols:** blanks and `.` are unfilled, `#` is gray, and other symbols get a muted hashed color, so maps stay readable when zoomed out, where no glyphs are drawn.
  - **Highlight fill under text:** the style color is blended 55 % into `extreme_bg_color`, and the text color is chosen by contrast. Named colors stay fixed across themes, as the brief requires.
  - **Weighted splits:** `Ui::columns` only does equal widths, so `scene_ui` computes rects itself and renders each leaf in a clipped `new_child`.
  - **`timeline_ui`** takes `labels: impl Fn(usize) -> Option<String>`. This avoids building a `Vec` every frame and fits `Timeline::frame_label`. It returns `TimelineResponse { changed, play_toggled }`.
- **Commands:**
  - `cargo build -p adv-viz-egui`: one error at first (the private `State::offset`), fixed.
  - `cargo clippy -p adv-viz-egui --all-targets`: two warnings at first (a deprecated method and `map_or` → `unwrap_or`), fixed. Now clean.
  - `cargo test -p adv-viz-egui`, first run: one wrong expected value in my test (I miscalculated `fnv1a32("a") % 12`; it is 4, not 8). Then six render tests panicked from dropped `TexturesDelta`, fixed with a `finish()` helper. Then one test had the wrong expected count of contexts: 10, since a missing view creates no context. Now all 16 pass and 1 is ignored.
  - `cargo test -p adv-viz-egui --release --test render -- --ignored --nocapture`: steady frames for a 1000×1000 grid, including tessellation. Fitted (texture) took 0.56 ms, with a 5.3 ms first frame. Zoom 1 with glyphs took 1.04 ms. Zoom 0.25 (shapes) took 0.64 ms.
- **Deviations:** none from the contract. Every wave-0 signature is unchanged. Additions:
  - `EguiRegistry::kinds()` and `SPLIT_GAP`;
  - public modules `style`, `layout`, `nav`, `grid`, `graph`, `simple` and `widgets`, re-exported at the root.
- **Requests for integration:**
  1. *(Optional)* Add a cheap `generation()` or change counter to `adv_viz::primitives::GridState`. It would replace the per-frame O(cells) content hash in the texture path.
  2. Keep `adv-viz-tui`'s `style_color` aligned with `NAMED_STYLES` and `HASH_PALETTE` here; the mapping is per the brief.
  3. `egui_plot` is **not** needed.

  No workspace dependency changes.

## 2026-11-27 · main
- Merged `wp/2d` (adv-viz-egui): 16 tests pass (+1 ignored perf: 1000×1000 grid ~0.6–1.0 ms/frame), workspace clippy clean. Its style table matches adv-viz-tui. Optional follow-up: add a change counter to GridState so the egui texture path can skip hashing. Removed the wp-2c/wp-2d worktrees after merging.
- Removed the worktrees of the 7 merged wave-1 WPs (branches kept). Launched WP 3c (custom `asm` view kind + VM example)
  early, since it only needs adv-viz, adv-viz-tui and adv-viz-egui, which are all merged.
- The usage limit interrupted 2a, 2b, 3c, 4a and 4b again. After the reset they were resumed in place, told to check
  that their worktree was intact and to recreate it from their branch if not.

# WP 2b — adv-app log

## 2026-11-27 · wp/2b
**Created / changed**
- `crates/adv-app/src/lib.rs`: implemented `AppCore` (the private stub field was replaced). The
  existing public signatures are unchanged. Added public items: `Services`, `AocValidator`,
  `AppCore::{start_with, start_with_services, with_scene, scene_for, provider_labels,
  parts_per_puzzle, web_url, registry, templates, select_set}`, `RunRecord::new`,
  `PuzzleSession::{run, runs_for, is_running, visible_parts}`, and re-exports `Labels` and `Scene`.
  Added a `no_run` UI-loop doc example.
- `crates/adv-app/src/engine.rs`: shared state, command handlers, provider, discovery, watcher,
  state saving and the main loop.
- `crates/adv-app/src/runs.rs`: run batches and event folding/coalescing.
- `crates/adv-app/src/tree.rs`: tree building and verdict aggregation.
- `crates/adv-app/tests/app.rs` (15 integration tests), `tests/bin/fake.rs` (the
  `adv-app-fake-solution` helper bin).
- `crates/adv-app/Cargo.toml`: added `async-trait` (workspace dependency) and the `[[bin]]`.
- `crates/adv-app/GUIDE.md`, this log.

**Decisions**
- Commands are handled in order on the engine loop. Only awaiting work is spawned, so the
  `Open` → `RunSample` order holds: the session exists synchronously.
- Run ownership uses generations: a slot's generation lives in the session `Slot` (next to the
  records), so a superseded run can't write into the new record. Lock order: engine → slot → UI locks.
- Samples of one part/solution run sequentially in one task, building only once, to avoid
  concurrent builds of the same project. Cancellation is per batch.
- Coalescing: lifecycle `RunEvent`s are forwarded as `Event::Run`. Output (`Line`/`Stderr`/
  `BuildOutput`) is folded in and signalled by a `SessionChanged` at most every 30 ms.
- Verdicts are only set for runs that exited. A cancelled, timed-out or failed build has `verdict = None`.
- Submit also refuses `Fail` (an answer that differs from the known accepted one) and doesn't resend
  an already accepted answer (`Notice`). This is stricter than the brief, which only asked to refuse
  KnownWrong.
- Accepted answers shown on a description are copied into `state.solved`, so the tree and the
  real-run verdicts know them.
- Login saves to the keyring and falls back to the default token file when the keyring is
  unavailable (a capturing validator keeps the user name, so it isn't validated twice).
- `select_set(set)` was added instead of a new `Command` variant (that would change the contract
  enum). Progress is fetched only when the store has a token.
- Restored tabs are reopened before `start` returns, inside the runtime context, so
  `open_sessions()` is right immediately.
- A test constructor `start_with_services` injects the provider, validator and credential store, so
  tests never touch the real keyring. `start` → `start_with` → `start_with_services`.

**Commands run**
- `cargo build -p adv-app`: the first attempt failed because `gen` is a reserved keyword in edition
  2024; renamed it to `generation`. Then OK.
- `cargo test -p adv-app`: the first run had 14/15 passing. The failure was that restored tabs
  weren't visible right after `start`, which was fixed by restoring synchronously. Since then
  15/15 + 1 unit + 1 doctest pass, repeated 4× with no flakes (~0.85 s).
- `cargo clippy -p adv-app --all-targets`: clean. `cargo fmt -p adv-app`.

**Requests for integration**
- `Cargo.lock` needs `async-trait` under `adv-app` (regenerated at merge; not committed here).
- Optional: a `Command::SelectSet(u32)` variant could replace `AppCore::select_set` if the front
  ends prefer commands.

# WP 2a (cli) — action log

## 2026-11-27 · wp/2a
- `git switch -c wp/2a`. Read `docs/WP.md` and `docs/PLAN.md`; the guides of adv-core, adv-provider, adv-auth,
  adv-watch, adv-protocol, adv-viz and sdk/go; `templates/go`; and the relevant sources (cursor, state, verdict,
  samples, scaffold, run, `AocProvider`, auth `login_paste`/`auth_status`).
- Implemented every verb in `apps/adv/src/cli/`, split into `mod.rs` (clap, `Ctx`, errors), `style`, `target`,
  `check`, `solve` (solve + submit), `output`, `render`, `challenge`, `list`, `progress`, `new`, `fetch`, `auth`
  and `init`.
- Cargo.toml: added `adv-viz`, `crossterm`, `serde`, `serde_json`, `toml` and `async-trait` (workspace deps),
  the tokio `signal` feature (for Ctrl-C in `--watch`), and a `[[bin]] adv-e2e-echo` (`tests/bin/echo.rs`,
  `test = false`).
- Decisions:
  - **The last real-run answer goes in `.adv/cli-last.toml`** (CLI-owned), because `State` is adv-core's
    contract. `adv submit` with no answer uses it.
  - **Added `--yes` to `submit` and a global `--no-color`.** No other public signature changed. `main.rs` is
    untouched.
  - **`ADV_OFFLINE=1`:** the `TokenFn` returns `None`, so no request is ever made. Without it, the e2e tests could
    pick up a developer's keyring token and hit adventofcode.com. The test config also points `base_url` at a
    closed port.
  - **Non-interactive behavior** (stdin or stdout not a TTY):
    - `Choose` → an error listing the candidates (use `-s`);
    - `NoSolution` → an `adv new` hint, exit 1;
    - an Unknown answer → not submitted, with a hint;
    - `init` → no contact prompt (it prints where to set `aoc.user_agent`);
    - `new` → defaults.
  - **Exit codes:** 1 for failures, 2 for "no samples".
  - **The `-vv` scene render needs an explicit `-vv`.** The configured `sample_verbosity` (2) alone streams
    logs but does not render the scene.
  - **`solve` uses the description answer only when the page is already cached**, so it never fetches just to
    judge.
  - **Known-wrong and Fail verdicts are never submitted**, even with `--submit`/`--yes`.
  - **e2e examples run in place:** `solution_roots` in the temp project is set to the absolute path of
    `solutions/examples/<demo>`, so `go.mod`'s `replace ../../../sdk/go` stays valid.
- Created `solutions/examples/go-demo/` (a copy of `sdk/go/examples/demo/main.go`, `adv.toml` running `go run .`
  with `GOWORK=off`, and a `go.mod` with `replace adv.local/sdk => ../../../sdk/go`) and
  `solutions/examples/plain-demo/` (zero-SDK Python). Both claim aoc 2015 day 1, parts 1 and 2.
- Commands and outcomes:
  - The first `cargo build -p adv` compiled cleanly.
  - First `cargo test -p adv`: two unit-test assertions were wrong (heading spaces are Plain spans; at width 24
    the link URL wraps). I fixed the tests.
  - The e2e `solve` test then panicked: `Runner::start` was called outside the runtime (the
    `block_on(stream_run(runner.start(..)))` argument is evaluated before `block_on` runs). I moved the call
    into an `async` block.
  - Final: 22 unit tests and 13 e2e tests pass. The Go and Python demos actually ran; they were not skipped.
  - `cargo clippy -p adv --all-targets`: one `single_match` warning, fixed, now clean. `cargo fmt -p adv`
    applied.
  - A manual `check --watch` run in a temp project re-ran after a file edit. A manual `-vv` run of the Go demo
    showed the grid and the values.
- Did not commit `Cargo.lock` (it is regenerated at merge).
- **Requests for integration:**
  - The Rust SDK (WP 1f) was merged after this branch started. A `solutions/examples/rust-demo/` e2e example
    is left to the integrator.
  - The `adv-e2e-echo` bin is installed by `cargo install --path apps/adv`. If that matters, move it behind a
    feature or into a separate test-support crate.

## 2026-11-27 · main
- Merged `wp/2b` (adv-app): 17 tests pass. Accepted the stricter submit rules (also refuses an answer differing from
  the accepted one, and doesn't resend an accepted answer). Regenerated Cargo.lock.
- Merged `wp/2a` (CLI): 22 unit + 13 e2e tests pass (Go and Python demos ran). Accepted the `ADV_OFFLINE=1` env,
  the `.adv/cli-last.toml` for the last answer, and `--yes`/`--no-color`. Regenerated Cargo.lock.
- Integrator follow-up for 2a: added `solutions/examples/rust-demo` (Rust SDK demo with its own target dir) and the
  `check_rust_demo` e2e test, which passes. Open items: the `adv-e2e-echo` helper bin gets installed by `cargo install`,
  and `adv init` doesn't create `lib/<lang>/` (the repo ships them).
- Launched WP 3a (TUI) and WP 3b (GUI).

# WP 4b (typescript) — action log

## 2026-11-27 · wp/4b
- Branched `wp/4b` from `main` (`wave-1`, 1fcce61). Read docs/WP.md, PLAN (SDKs, kit), the adv-protocol GUIDE + `invocation.rs`/`message.rs`/`views.rs`, sdk/spec KIT.md/GUIDE.md and the 92 cases, the Rust SDK (`emit.rs`, `shadow.rs`, `run.rs`, kit search/viz, tests) and the Go SDK (`run.go`, `ctx.go`, `views.go`, kit viz/search), `scaffold.rs` (`sdk_rel`, `parse_hint`) and the xtask runner table.
- The work was interrupted once by an API rate limit after kit.ts was written. The worktree and branch were checked afterwards (`git status`: intact, untracked SDK files present, branch `wp/4b`) and work resumed.

### Created
- `sdk/typescript/`:
  - `adv.ts` (protocol layer), `kit.ts` (the full KIT.md), `conformance.ts`, `tests/protocol.test.ts`, `examples/demo.ts`
  - `package.json` (`"type": "module"`), `tsconfig.json` (editor only), `GUIDE.md`
- `templates/typescript/{adv.toml.tmpl, main.ts.tmpl, package.json.tmpl}`.
- `lib/typescript/{user.ts, package.json}` (the example helper `sum`).

### Decisions
- **Mirrors the Rust design** (it is more complete than Go's in these areas):
  - per-view shadows with "latest style per target" highlights
  - a v2 snapshot followed by a decoration patch; a decoration-only change sends `clear_highlight` (+ `clear_markers`) + re-send
  - lazy declaration, so chained builders are free
  - custom kinds queue ops until the frame
  - same-view ops coalesced into one line (≤ 1024 ops)
  - identical frame labels for search viz
  - Pointer and annotation changes are treated as data changes, so they are re-sent after a snapshot.
- **Output:** an in-memory string buffer written with `fs.writeSync(1)` (never async stdout).
  - It is flushed at 64 KiB, every 50 ms at message boundaries, and at exit.
  - EAGAIN is retried with `Atomics.wait` (1 ms), partial writes are continued, and EPIPE stops output.
  - Progress is throttled at 20 ms but keeps the latest value (Go behaviour), so the last one is always delivered.
- **Exit codes:**
  - 0 ok
  - 1 thrown, rejected or returned `undefined`/`null` (the Node convention, and Go's code)
  - 2 usage (bad flag or unknown part, as in Rust)
  - 3 not implemented (`null` part or `todo()`, as in Rust)

  Rust's 101 is panic-specific and was not copied.
- **`console.*` is redirected while a part runs:** to ungated `log` messages in ndjson (exact ordering in the shared buffer) and to stderr in plain mode (stdout stays answer-only). This fixes the interleaving limitation the Go SDK documents.
- **Hashing story:** `keyOf` (primitives, then `Point.key()`, then a `key()` method, then JSON text).
  - `Point.key()` is numeric for |x|, |y| < 2^25 and the string `"x,y"` otherwise (injective, invertible).
  - `HashMap`/`HashSet` are built on it, and every kit function that needs identity takes an optional key function.
- **API shape:**
  - Positions accept `Point | {x, y} | [x, y]`, and grid methods take `(x, y)` or a position.
  - `parse<T>()` is generic.
  - `Dir.fromChar` throws (and `tryFromChar` returns `undefined`).
  - Searches return `{dist, goal, path, parent, goalDist, pathTo}`, and `isGoal` may be skipped in favour of the options object.
  - `combinations`/`permutations` are generators.
  - `crt`/`lcm`/`modPow` use bigint internally and return `number` when safe.
- **Demo:** the Rust and Go demos differ in part 2. I followed the Go one (used by the 2a e2e tests): part 1 sums the ints and stars each line's digits, one frame per line; part 2 sums the per-line maxima.
- **Template:** `node main.ts`, with the SDK imported by `{{sdk_rel}}/sdk/typescript/adv.ts`. `package.json` has `"type": "module"` so Node never warns about a typeless module. The kit and user imports are commented out (TS has no unused-import cost, but this keeps the skeleton minimal), with a comment table of parse calls next to `{{parse_hint}}`. `part2` returns `todo()`.

### Commands and outcomes
- `node sdk/typescript/conformance.ts`: **92 passed, 0 failed** on the first run.
- Demo by hand: plain p1 gave `12` and p2 `13`. Ndjson v2 gave hello/view/snapshot/layout, then a value + snapshot + frame per line, then a log and the answer. At v3 the patches were coalesced. `--part 3` exited 2, and `--year x` exited 2 with a message.
- `node --test sdk/typescript/tests/` **failed**: Node 25 treats the directory as a module path. Switched to `node --test "sdk/typescript/tests/*.test.ts"` (documented in GUIDE).
- First test run: 26/27. `flush()` did not declare pending (lazy) views, so a shown but untouched grid was never sent. Fixed: `Emitter.flush` now declares pending views. Then **27/27**.
- Template rendered by a scratch script into `solutions/_tmp_check/2025/01`. Plain and ndjson runs worked. `todo()` first reported its location inside adv.ts, so `location()` now skips SDK frames, and the report became `main.ts:32:10` with exit 3. The render was deleted (`solutions/` did not exist before).
- Perf (scratch script, 1M `Grid.set`): 24 ms at v0, 86 ms at v2, 236 ms / 34.8 MB at v3.
- `cargo xtask sdk-test typescript`: `[ ok ] typescript`.

### Deviations
- Exit code 1 (not Rust's 101) for a thrown part.
- `node --test` needs a glob on Node 25, not the directory form given in the brief.

### Requests for integration
- `sdk/spec/GUIDE.md` and docs could mention the run command `node --test "sdk/typescript/tests/*.test.ts"`. Nothing else is needed.
- The 2a e2e tests can add `sdk/typescript/examples/demo.ts` (same puzzle and answers as the Go demo) to `solutions/examples/` with `command = ["node", "<path>/demo.ts"]`.

### Limitations
- There is no big-stack execution, so deep recursion is limited to Node's default stack. A Worker with `resourceLimits.stackSizeMb` is a possible future option.
- `ints`/`parse` give `number` (use `bigInts` beyond 2^53).

## 2026-11-27 · main
- Merged `wp/4b` (TypeScript SDK): 92/92 conformance, 27/27 protocol tests (`node --test "sdk/typescript/tests/*.test.ts"`; Node 25 needs the glob). Added `solutions/examples/ts-demo` and the `check_ts_demo` e2e test. Exit codes: a throw gives 1 here vs. Rust's 101 (Go uses 1); left as is, documented.

# WP 4a · python-sdk — log

## 2026-11-27 · wp/4a

### Created
- `sdk/python/adv/`: the protocol layer.
  - `__init__.py`: `run`, `run_with`, `Ctx`, `Input`, `layout`, the exit codes, and the `lib/python` path hook.
  - `_invocation.py`: a port of `invocation.rs`.
  - `_emit.py`: `Emitter`, `Marks` and the per-kind shadows.
  - `_views.py`: the view handles and `NULL_VIEW`.
- `sdk/python/adv/kit/`: all of KIT.md.
  - `text.py`, `grids.py`, `geom.py`, `colls.py`, `search.py`, `mathx.py`, `viz.py`.
- `sdk/python/conformance.py`: the runner for all adapters in `sdk/spec/GUIDE.md`.
- `sdk/python/tests/test_protocol.py`: 37 unittest cases.
- `sdk/python/examples/demo.py`: the same invented puzzle as the Go demo. Part 1 sums the ints with a grid starred line by line, one frame per line. Part 2 sums the per-line maxima.
- `sdk/python/GUIDE.md`.
- `templates/python/{adv.toml.tmpl, main.py.tmpl}`.
- `lib/python/user/__init__.py`: the user library docstring and an example helper, `chunks`.

### Decisions
- **PYTHONPATH.** `crates/adv-core/src/manifest.rs::expand` knows only `${ADV_ROOT}`, `${ADV_SOLUTION_DIR}` and `${ENV:NAME}`. There is no path-separator variable, so two entries cannot be joined portably.
  - The manifest sets `PYTHONPATH = "${ADV_ROOT}/sdk/python"`.
  - Importing `adv` appends `lib/python` to `sys.path`: `$ADV_ROOT/lib/python` (`run.rs` exports `ADV_ROOT`), or else the path relative to the SDK file.
  - `main.py` falls back to `{{sdk_rel}}/sdk/python` relative to itself when `adv` is not importable, so manual runs need no env.
  - `python` stays as `command[0]`, with a comment showing `python3` / `py -3`.
- **Module names.** The kit package uses `grids.py`, not `grid.py`, because the submodule would shadow the `kit.grid()` function attribute. Likewise `colls.py` and `mathx.py` avoid any confusion with the stdlib modules.
- **Shadows and decorations** follow the Rust model exactly (`shadow.rs`): latest style per target, data changes resend snapshot + decorations, and decoration-only changes resend clear + current. Pointers, `pc` and annotations count as data. The final flush happens before `answer`.
- **Output.** Messages are written into `sys.stdout`'s own buffer, after reconfiguring it to utf-8 with `newline="\n"`, rather than through a separate writer. This keeps a stray `print()` in order with SDK messages.
  - Flushes happen at most every 50 ms and at the end.
  - Patch ops are kept as pre-encoded strings and joined when the line closes (cap 1024).
  - `grid_set` is hand-formatted.
- **Thread stack.** Windows CPython rejects `threading.stack_size` ≥ 256 MiB (`size not valid`), so `run` tries 1 GiB → 512 MiB → 256 MiB − 64 KiB → 64 MiB. The recursion limit is 1,000,000.
- **`memoize` deviates from "wrap functools.cache".** Measured on 3.14 / Windows: the C `functools.cache` wrapper uses about 2.6 KB of native stack per level, so it hit `RecursionError: Stack overflow` at depth 100k even with a 256 MiB stack.
  - A pure-Python dict wrapper keeps the recursion on the interpreter's frame stack: depth 3M worked in the probe.
  - It is about 1.5× slower on hits.
  - `memoize(maxsize=n)` still uses `functools.lru_cache`.
- **Exit codes.** 0 ok, 1 exception or `None` result, 2 usage or unknown part, 3 `NotImplementedError` / `NotImplemented` / omitted `part2`.
  - Rust uses 101 for a panic, and Go uses 1 for everything. Documented in the GUIDE.
- **RecursionError tracebacks** are printed with `limit=-40`. Formatting a million-frame traceback took more than 2 minutes.
- **Plain mode** sends logs to stderr; values are dropped (the Rust behavior).

### Commands
- `python -I sdk/python/conformance.py`: 92 passed on the first full run.
- `python -m unittest discover -s sdk/python/tests`: 37 OK.
- `py -3.12` for both: also pass. 3.10 is not installed.
- `cargo xtask sdk-test python`: `[ ok ] python`, 92 passed, 0 failed.
- Recursion probes (scratch script):
  - `functools.cache` at depth 100k: stack overflow with a 64 MiB stack (the first run, when the 1 GiB / 256 MiB sizes were silently rejected) and also with 256 MiB − 64 KiB.
  - Python wrapper at depth 100k: OK.
  - Plain recursion at depth 990k: OK.
- Performance probe, 1M `g[p] = v` on a shown 1000×1000 grid:
  - v0: 0.43 s.
  - v3: 0.84 s / 37 MB.
  - v2 with 1000 frames: 35 s / 1 GB (whole snapshots; a known limitation shared with the other SDKs).
  - 1M `ctx.frame()` + `ctx.log()` at v0: 0.11 s.
- Template check: rendered into `solutions/_tmp_check/` with a scratch script.
  - `python main.py --part 1 --verbosity 1` printed `2` with the log on stderr.
  - `--part=2 --format ndjson` gave exit 3 with an `error` message.
  - With `ADV_ROOT` and `PYTHONPATH` set, `import user` resolved.
  - `adv.toml` parsed with `tomllib`.
  - The directory was deleted afterwards.

### Deviations
- `memoize` is a Python dict wrapper, not `functools.cache` (see Decisions).
- Exit code 1 (not Rust's 101) for exceptions.
- The demo follows the Go demo (part 2 = sum of the per-line maxima), not the Rust one (part 2 = BFS reachability).

### Requests for integration
- None required.
- Optional: `${PATHSEP}` (or a list-valued env) in `manifest::expand` would let manifests set multi-entry `PYTHONPATH`/`NODE_PATH`. The Python SDK does not need it.

## 2026-11-27 · main
- Merged `wp/4a` (Python SDK): 92/92 conformance, 37 unit tests. `cargo xtask sdk-test` now runs **all four SDKs green**. Accepted the custom pure-Python memoize, which avoids native stack overflow on Windows. Added `solutions/examples/py-demo` and the `check_py_sdk_demo` e2e test, which passes. Launching WP 4c (webview login).

## 2026-11-27 · wp/3c

**Scope:** custom-viz. Built the `asm` custom kind (protocol, state, TUI and egui renderers,
registration), the example solution `solutions/examples/vm-toggle`, and
`crates/adv-viz-custom/GUIDE.md` as the end-to-end tutorial for custom kinds.

### Created
- `crates/adv-viz-custom/src/asm/protocol.rs`: `AsmProps`, `ProgramLine`, `AsmSnapshot` and `AsmOp`, as serde types that serialize and deserialize; `KIND`, `DEFAULT_JUMP_OPS`; the helpers `parse_text`, `parse_int_arg` and `arg_text`.
- `src/asm/state.rs`: `AsmState` (`ViewState`), `AsmLine`, `Register`, with accessors for renderers.
- `src/asm/tui.rs`: `AsmTui`, a three-column layout with a narrow fallback.
- `src/asm/egui.rs`: `AsmEgui`, plus `tooltip_text` and `heat_color`.
- `src/asm/mod.rs`: the `ASM_KIND` factory, `MODIFIED_STYLE`, `HEAT_STYLES`.
- `src/lib.rs`: `KINDS` and the three `register_*` bodies.
- Tests: `tests/asm_state.rs` (10), `tests/asm_tui.rs` (5), `tests/asm_egui.rs` (3), `tests/example_fixture.rs` (4); fixtures `tests/fixtures/vm-toggle.v{2,3}.ndjson`.
- `solutions/examples/vm-toggle/`: `Cargo.toml`, `adv.toml`, `src/main.rs`, `sample.txt`, `README.md`. These were rendered by hand from `templates/rust` with `sdk_rel = ../../..` and bin `aoc_2015_25_vm_toggle`. `serde_json = "1"` was added for `json!`.
- `crates/adv-viz-custom/GUIDE.md`, this log.
- `crates/adv-viz-custom/Cargo.toml` gained `indexmap.workspace = true` (ordered registers in the snapshot) and the dev-dependency `adv-core.workspace = true` (to validate the example's `adv.toml`). Both are existing workspace deps.

### Decisions
- **The `edit` op's field is `opcode`, not `op`.** Patch ops are internally tagged by `"op"`, so an `op` field is impossible: serde rejects it at compile time. This is a deviation from the brief's `edit { line, op?, … }`.
- **`step.pc` is the *next* pc.** The executed line is the previous pc, or `executed` when given; its count is bumped. `step` clears the per-step flags (changed registers, just-edited line). The documented emission order is step → effects → frame.
- **A line is modified while its text differs from its original**, so toggling twice reverts the display. The original text is kept from the snapshot, or from the snapshot's per-line `original`, so a re-snapshot can keep showing modifications.
- **Hotness is log-scaled**, `ln(1+c)/ln(1+max)`, so tight loops don't wash out the rest of the program.
- **Jump detection** uses only a static integer last argument, as the brief asks, including for `cpy` (so a jnz toggled into cpy keeps its arrow). A signed operand is always relative, and `absolute_jumps` switches unsigned operands to absolute. I did not resolve register operands: it would be wrong for `cpy x r`.
- **Props additions** beyond the brief: `jump_ops` (as requested) and `absolute_jumps`. Snapshot additions: `halted`, `counts` and per-line `original`. Op additions: `halt.reason`, `step.executed`, and `mark` with `style: null` to clear.
- **Example puzzle id:** `aoc/2015/25`, parts 1 and 2, used as a placeholder and documented in `adv.toml` and the README. Part 1 is register `a` at the halt (7); part 2 is the number of executed steps (37). The language (`cpy/inc/dec/jnz/tgl` plus `out`) and the sample program are invented.

### Commands and outcomes
- `cargo build -p adv-viz-custom --all-features`: the first try failed for two reasons. Serde reported "variant field name `op` conflicts with internal tag", fixed by renaming the wire field to `opcode`. The egui `State::offset` field is private, fixed with `clamped_offset()`. After that it was OK.
- `cargo clippy -p adv-viz-custom --all-features` flagged one redundant closure, which I fixed. Then `--all-targets --all-features` and `--all-targets --no-default-features` were both clean.
- `cargo build -p adv-viz-custom --no-default-features --features tui` and `… --features egui`: OK.
- Example, from `solutions/examples/vm-toggle`: `cargo run --release --quiet -- --year 2015 --day 25 --part 1 < sample.txt` printed `7`, and part 2 printed `37`. The `--format ndjson --verbosity 3` and `--verbosity 2` runs were recorded as fixtures, 85 lines each. Every line parses with `adv_protocol::parse_line`, and the test asserts it.
- `cargo test -p adv-viz-custom`: 22 passed. The first egui run failed on one assertion of mine, which wrongly expected `↯` for a non-pc line; I fixed the assertion. `--no-default-features` runs 12 tests, all passing.

### Requests for integration
- None required.
- Optional: `adv-app`, `adv-tui` and `adv-gui` should call `adv_viz_custom::register_kinds`, `register_tui` and `register_egui` after building the builtin registries, if they don't already.
- Optional: `adv-viz-egui` could export its private `mono`, `char_width` and `row_height` helpers for custom renderers. `AsmEgui` re-implements them.
- `Cargo.lock` gains `adv-viz-custom → indexmap` and the dev-dependency on `adv-core`. I did not commit the lockfile; it is regenerated at merge.

### Known limitations
- Jump arrows are static (no register operands, no taken or not-taken information). The TUI draws only the pc's arrow.
- The example's placeholder id means it shows up under aoc/2015/25, and running it on the real 2015/25 input fails to parse.

## 2026-11-27 · main
- Merged `wp/3c` (adv-viz-custom: the `asm` kind, TUI + egui renderers, vm-toggle example on placeholder aoc/2015/25): 22 tests pass, workspace clippy clean, Cargo.lock regenerated. The edit op uses `opcode` (serde tag clash). The TUI/GUI WPs (in progress) were already told to call the register_* functions.
- User instruction: no mouse/screen takeover for GUI testing until they say it's OK. Relayed to WP 3a, 3b and 4c
  (headless tests and compile checks only). Manual GUI/TUI verification is deferred until the user approves.

# WP 4c · webview-login — log

## 2026-11-27 · wp/4c

### Created / changed
- `crates/adv-auth/src/webview.rs`:
  - implemented `capture_cookie`
  - added `AOC_WEBVIEW`, `POLL_INTERVAL` and `login_browser_blocking`
  - added the pure helpers `is_done_url`, `cookie_domain_matches` and `select_cookie`, with 6 unit tests
- `crates/adv-auth/src/webview/gui.rs`: the tao/wry window (event loop, webview, polling, cookie read).
  - It is compiled for Windows, macOS, Linux and the BSDs.
  - Other targets get a "not supported" error.
- `crates/adv-auth/examples/webview_login.rs`, plus `[[example]] required-features = ["webview-login"]` in `crates/adv-auth/Cargo.toml`. No dependency changes were needed.
- `crates/adv-auth/GUIDE.md`: appended a "Browser login" section.

### Decisions
- **wry 0.58 API, checked in the registry source.** `WebView::cookies()` and `cookies_for_url()` return `cookie::Cookie<'static>` and read the native store, so httpOnly cookies are included.
  - The native stores are the WebView2 CookieManager, WKHTTPCookieStore and WebKitCookieManager.
  - I call `cookies()` and filter the results myself, because on macOS `cookies_for_url` requires `cookie.domain() == url.domain()` exactly.
  - Owning the filter also makes `.adventofcode.com` vs `adventofcode.com` explicit and testable.
- **The cookie is read in the event loop, not in the wry callbacks.**
  - The navigation and page-load handlers only send the URL through an `EventLoopProxy`.
  - The loop uses `ControlFlow::WaitUntil`, plus a 1 s fallback poll of `webview.url()`.
  - The cookie is read only on a "done" URL, so a session cookie set mid-flow on `/auth/...` is not captured early.
- **Incognito mode.** It rules out stale sessions and leaves nothing on disk. The cost is that the user signs in every time.
  - On WebView2, an explicit `WebContext` data dir (`<cache>/adv/webview`) replaces wry's default folder next to the exe, which may be read-only.
- **tao panics on event-loop creation** off the macOS main thread, with no display, or for a second loop. These panics are caught with `catch_unwind` and mapped to `AuthError::Validation`.
- **Linux is supported, with no extra deps.** tao already initializes GTK. The code uses `WindowExtUnix::default_vbox` + `WebViewBuilderExtUnix::build_gtk`, following wry's `examples/cookies.rs`.
- **Called inside a tokio runtime,** `login_browser_blocking` returns an error instead of panicking in `block_on`. The check is `Handle::try_current`.

### Commands
- `cargo build -p adv-auth --features webview-login`: ok.
- `cargo build -p adv-auth --features webview-login --example webview_login`: ok.
- `cargo clippy -p adv-auth --all-targets --features webview-login`: clean. The same without features: clean.
- `cargo test -p adv-auth --features webview-login`: 29 passed. `cargo test -p adv-auth`: 23 passed.
- The first `rustfmt --check` failed (formatting only). Fixed by running `rustfmt` on my files.
- One bash heredoc command failed (shell quoting) before writing anything. I redid it with file tools.
- I did **not** run the example; the brief rules out GUI and real-site testing.

### Deviations
- Added an `[[example]]` table to `adv-auth/Cargo.toml`, which `required-features` needs.

### Requests for integration
- CLI: wire up `adv auth login aoc --browser`.
  - Put it behind a CLI feature `webview-login` that forwards to `adv-auth/webview-login`.
  - Call `webview::login_browser_blocking(store, validator, "aoc", target, &AOC_WEBVIEW)` from `main` **before** the tokio runtime is entered.
  - See GUIDE "Browser login → Threading".

### Limitations
- It has only been compiled on Windows. A compiler has not checked the macOS and Linux code paths.
- Google sign-in typically refuses embedded webviews.

## 2026-11-27 · main
- Merged `wp/4c` (webview login): 29 adv-auth tests pass with the feature on. Wired `adv auth login --browser` in the CLI: new `apps/adv` feature `webview-login` (default on) → `login_browser_blocking` on the main thread; without the feature it falls back to paste. CLI tests 38/38 pass; clippy clean with and without default features. The real window was **not** opened (user instruction); manual verification is pending the user's OK.

## 2026-11-27 · wp/3b
**Scope:** `apps/adv-gui/**` (egui desktop app). Branch `wp/3b` from `main` (1d38bb4).

### egui_dock compatibility
- Checked `~/.cargo/registry/.../egui_dock-0.22.0/Cargo.toml`: it depends on `egui = "0.37"` (default-features off). `cargo build -p adv-gui` built `egui_dock v0.22.0` against the single `egui v0.37.0` in the graph. **Compatible.** The workspace pin is kept, with no crate-local override and no hand-rolled tab bar.

### Created
- `src/lib.rs`, the library; `src/main.rs` is only the window bootstrap. The integration smoke test needs a lib target.
- `src/app.rs`: `AdvApp`, which handles the no-project screen, events, the top bar, the tree panel, dock syncing, the `TabViewer`, dialogs, toasts and actions.
- `src/tree.rs`: pure `tree_view(TreeModel)` and `tree_ui`.
- `src/tab.rs`: the puzzle tab (header, description panel, samples and editor, output with scene and timeline, log panel).
- `src/doc.rs`: Doc → `LayoutJob` rendering.
- `src/modals.rs`: the submit, scaffold and login dialogs.
- `src/toasts.rs`: toasts.
- `src/logic.rs`: pure decision logic (submit enablement, run choice, playback/follow, tab sync, default part, log rows, badges, texts).
- `tests/smoke.rs` and `tests/bin/fake.rs` (bin `adv-gui-fake-solution`, `test = false`).
- `GUIDE.md` and this log.
- `Cargo.toml`:
  - added `adv-auth`, `adv-protocol`
  - enabled eframe's `persistence` feature crate-locally (window geometry and theme)
  - dev-deps `async-trait`, `chrono`, `tempfile` (all workspace deps)
  - the fake bin target

### Decisions
- **eframe 0.37 API:** `App::update(ctx)` is replaced by `App::ui(&mut self, ui: &mut Ui, frame)`, and panels are `egui::Panel::{top,left,bottom}(..).show(ui, ..)`. The testable entry point is therefore `AdvApp::show(&mut self, ui: &mut egui::Ui)`, driven in tests with `Context::run_ui`, rather than the `fn ui(&mut self, ctx: &Context)` the brief suggested. `Id::new` is deprecated in 0.37, so the code uses `Id::unique`.
- **Playback at a fixed fps:** `Playback` accumulates `stable_dt × fps` itself. `timeline_ui` auto-steps once per call while `playing`, so that step is undone right after the call. This keeps the widget's buttons and labels as they are.
- **Dock sync:** the dock is diffed against `open_sessions()` every frame. Tabs closed in the dock go into a `closing` set until the engine drops them, so they don't reappear for a frame.
- **Tree:** re-cloned only on `TreeChanged`. Puzzles that have solutions start expanded.
- **Auth status:** at startup `main.rs` does one `DefaultStore::load("aoc")` and shows "token: <source>" or "not logged in". After that, `AuthRequired` and `LoggedIn` events update it.
- **Initialize project here** calls `Project::init(cwd, ProjectConfig::default())` (only `.adv/`). The screen points to `adv init` for the full setup.

### Commands
- `cargo build -p adv-gui`: first build about 5 min (deps), then OK. The first compile failed because `OnCloseResponse` lives at `egui_dock::tab_viewer::OnCloseResponse`, and there were `Id::new` deprecation warnings; both fixed.
- `cargo test -p adv-gui`:
  - The first run failed: the doc render test dropped an unapplied `TexturesDelta` (fixed by calling `clear()`), and the smoke test could not find the tree solution because puzzles were collapsed (they now default to open when they have solutions).
  - Final run: 18 unit tests + 3 smoke tests pass.
- `cargo clippy -p adv-gui --all-targets`: clean. `cargo fmt -p adv-gui` applied.
- **No GUI window was launched.** On the user's instruction (relayed by the coordinator), only headless tests and builds were run.

### Deviations
- The testable entry point is `AdvApp::show(&mut Ui)`, not `ui(&Context)`, because of the eframe 0.37 API (see above).
- `Cargo.lock` was changed locally by the new `persistence` feature (ron/serde) and the dev-deps. It is not committed, per the rules, and will be regenerated at merge.

### Requests for integration
- None required. Optional: `adv-app` could expose the provider's event id (for the login service name; the GUI hardcodes `aoc`) and a `Labels`-aware set label.

### Manual checks I would have liked to do (not done: no window allowed)
- Dragging and splitting dock tabs; resizing the description and log panels inside a tab.
- How the ★ ☆ 🔒 ✔ ⟳ ☀ 🌙 ↗ glyphs render in the default egui fonts.
- Modal keyboard focus (Enter in the token field), "Open login page" opening the browser, hyperlinks.
- Playback smoothness at high fps, and following a long live run with a big grid.
- Window size and theme persistence across restarts.

## 2026-11-27 · main
- Merged `wp/3b` (adv-gui): 18 unit + 3 headless smoke tests pass, clippy clean, egui_dock 0.22 compatible as pinned. Regenerated Cargo.lock. No window was opened; the manual GUI checks listed in the WP report are pending the user's OK.

# WP 3a (tui): action log

## 2026-11-27 · wp/3a
**Created or changed (owned paths only):**
- `crates/adv-tui/Cargo.toml`:
  - added the crate-local workspace deps `adv-auth` (login instructions), `adv-protocol` (`LogLevel`) and `chrono`;
  - added the `[[bin]] adv-tui-fake-solution` test helper;
  - added the dev-deps `tempfile`, `async-trait` and `serde_json`.
- `crates/adv-tui/src/{lib,app,ui,tree,modal,doc,editor}.rs`: the full TUI (see GUIDE.md).
- `crates/adv-tui/tests/{render.rs,core.rs,bin/fake.rs}`, `crates/adv-tui/GUIDE.md` and this log.

**Decisions:**
- **Pure core.** `update(&mut App, Action)` queues `Effect`s (`Send`, `SelectSet`, `EditExternal`), and `action_for_key` maps keys according to the modal, focus and view.
  - Engine data reaches the UI as `TabSnapshot`s. `App::sync` refreshes only the sessions that events named.
  - Scenes and logs are borrowed at draw time through the `CoreView` trait, which is implemented for `AppCore` and faked in the render tests.
- **`draw` takes `&mut App`** (the brief said `&App`), because the renderers clamp scroll and maintain the `TuiCtx`s, view ids and mouse hit areas.
- **Focus keys.** Tab focuses the pane when pressed in the tree, and cycles sub-views when pressed in the pane (the brief's "1–4 or Tab"). Esc goes back to the tree. Ctrl-←/→ switch tabs.
- **Run selector.** An explicit part or input overrides the automatic choice:
  - the automatic part is that of the newest run;
  - the automatic input is the real input if its run is the newest, else a running sample, else a failing one.

  `r` resets the input to automatic, and `R` selects the real input.
- **Timeline.**
  - `scrub = None` means follow live, any scrub pins a frame, and `End` follows again.
  - The scrubber resets when a run is new or restarted.
  - Playback defaults to 10 fps and ranges from 1 to 60 fps.
- **Sample editing.**
  - With `$VISUAL`/`$EDITOR` set, the TUI is suspended and the editor opens a temp file: an `expected:` line, a `---` line, then the input.
  - Without them, an in-app text area modal opens.
- **Tab bookkeeping.** Tabs opened or closed locally are kept or hidden (pending sets) until `open_sessions()` catches up, so tabs don't flicker.
- **Doc rendering** is reimplemented in `doc.rs`, a port of the CLI renderer to ratatui styles.

**Commands:**
- `cargo build -p adv-tui`: ok, with one unused-import warning, which was fixed.
- `cargo test -p adv-tui --lib`: the first run passed 15 of 16.
  - `tree_navigation_expand_collapse_and_open` failed because `End` already landed on the 2024 set, so `SelectSet` was emitted earlier than the test expected.
  - The test was corrected; 16 of 16 now pass.
- `cargo test -p adv-tui --test render`: the first run failed because the Runs table columns were too wide for a 78-column pane, which clipped "not fetched" and the time. The columns were narrowed; 6 of 6 now pass.
- `cargo test -p adv-tui --test core`: 1 of 1 passes, in about 2.6 s.
- `cargo clippy -p adv-tui --all-targets`: 2 warnings, a large enum variant on `Action` (allowed) and a collapsible `if` (fixed). Now clean.
- `cargo fmt -p adv-tui` and `cargo build -p adv`: ok.
- On the user's instruction, relayed mid-task, the TUI was **not** launched interactively. Only TestBackend tests and state-machine tests were used.

**Deviations:**
- `draw` takes `&mut App`.
- No wave-0 contract signature changed (`run` and `TuiOptions` are as before).
- Public items added:
  - the modules `app`, `ui`, `tree`, `modal`, `doc` and `editor`;
  - the functions `new_app`, `apply_effects` and `run_with_core`.

**Requests for integration:** none. `Cargo.lock` changed locally because of the new crate deps. It is not committed, since it is regenerated at merge.

**Not verified manually (would like to):**
- real terminal rendering and colors in Windows Terminal and Unix terminals;
- mouse capture and the wheel;
- delivery of Ctrl-←/→;
- `$EDITOR` suspend and resume;
- the terminal restore by the panic hook;
- pasting the token into the login modal.

## 2026-11-27 · main
- Merged `wp/3a` (adv-tui): 23 tests pass (TestBackend + real AppCore integration), clippy clean, Cargo.lock regenerated. The terminal-facing paths (raw mode, mouse, $EDITOR suspend, panic restore) were not run interactively (user instruction). **Wave 3 complete** → tagged `wave-3`; all WPs merged.
- Final pass: ran `cargo fmt --all` (47 files). Fixed the egui test `default_layout_and_horizontal_weights`, which failed
  only under workspace feature unification: it compared glyph ink bounds; it now compares layout positions.
- Moved the demo solutions from `solutions/examples/` to a top-level `examples/` (and added it to the workspace
  `exclude`), so they don't appear in the user's puzzle tree (the default `solution_roots = ["solutions"]`). Fixed
  the relative SDK paths, the e2e paths and the docs; added `solutions/README.md`. e2e 16/16 and adv-viz-custom pass after the move.
- Full verification: `cargo test --workspace` gives 341 passed, 0 failed; `cargo clippy --workspace --all-targets` is clean;
  `cargo xtask sdk-test` gives rust/go/python/typescript all ok (92/92 each).
- Smoke-tested the real binary in this repo: `adv init` (non-interactive) created `.adv/` with `config.toml`. `adv new`
  for all 4 templates followed by `adv check` with a user sample ran correctly in each language (offline). The smoke
  solutions were deleted afterwards. Minor: the CLI prints "all N sample(s) passed" even when no expected answer is known.
- Wrote `ARCHITECTURE.md` (crate map, run lifecycle, protocol summary, provider/auth, on-disk layout, cursor,
  extension models, concurrency, guide index) and `README.md` (install, quick start, auth, adv.toml reference,
  writing a solution, samples, CLI verbs, TUI keys, GUI, development, the pending manual checks, etiquette).
  Ran the README's Python example against the real SDK (answer 5; part 2 exits 3).
- Guide check: all relative links in every `*.md` resolve (script check, 0 broken).
- Committed `.adv/config.toml` so this repo is ready to use as an adv project (set `aoc.user_agent` contact).
- **All work packages are merged.** Pending only the user's OK for manual GUI/TUI/webview verification.

## 2026-11-27 · main (interactive verification, user approved screen use)
- No computer-use tool was available, so I drove the apps with a PowerShell helper (`ui.ps1` in the session scratchpad):
  window screenshots via `CopyFromScreen`, clicks and scroll via `user32`, keys via `SendKeys`. The test project was a
  scratch dir with `solution_roots` pointing at `examples/` and user samples for 2015/01 and 2015/25.
- Bugs found and fixed (each with a regression test where possible):
  1. **GUI glyphs:** ★ ☆ rendered as boxes, since egui's bundled fonts lack them. Added `install_symbol_fallback` in
     `apps/adv-gui/src/main.rs` (system symbol fonts as the last fallback). Verified on screen.
  2. **Eager run picked part 2:** with no description (offline / logged out) every part counted as visible, so opening
     a puzzle ran part 2's samples while the tab showed part 1. `engine::eager_run` now picks the *first* unsolved part.
     New test `eager_run_prefers_first_unsolved_part_without_description` fails without the fix.
  3. **`asm` egui listing showed only line 0:** the ScrollArea inherited a left-to-right layout, so rows went off to the
     right. Wrapped the rows in a top-down layout. New test `listing_rows_stack_vertically` fails without the fix.
  4. **Small grids were tiny in the corner:** first view now fits and enlarges up to 3×, centred, and re-fits on resize
     until the user zooms or pans. A first version stranded the grid off-screen after a window resize (seen on
     screen); fixed, with test `grid_refits_on_resize_until_user_zooms`.
  5. **TUI tree cursor invisible:** a dark RGB background was indistinguishable in Windows Terminal, and line-level
     styles were overridden by span styles. Now reverse+bold (focused) or underline, patched per span, plus a `›`
     gutter marker. Test `tree_cursor_is_reverse_video`. Investigating showed my tool environment sets `NO_COLOR=1`,
     which the TUI correctly honours; the later checks ran with it cleared.
  6. **Login message:** stray spaces from a lost line continuation; fixed.
- Verified working: GUI (tree, tabs, samples, grid and asm views, timeline scrub, login dialog, light theme, resize);
  TUI (navigation, open/run, Output with grid and asm, scrub keys, help overlay, clean exit); browser login (the
  webview loads the real AoC login page; closing it gives "Cancelled; nothing saved."). No credentials were entered.
- Not verified: completing a real login or submission, TUI mouse and `$EDITOR`, GUI tab docking, macOS/Linux.
- Final: `cargo test --workspace` gives 345 passed, 0 failed; clippy clean.

## 2026-11-27 · main (live-site testing, user logged in via `adv auth login --browser`)
- The user logged in with the browser flow; the token is stored in the OS keyring. No answers were submitted and no
  credentials were handled by me. Requests were kept few: auth status, two calendars, one description and one input,
  plus GUI progress fetches. All went through the 3 s throttle with the default User-Agent (contact not configured).
- `adv auth status`: valid, user name parsed.
- `adv progress -y 2025`: 0/24 stars, which the raw markup confirms (plain `Day N` aria-labels, no `calendar-complete`).
  `-y 2024`: 11/50 (days 1–5 two stars, day 6 one), matching the page's `Day N, two stars` labels. **The calendar parser
  works against the live site.**
- `adv fetch -y 2024 -d 6`: title, part 1 accepted answer (from the page), part 2 visible. Samples extracted correctly
  (part 1 expects 41, part 2 expects 6; part 2 reuses the part 1 input). Input sniffed as "130×130 char grid".
- A part-1-only Python check solution in the scratch project: `adv check` gives PASS 41; `adv solve` gives the accepted
  answer, with no submit prompt. Part 2 was left to the user.
- GUI: stars and titles from live progress; the real description renders (emphasis, code blocks, lists, links);
  the sample run animates the guard path on the enlarged grid; the real run gives PASS with Submit disabled.
- TUI: the real description renders well in the Description view; the tree shows live stars.
- Improvement: a real run at the default `real_verbosity = 1` showed a bare "no views". The GUI now explains why and
  how to enable views for real runs.
- Follow-ups (not fixed): unexpanded years show local-state star counts until expanded (e.g. "2024 ★ 1" before the
  fetch); the GUI's token label shows the raw source name ("Keyring"); the TUI doc renderer leaves a space before
  punctuation after an inline link URL.

## 2026-11-27 · main (simplified puzzle list, user request)
- User request: show one year at a time (selected by other means); one row per day showing part 1 until it's solved,
  then part 2 (the user can go back to part 1); show a single row when there is one solution, and expand into a list
  only when several solutions cover the part.
- Added the shared view-model `adv_app::days` (`sets`, `default_set`, `current_part`, `day_rows`, `DayRow`), with 4 unit
  tests, so the TUI and GUI apply identical rules. `TreeSolution` now derives `PartialEq`.
- Launched two WPs in parallel worktrees: **5a** TUI list (`crates/adv-tui`) and **5b** GUI list (`apps/adv-gui`).
- Merged `wp/5b` (GUI list: year ComboBox with ◀/▶ persisted as `adv.year`, one row per day, multi-solution rows
  collapsible) and `wp/5a` (TUI list: `◂ 2024 ▸` title, `<`/`>` keys, `y` picker, one row per day, only multi-solution
  days expand). Tests: adv-gui 25, adv-tui 29; workspace clippy clean.
- Visual checks on screen: the GUI list (2024 and 2015; 2015 Day 1 shows "5 solutions", Day 25 shows its single solution
  inline) and the TUI list (year switching, expansion, opening 2015/25 with the asm view, the year picker).
- Integrator fixes after the visual check: GUI part chips placed before the variable-width day label so they align;
  TUI list no longer shows a dangling `·` badge for solutions that haven't run yet.
- Known follow-ups: the picker and title star counts for years not yet fetched this session come from local state;
  the TUI can't use `today` for the default year (AppCore doesn't expose it); the TUI year picker doesn't scroll.

## 2026-11-27 · main (local cache of progress, unknown vs 0 stars, unread puzzles, refresh; user request)
- User request:
  - keep a local cache (descriptions, inputs, available challenges, stars);
  - distinguish unknown stars from 0, and show a spinner or `?` until the data is known;
  - proactively fetch missing star data;
  - check for new challenges on the first launch each day;
  - add a manual per-year refresh with a spinner;
  - keep downloading descriptions only on demand, but style "unread" puzzles differently;
  - make the TUI year picker scroll in small windows, for sources with many sets.
- Contract changes (main):
  - `Provider::{cached_progress, has_cached_description, refresh_progress}`, all with defaults;
  - `State::last_new_challenge_check`;
  - `adv_app::{ProgressStatus, TreeSet.progress/fetched_at, TreePuzzle.stars: Option<u8>, TreePuzzle.downloaded, Command::RefreshSet}`;
  - `days::{DayRow.stars: Option, DayRow.downloaded, SetEntry.stars: Option, SetEntry.progress}`.
  - The UIs got minimal compile fixes (unknown is shown as 0 until their WPs land).
  - Full tests: 358 passed.
- Launching WP 6a (provider cache + engine fetch/refresh policy), 6b (TUI), 6c (GUI) in parallel.
- Merged `wp/6c` (GUI: `?`/spinner/⚠ stars, a "new" pill for unread days, a ⟳ per-year refresh with an "updated … ago"
  tooltip; 31 tests) and `wp/6b` (TUI: `??`/braille spinner/`!`, a `•` unread marker, `u`/F5/⟳ refresh, a scrollable and
  filterable year picker tested with 300 sets down to 20×6; 40 tests).
- Integrator fixes: the GUI stars column has a fixed width so chips stay aligned; `days::sets` ignores locked puzzles
  when deciding whether a set's stars are known (otherwise an unfetched year could show `0★` instead of `?★`; raised by 6b).
- WP 6a was interrupted by the usage limit and resumed in place.
- Merged `wp/6a`:
  - **Provider cache:** `progress.toml` per year (no TTL for `cached_progress`), with a fallback to `calendar.html`;
    `refresh_progress` forces a fetch; `has_cached_description`.
  - **Engine:** startup reads every cached set; a single fetch worker queues uncached sets newest first; a daily
    new-challenge check refreshes the newest set once per local day; user actions jump the queue with an immediate
    `Loading`; `Failed` keeps cached stars; `stars: None` while there's no data; `downloaded` is tracked and updated
    after description fetches.
  - Tests: 23 adv-app, 38 adv-provider.
- Integrator fix (raised by 6a): `days::sets` decides "known" from unlocked puzzles' star data rather than the status,
  so `Loading`/`Failed` without data stays `?★`; a fetched set with nothing unlocked totals 0. New test
  `set_stars_unknown_until_data`.
- Workspace: 387 tests pass, clippy clean.
- Visual verification against the live site (Windows 11):
  - GUI start-up shows cached stars at once, with no network; the only request was the daily check of 2025.
  - The per-year ⟳ refresh rewrites the cache; a throttled refresh shows the spinner with the cached 22★ kept visible.
    "new" pills show on undownloaded days.
  - TUI with 2016/2017 uncached: `?★` plus spinners in the title and day rows, then `0★` and `☆☆` once fetched
    (known zero); `• new` unread markers; the year picker shows real stars, filters (`201` gives 5 of 5) and scrolls in a
    small window (`1–9 of 11`).
  - Network use during this check: 2025 (daily) + 2024 + 2023 (manual) + 2016/2017 (proactive) + 2025 (daily, second
    project) + 2017 day 1 description; all throttled.

## 2026-11-28 · main (language expansion, wave L0)
- `docs/languages/CATALOG.md`: about 80 languages in families, with runtime/host sharing, import wiring, stdlib JSON,
  mise backend, popularity and per-tier effort, plus a flat priority list (user-editable; status comes from lang.toml).
- `docs/languages/AGENT-BRIEF.md`: a self-contained brief for fresh-context language agents (phases A/B/C → T1/T2/T3,
  owned paths, mise profiles, the lang.toml contract, stdlib-only, version pinning, guests reusing a host SDK).
- `sdk/<lang>/lang.toml` for rust/go/python/typescript. `cargo xtask sdk-test` now discovers SDKs from these files
  instead of a hard-coded table.
- `sdk/spec/PROBE.md` + `probe.json`, plus a probe per existing SDK. New `cargo xtask lang-check <lang>` scaffolds the
  template at depth under the gitignored `solutions/lang-dev/` and runs the probe through adv-core's Runner. It checks
  answers, gating, escaping, CRLF, errors, flags-over-env, unknown flags, plain mode, a `lib/<lang>` call, and grid views
  replayed through adv-viz's Timeline (v2 and v3). All 4 SDKs pass 16/16. A deliberately broken probe fails with
  diagnostics.
- T2-lite check: the v3 case shows that adv-viz rebuilds the same grid from a pure patch stream, so an SDK that sends
  every patch at v2 needs no companion change.
- New `cargo xtask langs [--all]`: the priority list joined with lang.toml tiers.
- mise 2026.11.14 installed (winget). Root `mise.toml` has no tools. `mise.base.toml` (MISE_ENV=base) pins
  python/node/go. Per-language `mise.<lang>.toml` profiles load only via MISE_ENV (verified).
- `.claude/skills/add-language/SKILL.md` (versioned: `.gitignore` now ignores `/.claude/*` except `skills/`).
- Deviation from the plan: phases B and C run in sequence per language, not in parallel. Kit instrumentation
  (KIT.md §4) needs views, and both phases edit lang.toml/GUIDE.md. Parallelism is across languages instead.

## 2026-11-28 · main (language run: csharp, javascript, fsharp → T3)
- Merged lang/javascript-A: template + lib + probe over the TS host SDK, Node 25.9.0; lang-check 13/13 (tier 1). Log: docs/log/lang-javascript-A.md.
- Merged lang/javascript-B: probe grid step, tier 2 (full, via the host), GUIDE views section, one template hint line (outside B's paths; invited). lang-check 16/16.
- Merged lang/csharp-A: `Adv.csproj` class library (invocation, emitter, hand-rolled JSON, Ctx, Input.Lines, 1 GiB stack), file-based template, lib/csharp, probe, selftest 38/38; .NET SDK 10.0.403; lang-check 13/13 (tier 1).
- Merged lang/javascript-C: `sdk/javascript/conformance.js` (plain JS over kit.ts, 92/92), template kit import + cheat-sheet, tier 3. lang-check 16/16, sdk-test ok.
- Merged lang/fsharp-A: `Adv.FSharp` wrapper over the C# SDK (run/run1, Option/Result unwrapping, Logf), per-solution `solution.fsproj` template, lib/fsharp, probe; lang-check 13/13 (tier 1). Its two host requests (settable `hello` SDK name, `Where()` skipping SDK frames) were forwarded to the running csharp-B agent.
- Merged lang/csharp-B: views (Views/Shadows/Layout, full T2 shadows, coalescing, frames), settable `Emitter.SdkName`, locator skips SDK frames; selftest 72/72, lang-check 16/16; fsharp lang-check still 13/13.
- Merged lang/fsharp-B: `Views.fs` F# overloads over the host views, `hello` now `fsharp/0.1.0`, tier 2 (full via host); lang-check 16/16. Its request (generic IDictionary → JSON object in the C# encoder) was forwarded to the running csharp-C agent.
- Merged lang/csharp-C: full KIT.md kit (Kit/Grid/Geom/Collections/Search/MathKit/Viz), `conformance.cs` 92/92, generic-dictionary JSON, per-project ArtifactsPath; selftest 93/93, lang-check 16/16, sdk-test ok; fsharp lang-check still 16/16.
- Merged lang/fsharp-C: curried F# kit facade (`Kit.fs`, options/F# functions/lists, `Viz` module), F# conformance runner 92/92 via the facade, per-project ArtifactsPath; lang-check 16/16, sdk-test ok. Run complete: javascript, csharp, fsharp all at T3.

## 2026-11-28 · main (language follow-ups)
- add-language skill: the priority list is an unordered `* id — note` list. New pre-steps ask to remove T3 languages
  still listed and to write missing catalog rows; a run writes rows for selected languages that lack one before
  launching; the last step removes languages the run brought to T3. `cargo xtask langs` prints `no catalog entry:` and
  `implemented (T3), still in the priority list:` lines for this (`parse_catalog_ids`, `catalog_issues`, tested).
- javascript `hello` now says `javascript/0.1.0`: the TS SDK's `run` takes `RunOptions` (new `sdk` field) and picks the
  JS name for a `.js`/`.mjs`/`.cjs` main. `lang-check` now requires `hello.sdk` to start with `<id>/` (all 7 SDKs pass).
- Manifests: `[build]`/`[run]` take `lock = "<name>"`. The runner holds `.adv/locks/<name>.lock` (std file lock,
  cross-process) for that step, reports "waiting for the `<name>` lock", and can be cancelled while waiting
  (runner test). csharp/fsharp templates now `dotnet build` under `lock = "dotnet"` and run with `--no-build --`, so
  concurrent .NET builds no longer collide in the shared SDK output, and runs are ~3 s faster.
- Manifest validation rejects launcher run commands without `--` (`cargo run`, `dotnet run`, `npm run`, `pnpm run`,
  `cabal run`, `stack run`, `dune exec`, `zig build`). Every shipped template already passes; documented in README and
  the agent brief.

## 2026-11-28 · main (configuration)
- Layered configuration like git: system (`%PROGRAMDATA%\adv`, `/etc/adv`, `/Library/Application Support/adv`;
  `ADV_SYSTEM_CONFIG_DIR`) < user < local (`.adv/config.toml`) < nothing, merged per key (arrays whole). Previously a
  local project ignored the user file entirely. Relative paths resolve against their level's base. Format-preserving
  edits through `toml_edit` (new workspace dependency, `adv_core::tomledit`), validated before writing. `adv init` now
  writes only `solution_roots` (the other keys commented out), so user settings apply inside new projects. Existing
  full local files still shadow everything; `adv config` shows that, and stale keys (e.g. `scaffold_pattern` in this
  repo's file) are reported as unknown.
- CLI: `adv config show|keys|get|set|unset|add-dir|remove-dir|path|init|edit` with `--local/--user/--system`.
  `remove-dir` now also forgets remembered solutions, so the listed "remembered" entries can be removed (it used to fail
  for them), and it works for directories that no longer exist. `-y/-d/-p/-s/-v` are no longer global: only puzzle
  verbs take them (`adv config -y 1` is an error). The contact prompt saves the User-Agent at the user level.
- New `adv solution [--dir PATH] show|keys|get|set|unset|solves add|remove|path|edit` for a solution's `adv.toml`.
- Engine: `Command::ReloadConfig` (also done by `Refresh`), `Command::ForgetSolution`, `Event::NoSolutionsFound`
  (was an `Error`); the project lives in `Shared::project` and `AppCore::project()` returns a clone.
- GUI: ⚙ Config window (per-level Create/Open/Open with…/Show in folder/Terminal, values with origins, solution
  directories add/remove per level, remembered solutions forget), reachable from the first-run screen too; "No
  solutions in this folder" dialog (add as solution directory at a level, or new solution there); `os.rs` desktop
  helpers with tested command builders. TUI: only shows the new event as before.
- Tests isolate the machine's configuration (`ConfigSources::none()` / temp user+system dirs, and
  `ADV_SYSTEM_CONFIG_DIR` in the e2e harness). The scaffold unit tests had been picking up the real user config.

## 2026-11-28 · main (language run: erlang, dart, elixir → T3)
- mise 2026.11.14 installed via Homebrew (macOS arm64); local `commit.gpgsign`/`tag.gpgsign` off (pinentry blocked agent commits).
- Merged lang/dart-A: `sdk/dart` (run/runWith, Invocation, Emitter with UTF-8 bytes, Ctx, Input), template with relative imports, lib/dart, probe, 32-check selftest; Dart 3.14.1 (http:dart); lang-check 13/13 (tier 1). Log: docs/log/lang-dart-A.md.
- Merged lang/erlang-A: `sdk/erlang` (adv, adv_invocation, adv_emit; OTP `json`; raw-byte UTF-8 stdio; `sdk` opt for guests), incremental `build.escript` into `.adv/erlang/lib`, escript template, lib/erlang (`user_lib`), probe; OTP 29.1.3; lang-check 13/13 (tier 1). Log: docs/log/lang-erlang-A.md.
- Merged lang/dart-B: `views.dart` (all 10 view kinds, self-typed builders, disabled handles below v2), lazy declaration, patch coalescing (≤1024 ops/line), tier 2 lite; selftest 43/43, lang-check 16/16. Template gained view hint lines (requested).
- Merged lang/elixir-A: `sdk/elixir` (`Adv` over `:adv` with sdk `elixir/0.1.0`, `Adv.Input`), incremental `build.exs` (runs the host build too), `.exs` template with per-dir `-pa`, lib/elixir; Elixir 1.20.5-otp-29; lang-check 13/13 (tier 1), erlang still 13/13. Optional host request (Elixir-style stack traces via `Exception.format/3`) forwarded to erlang-B.
- Merged lang/erlang-B: 50 ms buffered emitter, lazy view declaration, patch coalescing, `adv_view` + per-kind modules, frame/layout, Elixir-style traces when `Elixir.Exception` is loaded (elixir-A request); tier 2 lite; lang-check 16/16, elixir still 13/13. Template gained view hint lines (requested).
- Merged lang/dart-C: full KIT.md kit in `src/kit/` (geom, grid, parse, colls, search, mathx, viz; iterative searches), Input floats/grid/digitGrid, `conformance.dart` 92/92, template kit cheat-sheet; selftest 72/72, lang-check 16/16, sdk-test ok. Dart at T3.
- Merged lang/elixir-B: `Adv.<kind>` constructors with validated keyword opts, `Adv.View` + per-kind modules delegating to `:adv_<kind>`, value/key normalisation, tier 2 lite via the host; lang-check 16/16. Template gained view hint lines (requested). Host request (encode atom `nil` as null) forwarded to erlang-C.
- Merged lang/erlang-C: immutable kit (adv_kit, adv_grid2d, adv_point, adv_dir, adv_counter, adv_interval(_set), adv_union_find, adv_search with viz), `conformance.escript` 92/92, template kit cheat-sheet, `nil` → null (elixir-B request); lang-check 16/16, sdk-test ok, elixir still 16/16. Erlang at T3.
- Merged lang/elixir-C: `Adv.Kit` facade (`use Adv.Kit`; Grid2D, Point, Dir, Counter, Interval(Set), UnionFind, Search) over the Erlang kit, `conformance.exs` 92/92 through the facade, template kit cheat-sheet; lang-check 16/16, sdk-test ok, erlang still 16/16. Run complete: dart, erlang, elixir all at T3.

## 2026-11-28 · main (SDK ergonomics: Go)
- `docs/sdk-review/RUBRIC.md` (review rubric) and `docs/sdk-review/go.md` (findings + benchmarks + decisions).
- Go SDK: `Parsed` accessors keyed by index or name (`Int/Float/Str/Any(k any)`, `Int2/Int3/Str2/Str3`, `Ints`; `{:d}` → int64; `IntOf` etc. removed), `MustParse`/`MustParseLines`/`ParseSeq`, `Atoi`, `Two`/`Three`, `Sum`/`Product`/`Abs`/`Sign`, iterators (`LinesSeq`, `BlocksSeq`, `WordsSeq`, `IntsSeq`, `Grid.All/Points`, `CombinationsSeq`/`PermutationsSeq`) and `kit/seq` combinators. Go 1.24+ (1.27.4 pinned). go test, lang-check 16/16, sdk-test, e2e 19/19 ok.
