# lang/csharp, phase B (views, tier 2 full)

## 2026-11-28 · lang/csharp-B

### What was built
- `sdk/csharp/src/Emitter.cs` (rewritten): view slots, lazy declaration, patch coalescing
  (≤ 1024 ops per line, any other message closes the line), verbosity-2 shadows with
  snapshot-at-frame and decoration patches, `Frame`, `Layout`, `Finish` sends dirty views. 50 ms
  flush and 20 ms progress throttle kept. `SdkName` is now a settable static property (default
  `DefaultSdkName = "csharp/0.1.0"`), requested by the F# guest.
- `sdk/csharp/src/Shadows.cs` (new, internal): `Marks<T>` and one shadow per kind (text, grid,
  array, map, tree, graph, code, memory, series, custom) with typed apply methods, `WriteData` and
  `Decorations(afterSnapshot)`, an exact port of `_emit.py`.
- `sdk/csharp/src/Views.cs` (new): `View`, `View<TSelf>` (`Title`, `Prop`, `ClearHighlight`),
  `GridView`, `ArrayView`, `MapView`, `TreeView`, `GraphView`, `CodeView`, `MemoryView`,
  `SeriesView`, `TextView`, `CustomView`, and `Style` constants. Disabled handles are shared
  static instances; every method returns after one null check.
- `sdk/csharp/src/Layout.cs` (new): `Layout.View/HSplit/VSplit/Row/Column`, `LayoutNode.WithWeights`.
- `sdk/csharp/src/Ctx.cs`: `Viz`, `VizPatches`, `Frame(label?)`, `Frame(Func<string>)`,
  `Layout(root)`, the view constructors, `FindView`.
- `sdk/csharp/src/Json.cs`: `RawJson` (pre-encoded) and `JsonBuilder` (one object straight into a
  buffer), both understood by `Json.Encode`.
- `sdk/csharp/src/Solution.cs`: the `(at file:line)` locator skips frames whose source lies in
  the SDK's own `src` directory (found with `[CallerFilePath]`) and hidden lines (0xFEEFEE), so
  an exception with no user frame gets no location. Requested by the F# guest.
- Probe: tier 2 step (grid `probe`, `Set(1, 0, "@")`, `Frame("f1")`). `lang.toml`: `tier = 2`,
  `t2 = "full"`. Template: three lines of view hints. GUIDE: module map, views, guests, tests,
  limitations.
- `sdk/csharp/tests/selftest.cs`: 34 new checks (72 in total).

### Commands and outcomes
- `MISE_ENV=csharp mise exec -- dotnet build sdk/csharp/Adv.csproj`: 0 warnings, 0 errors on
  the first try.
- `dotnet run sdk/csharp/tests/selftest.cs`: first a compile error (CS0136, a duplicated local
  name `c1` in the test), fixed; then `68 passed, 0 failed`; after the coordinator's two
  additions `72 passed, 0 failed`.
- `MISE_ENV=csharp mise exec -- cargo xtask lang-check csharp`: `16 passed, 0 failed, 0 skipped`
  (all three grid view cases included).
- By hand in `solutions/lang-dev/csharp/a/b/probe`: verbosity 2 ndjson shows view, initial
  snapshot, the snapshot after `Set`, and the frame; `FAIL` gives `... probe failure (at
  main.cs:15)`; plain mode at verbosity 3 prints only logs on stderr and `1`.
- An accidental `python - <<EOF` with an empty heredoc started an interactive REPL in the
  background; stopped it. No effect on the repo.

### Catalog corrections
- Effort for phase B: S-M (catalog M). The Python shadows port almost line for line; the typed
  API design took most of the time.
- Apply ops to typed shadow methods directly instead of building op dictionaries: JSON is built
  only at verbosity 3, so verbosity 2 stays cheap.
- `System.Collections.Generic.OrderedDictionary<K,V>` (.NET 9+) gives Python dict ordering and
  implements non-generic `IDictionary`, so the encoder handles it.
- Name clash: don't call a builder `JsonObject` (it collides with `System.Text.Json.Nodes.JsonObject`).
- `#line hidden` is a handy way to test "no user frame" for the error locator.

### Requests for integration
- None.

### Known limitations
- Shadows keep view values by reference (as in Python): a mutated object shows its latest state.
- Grid cells are split per rune, not per grapheme cluster.
- `Emitter.SdkName` is process-wide static state.
