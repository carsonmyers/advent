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
