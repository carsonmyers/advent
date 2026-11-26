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
