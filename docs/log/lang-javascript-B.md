# lang/javascript, phase B (views, T2 full)

## 2026-11-28 · lang/javascript-B

### What was built
- `sdk/javascript/probe/main.js.tmpl`: added PROBE.md part 1 step 6 (grid `probe`, title `Probe`,
  rows `["#..", "..#"]`, `set(1, 0, "@")`, `ctx.frame("f1")`), using the host API directly.
- `sdk/javascript/lang.toml`: `tier = 2`, `t2 = "full"`.
- `sdk/javascript/GUIDE.md`: new "Views" section (JS usage example, options as plain objects,
  inert handles below v2, `ctx.viz` guard, kit `show`/`viz`); module map updated.
- `templates/javascript/main.js.tmpl`: one extra visualization-hint line showing hand-made views
  (`ctx.grid(...).set(x, y, "@")`, `ctx.map`, `ctx.array`).
- No SDK code: the TypeScript host's view layer (shadows, coalescing, 50 ms flush, throttle) is
  used unchanged from JS, so `full` is inherited from the host.

### Commands
- `mise trust --all`; `MISE_ENV=javascript mise install` → node 25.9.0 already installed.
- `MISE_ENV=javascript mise exec -- cargo xtask lang-check javascript` →
  `javascript: 16 passed, 0 failed, 0 skipped (above tier 2)` (run before and after the template
  edit; the three grid cases pass).
- Hand check of the GUIDE example in `solutions/lang-dev/javascript/a/b/views/` with
  `node main.js --part 1 --verbosity 2 --format ndjson`: view/snapshot/layout/snapshot-per-frame/
  frame as expected; at verbosity 1 no view lines and `ctx.viz` is false.

### Toolchain
- Node 25.9.0 via mise `core:node` (`mise.javascript.toml`, unchanged from phase A).

### Catalog corrections
- Effort: S (trivial, as phase A predicted); catalog listed none for B. Guest-of-TS view work is a
  probe step plus metadata.

### Requests for integration
- None.

### Limitations
- Same as phase A: `hello` reports `"sdk": "typescript/0.1"`.
