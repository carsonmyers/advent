# lang/javascript, phase A

## 2026-11-28 · lang/javascript-A

### What was built
- `mise.javascript.toml`: `node = "25.9.0"` (core:node).
- `templates/javascript/`: `adv.toml.tmpl` (`run = ["node", "main.js"]`, no build), `main.js.tmpl`
  (ESM, imports `{{sdk_rel}}/sdk/typescript/adv.ts`, cheat-sheet, part1 counts lines, part2
  `todo()`), `package.json.tmpl` (`"type": "module"`), `jsconfig.json.tmpl` (editor-only).
- `lib/javascript/`: `user.js` (`sum`), `package.json` (`"type": "module"`).
- `sdk/javascript/`: `lang.toml` (tier 1, host typescript), `GUIDE.md`, `probe/main.js.tmpl`.
- No SDK code: the host SDK is used directly. Node strips types from the imported `.ts` files.

### Commands and outcomes
- `mise trust --all`; `MISE_ENV=javascript mise install`: installed node 25.9.0 (5.6 s).
- `MISE_ENV=javascript mise exec -- cargo xtask lang-check javascript`:
  `13 passed, 0 failed, 3 skipped (above tier 1)`.
- Manual run in `solutions/lang-dev/javascript/a/b/probe` (probe main): `node main.js --part 1 < input.txt`
  with CRLF input printed `2`, exit 0; part 2 at verbosity 1 printed the escape string (stderr log
  plus answer); ndjson verbosity 1 gave hello/log/value/log/answer.
- Rendered template stub by hand: part 1 on `x\ny\nz\n` answered `3`; part 2 printed
  `error: part 2 is not implemented yet (... stub.js:41:10)`, exit 3. (First attempt used a wrong
  `sdk_rel` depth and failed with ERR_MODULE_NOT_FOUND; my mistake, not a template bug.)

### Catalog corrections
- Effort S, as estimated. Importing `.ts` from a `.js` ESM file just works on Node ≥ 23.6.
- Gotcha: the solution needs `"type": "module"` (package.json) or a `.mjs` main; without it the
  `import` statement fails.
- Phase B should be near-trivial: the host has full T2; just add the grid step to the probe.

### Requests for integration
- Host: add an optional `sdk` name to the TypeScript `RunOptions` (or a `run` variant) so guests
  can send `"sdk": "javascript/0.1.0"` in `hello`. Currently it says `typescript/0.1`.

### Known limitations
- `hello` sdk name as above. Host limitations apply (stack depth, number precision).
