# lang/dart, phase B

## 2026-11-28 · lang/dart-B

### What was built (T2 lite)
- `sdk/dart/src/emit.dart`: `Emitter` gains view slots (`Slot`: id, kind, title, props, last
  explicit snapshot), lazy declaration (`view` + first `snapshot` before the next output), patch
  coalescing (one `patch` line per run of ops on one view, at most `maxOpsPerLine` = 1024),
  `declare`/`setMeta`/`op`/`opJson`/`replace`/`slot`, `patchesOn` (= `viewsOn`: lite), and
  `finish` declares pending views. `flush()` now closes the open patch line first.
- `sdk/dart/src/views.dart` (new): `View<V extends View<V>>` (self-typed builders: `title`,
  `prop`, `clearHighlight`) and `GridView`, `ArrayView`, `MapView`, `TreeView`, `GraphView`,
  `CodeView`, `MemoryView`, `SeriesView`, `TextView`, `CustomView` with one camelCase method per
  op of the protocol, plus `snapshot`. Points are `(x, y)` records, `[x, y]` lists or `Point`s.
  Disabled handles (null slot) below verbosity 2.
- `sdk/dart/src/ctx.dart`: view constructors (`grid`, `array`, `map`, `tree`, `graph`, `code`,
  `memory`, `series`, `text`, `custom`; data positional, `title:` named), `findView`,
  `vizPatches`.
- `sdk/dart/probe/main.dart.tmpl`: tier 2 step (grid `probe`, set (1,0) to `@`, `frame('f1')`).
- `sdk/dart/test/sdk_test.dart`: exact wire lines for every view kind, coalescing at 1024,
  lazy/re-declaration, explicit snapshot (rows vs cells, padding), disabled handles at v1 and in
  plain format, layout.
- `sdk/dart/lang.toml`: `tier = 2`, `t2 = "lite"`. `sdk/dart/GUIDE.md`: Views section (API,
  lite semantics), module map, limitations.

### Commands and outcomes
- The worktree was created from `e3b4e4f`, before phase A was merged; `git merge --ff-only main`
  brought in `d5b1ef1` (phase A integration). Clean fast-forward.
- `MISE_ENV=dart mise exec -- dart analyze sdk/dart lib/dart`: no issues (after
  `dart format -l 100 sdk/dart lib/dart`).
- `MISE_ENV=dart mise exec -- dart sdk/dart/test/sdk_test.dart`: first run crashed in the test
  itself (`check` got a lazy `MappedListIterable`, which `jsonEncode` can't encode; added
  `.toList()`), then `43/43 checks passed`.
- `MISE_ENV=dart mise exec -- cargo xtask lang-check dart`: `16 passed, 0 failed, 0 skipped`
  (including the three grid view cases and the template stub).
- Manual: `dart main.dart --part 1 --verbosity 2 --format ndjson < input.txt` in
  `solutions/lang-dev/dart/a/b/probe` shows view, snapshot, one patch, frame, answer; plain mode
  prints only `2` (logs on stderr).
- Bench (`solutions/lang-dev/dart/bench.dart`, 100x100 grid, 1M `set` + a frame every 10k):
  974 ms at verbosity 2 (1001 patch lines), 2 ms at verbosity 1 (disabled handle).

### Toolchain
- Dart 3.14.1 (mise `http:dart`, from phase A); nothing new installed.

### Catalog corrections
- Effort for phase B: S (catalog: M). Dart 3 patterns/records made the shape normalizers short.
- Gotcha: Dart can't mix optional positional and named parameters, so view constructors take the
  initial data as a required positional argument and `title:` as a named one.
- Gotcha: self-typed builders need `View<V extends View<V>>` (or cascades `..`).

### Requests for integration
- `templates/dart/main.dart.tmpl` (phase A path, outside phase B's paths) has no visualization
  hints yet. Suggested line for its header comment:
  `// Views (verbosity >= 2, free otherwise): final g = ctx.grid('map', inp.lines(), title: 'Map');`
  `//   g.set(x, y, '#'); g.highlight([(x, y)], 'current'); ctx.frame('step');`

### Known limitations / deviations
- T2 lite: verbosity 2 sends every patch; a title/prop change after a view was written
  re-declares it with its last explicit snapshot (ops since are lost). Documented in GUIDE.md.
