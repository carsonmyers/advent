# adv-core — guide
**Purpose / where it fits:** the language-agnostic core that every front end (`adv` CLI, TUI, `adv-gui`, via
`adv-app`) uses. It finds the project, discovers solutions (`adv.toml`), runs them (build step, process tree,
NDJSON streaming, limits, timeout, kill), judges answers, persists state, picks "what to run next" (cursor), merges
samples, scaffolds new solutions from templates and sniffs input shapes. It depends only on `adv-protocol`
(wire format); providers (`adv-provider`) implement the [`provider`](src/provider.rs) contract defined here.

## Module map
| file | key items |
|---|---|
| [src/ids.rs](src/ids.rs) | `EventId`, `PuzzleId` (`aoc/2025/03`), `PartRef` (`aoc/2025/03#2`), `SolutionId` (contract, wave 0) |
| [src/config.rs](src/config.rs) | Layered configuration (see below). `Project::locate` (a local project via `find`, else the per-user one via `user`/`user_at`), `find` (walk up to `.adv/`) / `open` / `init` (idempotent, writes `.adv/.gitignore` and a minimal local file); `*_with` variants take explicit `ConfigSources` (tests use `ConfigSources::none()`). `ConfigLevel` (`System < User < Local`), `Layer` (path, base, exists, table, unknown keys), `Project::layers`/`layer`/`level_path`/`level_writable`/`default_level`, `origin(key)`, `value(key)`, `resolve_key`, `reload`. Edits (format-preserving, validated, then reloaded): `set_value`, `unset_value`, `create_level_file`, `add_solution_root(dir, level)`, `remove_solution_root(dir, Option<level>)`. `CONFIG_KEYS` (`KeySpec`), `config_key`, `config_template`, `display_value`. `user_dirs` (`ADV_CONFIG_DIR`/`ADV_DATA_DIR`), `system_config_dir` (`ADV_SYSTEM_CONFIG_DIR`), `expand_home`, `default_solution_parent` / `new_solution_parent` (state-aware: the parent used last), `discovery_roots` (solution roots + remembered solutions), `solution_roots_by_level`, `ProjectConfig` (+ `user_default`, `defaults_for`, `new_solution_dir`), path helpers |
| [src/bundle.rs](src/bundle.rs) | the SDKs and templates installed into the per-user data dir: `install_data(src, data, sdk_workspace)` (replaces `sdk/`, the `SDK_CRATES`, `templates/<lang>/`; copies `lib/<lang>/` only when missing), `find_bundle(exe)` (`share/` next to a release binary, symlinks followed), `ensure_installed` (first start of a release download), `is_installed`, `copy_tree`/`replace_tree` (`SKIP` build dirs), `start_menu_shortcut` (Windows), `SDK_WORKSPACE`. Used by `adv setup` and `cargo xtask install` |
| [src/tomledit.rs](src/tomledit.rs) | format-preserving `toml_edit` helpers for dotted keys: `parse_doc`, `get`, `set` (keeps the old value's decor; creates implicit parent tables), `remove` (drops emptied parents), `ValueKind::parse` (raw CLI text → typed value); for parsed tables: `lookup`, `leaf_keys`, `deep_merge` |
| [src/manifest.rs](src/manifest.rs) | `Manifest::load`/`parse`/`validate`/`parts`, `expand` / `expand_with` (`${ADV_ROOT}`, `${ADV_SOLUTION_DIR}`, `${ENV:NAME}`), `path_to_slash`; editing (`adv solution`): `MANIFEST_KEYS`, `manifest_key_kind` (+ `run.env.NAME`/`build.env.NAME`), `edit_manifest` (validates with `parse` before writing), `set_manifest_value`, `unset_manifest_value`, `add_solves` (merges parts into an existing entry), `remove_solves` |
| [src/registry.rs](src/registry.rs) | `Registry::discover` (ignore-crate walk via `find_manifests`), `scan` ("open folder": the dir itself if it is a solution, else every solution below it), `from_manifests`, `candidates`, `owner_of`, `SKIP_DIRS` |
| [src/run.rs](src/run.rs) | `Runner::start` → `RunHandle`, `run_to_end`, `RunEvent`, `RunOutcome`, `RunLimits`, `resolve_program` (PATH + PATHEXT) |
| [src/verdict.rs](src/verdict.rs) | `Expected`, `Verdict`, `judge` |
| [src/state.rs](src/state.rs) | `State::load`/`save` (atomic), `record_submission`, `expected_real`, `set_last_solution`/`last_solution_for`, `remember_solution`/`forget_solution`/`record_scaffold` (`known_solutions`, `last_template`, `last_solution_parent`) |
| [src/cursor.rs](src/cursor.rs) | `resolve` (rules 1–4), `next_part`, `TargetQuery`, `CursorContext`, `Resolution` |
| [src/samples.rs](src/samples.rs) | `Sample` (per-part `expected` map), `SampleSet::{merge, for_part, set_sample, remove_sample, reset, load, save}`, `Merged::index_map`, `input_hash` |
| [src/scaffold.rs](src/scaffold.rs) | `list_templates`, `destination`, `variables`, `scaffold`, `render` |
| [src/shape.rs](src/shape.rs) | `sniff`, `InputShape::describe` / `hint` |
| [src/doc.rs](src/doc.rs), [src/provider.rs](src/provider.rs) | rich-text model and provider trait (contract, implemented elsewhere) |
| [src/util.rs](src/util.rs) | private: `atomic_write`, lexical `absolute`/`normalize`, `relative_to`, case-insensitive `starts_with` on Windows |
| [tests/runner.rs](tests/runner.rs), [tests/bin/fake_solution.rs](tests/bin/fake_solution.rs) | runner integration tests and their helper child binary |

## Data flow & concurrency model
Everything is synchronous and pure except the runner.

- **Configuration levels.** `Project` loads up to three files (`Layer`s, least specific first): system
  (`system_config_dir()/config.toml`), user (`user_dirs().0/config.toml`), and local (`<root>/.adv/config.toml`,
  local projects only). Each is parsed as a `toml::Table`. They are `deep_merge`d over
  `ProjectConfig::defaults_for(kind)` (tables per key, arrays replaced whole), then deserialized; an error names the
  file at fault. `origin(key)` is the most specific layer containing the key (`None` = default). Relative paths
  resolve against their origin's `base`: the project root for local, the per-user data dir for user and system,
  the root for defaults (`resolve_key`). Missing files are empty layers; nothing is written by loading.
- **Editing a level** (`edit_level`, private). Read the file (a missing one starts empty), apply a `toml_edit` change,
  re-merge with the other layers and deserialize (refusing an invalid result), create the directory, `atomic_write`,
  `reload`. A new file gets the header, the values set, then every other `CONFIG_KEYS` entry commented out.
  `add_solution_root` on a level without its own `solution_roots` seeds the list it inherits from the less specific
  levels (the `["solutions"]` default only for the local level), rewriting relative entries from another base as
  absolute ones. Unknown keys are kept, reported in `Layer::unknown_keys`, and removable with `unset_value`.

- **Paths.** Roots and solution dirs are absolute and *lexically* normalised (`std::path::absolute`, no symlink
  resolution, no `\\?\` prefix). `SolutionId` is the manifest dir relative to the root with `/` separators (or the
  absolute `/` path if it lies outside the root). Paths inside expanded strings always use `/`.
- **Discovery.** `discover` walks each solution root with `ignore::WalkBuilder`. It honours `.gitignore` even
  outside a git repo (`require_git(false)`, parents included), skips hidden entries and `target/`, `node_modules/`,
  `.adv/` and `.git/`, then loads the manifests in sorted path order. `from_manifests` puts failed manifests and
  duplicate names in `errors`. A duplicate name on *any* part drops the whole later solution.
- **Runner** ([`Runner::start`](src/run.rs)). One `tokio::spawn`ed task per run, with events sent over an unbounded
  mpsc channel:
  1. `Started`.
  2. Optional build (stdin null; stdout and stderr become `BuildOutput`), then `BuildFinished`.
  3. Spawn: argv = expanded `run.command` + `Invocation::to_args()` (format ndjson); env = `to_env()` +
     `ADV_ROOT`/`ADV_SOLUTION_DIR` + the expanded manifest env; cwd = the solution dir. Then `Spawned`.
  4. Stdin is written and closed by its own task. Two reader tasks split stdout and stderr into lines, using a
     bounded buffer per line, and feed one bounded channel.
  5. The supervisor `select!`s over cancel (explicit, `RunHandle` dropped, or receiver dropped), the deadline, the
     output lines and the exit of the **main** process. When the main process exits, any leftover descendants are
     killed and the pipes are drained within a 2 s grace period. On cancel or timeout the whole tree is killed, then
     reaped and drained.
  6. `Finished(RunOutcome)` is always the last event.

  Every child runs in its own **job object** on Windows (`CREATE_NO_WINDOW`, so it gets a hidden console, plus
  kill-on-job-close) and its own **process group** on Unix. `process-wrap`'s `KillOnDrop` and a `Drop` guard kill
  the tree even if the run task is aborted. `command[0]` is resolved by `resolve_program`: PATH (the manifest env's
  PATH if it sets one) plus PATHEXT on Windows, so `npx` → `npx.cmd`. Rust's std then runs `.cmd`/`.bat` through
  `cmd.exe` with correct escaping.
- **Limits.** Once `max_lines` (stdout + stderr) is exceeded, or one line is longer than `max_line_bytes`, a single
  `Truncated` is emitted and later `Line`/`Stderr` events are dropped. Stdout is still parsed, so the answer still
  resolves.
- **Cursor** (`resolve`) is pure: query → base target (advanced cursor, else `ctx.today`, else latest puzzle with
  solutions) → field-by-field override → solution choice. See the doc comment on `resolve` for the exact
  refinements.

## Extension points
- **New manifest field:** add it to `Manifest` (it uses `deny_unknown_fields`, so old binaries reject new fields)
  and validate it in `Manifest::validate`.
- **New expansion variable:** add a match arm in `manifest::expand_with`.
- **New scaffold placeholder:** add it to `scaffold::variables`, and document it in the `scaffold` module docs and
  in the templates.
- **New shape / hint:** add an `InputShape` variant (contract), a heuristic in `sniff_lines`, and its `describe`
  and `hint` arms. Hints must stay in sync with the kit function names in `sdk/spec/KIT.md`.
- **Runner policy** (grace periods, creation flags): the constants and `spawn_tree` in `src/run.rs`.

## Testing
`cargo test -p adv-core` (offline; it needs no network and no other languages):
- Unit tests (44):
  - manifest parsing, validation errors and expansion; format-preserving manifest edits (`set`/`unset`/`solves`,
    invalid results refused)
  - project find, init (minimal local file) and the configuration levels: per-key precedence across system/user/
    local, origins, per-level path bases, unknown keys, validated edits that keep comments, solution-root add/remove
    (missing dirs, the written form, inherited seeds), `CONFIG_KEYS` covering every `ProjectConfig` field, the
    template round-trip
  - `tomledit` set/remove keeping comments, `ValueKind` parsing, merging
  - discovery on tempfile fixture trees: arbitrary nesting, two solutions for one puzzle, a broken and an invalid
    manifest, ignored `target/`, `node_modules/`, a hidden dir and a `.gitignore`d dir, and a duplicate name
  - `owner_of`
  - verdict bounds
  - state round-trip and history-derived `Expected`
  - every cursor rule, including part 2 → next day, skipping solved parts, and the end of 25- and 12-day sets
  - sample merge rules (hidden, replacing copies, additions), edits and their remaps, old-format conversion and TOML round-trip
  - scaffolding from a fixture template: `.tmpl` rendering in contents and names, binary copy, skipped `target/`,
    `sdk_rel` inside and outside the root, and non-empty destination and bad template errors
  - shape sniffing, including a 1.1 MB input and a 1000×1000 grid under a time bound
  - `resolve_program` and the bounded line splitter
- Integration tests (12, `tests/runner.rs`) spawn the real `fake_solution` helper (a `[[bin]]` of this crate,
  found via `CARGO_BIN_EXE_fake_solution`): answer messages vs plain answers, stdin delivery (larger than a pipe
  buffer), exact args/env/cwd, build streaming, build failure and `skip_build`, non-zero exit, spawn failure, request
  and manifest timeouts, **cancel and handle-drop killing a grandchild** (verified by a heartbeat file that stops
  changing), killing leftover descendants after the main process exits, output limits, and a `.cmd` (Windows) or
  shell (Unix) shim found through the manifest's `PATH`.

## Known limitations / TODO
- The runner tests were run on Windows only. The Unix path (`ProcessGroup`, killpg) is written to process-wrap's
  API, but a descendant that calls `setsid()` escapes the group. Its pipes are then given up after the 2 s grace.
- `owner_of` and the SolutionId computation are lexical. A path given through a symlink, or with a `\\?\` prefix,
  won't match. Normalise watcher paths the same way before calling it.
- `RunOutcome::answer` is resolved for every status that got as far as spawning, including `TimedOut`/`Cancelled`
  (partial output). Callers should check `status` before judging.
- `${ENV:NAME}` for an unset variable expands to an empty string.
- Shape sniffing is heuristic. For example, a block of equal-length words is reported as a char grid.
- The build step has no output-limit events. Its lines are capped silently at `max_lines`.
