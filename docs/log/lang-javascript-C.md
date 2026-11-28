# lang/javascript-C log

## 2026-11-28 · lang/javascript-C

### What was built
- `sdk/javascript/conformance.js`: the kit conformance runner in plain JavaScript (ESM). It imports
  `../typescript/kit.ts` by relative path, exactly as solutions do, so the kit is tested as JS users
  see it. The adapters are ported from `sdk/typescript/conformance.ts`, with the type annotations
  and `!` assertions dropped, a shared `adjacency` helper, and an own-property check on the adapter
  table (so `fn: "toString"` counts as an unknown adapter rather than a crash). It reads
  `$ADV_SPEC_DIR` (default `sdk/spec/kit`), takes `-v`, and exits 1 on any failure, on an unknown
  adapter, or when there are zero cases.
- `sdk/javascript/package.json`: `"type": "module"`, so `conformance.js` loads as ESM without
  relying on Node's syntax detection.
- `sdk/javascript/lang.toml`: `tier = 3`, `[conformance] cwd = "."`,
  `cmd = ["node", "sdk/javascript/conformance.js"]`.
- `templates/javascript/main.js.tmpl`: the kit import is now real (a named import of the common kit
  exports from `{{sdk_rel}}/sdk/typescript/kit.ts`). The cheat-sheet shows actual kit calls per
  parse hint, plus grid, search and memo examples.
- `sdk/javascript/GUIDE.md`: the module map lists `conformance.js`, `package.json` and the kit's
  contents. There is a new "Kit (tier 3)" section and a testing entry for sdk-test.
- No facade. The host kit is already idiomatic JS (camelCase, classes, options objects,
  generators).

### Commands
- `mise trust --all` (via the full mise.exe path, since mise isn't on PATH): ok.
- `MISE_ENV=javascript mise exec -- node sdk/javascript/conformance.js`: 92 passed, 0 failed.
- `MISE_ENV=javascript mise exec -- cargo xtask sdk-test javascript`: `javascript kit conformance: 92 passed, 0 failed`, `[ ok ] javascript`.
- `MISE_ENV=javascript mise exec -- cargo xtask lang-check javascript`: `16 passed, 0 failed, 0 skipped`.
- Manual: `node main.js --part 1` with stdin `x\ny\nz\n` in `solutions/lang-dev/javascript/a/b/probe` printed `3`.
- First attempt ran `mise` bare in PowerShell and failed (not on PATH). Rerun with the full path.

### Toolchain
- Node 25.9.0 via `mise.javascript.toml` (`core:node`). Nothing new was installed.

### Catalog corrections
- Effort S, as estimated. It was a mechanical port of conformance.ts.
- Gotcha: a `.js` runner under `sdk/javascript/` needs its own `package.json` with `"type": "module"`
  (or it relies on Node's ESM detection).

### Requests for integration
- None.

### Limitations and deviations
- None beyond the host's (see sdk/typescript/GUIDE.md). `hello` still reports the typescript SDK
  name.
