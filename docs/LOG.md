# adv — action log

Append-only, chronological. Format: `## <date> · <actor>` then bullets. Actor is `main` (integration) or `wp/<id>`.
Work-package agents write to `docs/log/<wp-id>.md`; entries are folded in here at merge time.

## 2026-11-27 · main
- Plan approved (see `docs/PLAN.md`). Planning decisions captured there: arbitrary folder layout with `adv.toml`
  manifests, single `adv` binary (TUI without verb, CLI with verb), composable views + Rust custom renderers,
  `kit` utility libraries per SDK, Go in wave 1 and Python/TS in wave 4, parallel WPs in git worktrees.
- Toolchain observed: rustc/cargo 1.99.1, go 1.22.0, python 3.14.0, node 25.0.0, git 2.45.1 (Windows 11).
- Copied plan to `docs/PLAN.md`; created this log.
