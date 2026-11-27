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
