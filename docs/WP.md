# Work-package rules (read before starting any WP)

You are implementing one **work package (WP)** of the adv workspace in an isolated git worktree.
Several WPs run in parallel, so these rules exist to keep them from colliding.

1. **Path ownership.** Only create or modify files under the paths your WP owns, which are listed in
   your brief and in `docs/PLAN.md`, plus your own log file `docs/log/<wp-id>.md`.
   - Do **not** edit the root `Cargo.toml`, `Cargo.lock` (it is regenerated at merge), `.gitignore`, `.cargo/`, `docs/PLAN.md`, `docs/LOG.md`, or other crates.
   - If you need a change outside your paths, such as a new workspace dependency, a contract tweak, or a bug in another crate, **do not make it**. List it under "Requests for integration" in your final report and log, and work around it locally if you can. For example, a crate-local dependency with an explicit version in *your* crate's `Cargo.toml` is fine.
2. **Contracts.** The public types, traits and signatures created in wave 0 are the contract.
   - Implement the `todo!()` bodies.
   - You may **add** public items. Do not change or remove existing public signatures unless that is unavoidable; if it is, explain why in the report.
   - Read the doc comments: they are the spec.
3. **Quality bar.**
   - `cargo build -p <crate>` and `cargo test -p <crate>` pass, and `cargo clippy -p <crate> --all-targets` produces no warnings.
   - Non-Rust SDKs pass their language's tests plus `cargo xtask sdk-test <lang>`.
   - Write focused unit tests for the behavior in the doc comments. Do not use the network in tests; use `httpmock` and fixtures.
   - Windows is the primary development platform (paths, process groups, CRLF). Code must also be correct on Linux and macOS.
4. **Docs you must write.**
   - A `GUIDE.md` at the root of the package you own, following the template below.
   - `docs/log/<wp-id>.md`: an append-only action log with dated entries (`## 2026-11-27 · wp/<id>`) listing what you created, decisions and why, commands run and their outcomes (including failures), deviations, and requests.
5. **Commit.**
   - Make a single commit on your branch when done: `wp/<id>: <summary>`, ending with the line `Co-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>`.
   - Commit signing is disabled in repo config.
   - Do not merge, push or tag.
6. **Final report**, returned to the integrator: what was implemented (public API summary), test results, any deviations from the contract, requests for integration, and known limitations.

## GUIDE.md template
```markdown
# <package> — guide
**Purpose / where it fits:** …
## Module map
| file | key items |
## Data flow & concurrency model
## Extension points
(how to add a view kind / kit fn / provider / verb … as relevant)
## Testing
(commands; what is covered; fixtures)
## Known limitations / TODO
```
Link code as `path:line` or relative markdown links.

## Useful facts
- Toolchain: rustc 1.99 (edition 2024), go 1.22 (so no range-over-func), python 3.14, node 25 (strips TS types natively), git 2.45, Windows 11.
- Rust solutions build with a shared target dir: `CARGO_TARGET_DIR = "${ADV_ROOT}/.adv/target"` in the manifest's `[build].env`/`[run].env`. The binary is then at `${ADV_ROOT}/.adv/target/release/<crate-name>[.exe]`. Templates should use `cargo run --release --quiet --` or reference that path.
- Protocol: `crates/adv-protocol/GUIDE.md`. Kit: `sdk/spec/KIT.md` and `sdk/spec/GUIDE.md`.
