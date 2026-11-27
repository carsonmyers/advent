# adv-viz-custom — guide

**Purpose / where it fits:** this crate holds the custom view kinds, meaning bespoke visualizations
for structures the nine primitives (`grid`, `code`, `memory`, …) don't cover well. Each kind is
three things:
- a state that implements `adv_viz::ViewState`;
- a `TuiRenderer` (feature `tui`);
- an `EguiRenderer` (feature `egui`).

Front ends register them after the built-ins:

```rust
let mut kinds = adv_viz::KindRegistry::builtin();
adv_viz_custom::register_kinds(&mut kinds);          // state factories (always available)
let mut tui = adv_viz_tui::TuiRegistry::builtin();
adv_viz_custom::register_tui(&mut tui);              // feature "tui"
let mut gui = adv_viz_egui::EguiRegistry::builtin();
adv_viz_custom::register_egui(&mut gui);             // feature "egui"
```

A solution emits a custom kind with `ctx.custom("<kind>", id, props)`, then sends `snapshot` and
`op` calls. To the protocol, the SDK and the timeline the data is opaque JSON. Only this crate
gives it meaning. When a front end hasn't registered the kind, the view still shows, as a JSON tree.

The first kind is **`asm`**: a listing of an assembly program that may modify itself, such as one
where `tgl` toggles other instructions. It shows the pc, the registers, a per-line execution
heatmap, jump arrows, the modified lines with their original text, and the output. This guide
walks through it as **the tutorial for writing a custom kind end to end**.

## Module map
| file | key items |
|---|---|
| [src/lib.rs](src/lib.rs) | `KINDS`, `register_kinds` ([:21](src/lib.rs:21)), `register_tui` ([:27](src/lib.rs:27)), `register_egui` ([:33](src/lib.rs:33)) |
| [src/asm/mod.rs](src/asm/mod.rs) | re-exports; `ASM_KIND` (the `FnKind` factory) ([:26](src/asm/mod.rs:26)), `MODIFIED_STYLE`, `HEAT_STYLES` |
| [src/asm/protocol.rs](src/asm/protocol.rs) | wire shapes: `KIND`, `DEFAULT_JUMP_OPS`, `AsmProps` ([:20](src/asm/protocol.rs:20)), `ProgramLine` ([:50](src/asm/protocol.rs:50)), `AsmSnapshot` ([:66](src/asm/protocol.rs:66)), `AsmOp` ([:90](src/asm/protocol.rs:90)); `parse_text`, `parse_int_arg`, `arg_text` |
| [src/asm/state.rs](src/asm/state.rs) | `AsmState` ([:84](src/asm/state.rs:84)), `AsmLine` ([:15](src/asm/state.rs:15)), `Register` ([:75](src/asm/state.rs:75)); `apply_op` ([:285](src/asm/state.rs:285)), `impl ViewState` ([:365](src/asm/state.rs:365)), `jump_target` ([:209](src/asm/state.rs:209)), `hotness` ([:170](src/asm/state.rs:170)) |
| [src/asm/tui.rs](src/asm/tui.rs) | `AsmTui` ([:45](src/asm/tui.rs:45)), `heat_level`, `HEAT_CHARS`, `THREE_COLUMN_MIN_WIDTH`; `render_listing` ([:114](src/asm/tui.rs:114)), `draw_arrow` ([:198](src/asm/tui.rs:198)) |
| [src/asm/egui.rs](src/asm/egui.rs) | `AsmEgui` ([:70](src/asm/egui.rs:70)), `tooltip_text` ([:27](src/asm/egui.rs:27)), `heat_color`; `listing` ([:107](src/asm/egui.rs:107)), `draw_curve` ([:249](src/asm/egui.rs:249)), `overview_bar` ([:259](src/asm/egui.rs:259)), `side_panel` |
| [tests/asm_state.rs](tests/asm_state.rs) | every op and its errors, snapshots, register order, heat, jump detection, typed round trips |
| [tests/asm_tui.rs](tests/asm_tui.rs) | buffer tests: pc marker, modified style, register highlight, heat gutter, arrows, auto-scroll, narrow layout |
| [tests/asm_egui.rs](tests/asm_egui.rs) | headless egui: text, curves, tooltip (pure and hovered), degenerate states, big-program scroll |
| [tests/example_fixture.rs](tests/example_fixture.rs) | the example solution's recorded output → `Timeline` → TUI; v2 vs v3 agreement; manifest validity |
| [../../examples/vm-toggle](../../examples/vm-toggle/README.md) | the emitting side: a Rust SDK solution |

---

## Tutorial: a custom kind end to end

### Step 1 — Design the protocol shapes
A kind owns three JSON shapes:
- the **props** in `view.props`, which are fixed for the view's lifetime (re-declaring the view resets it);
- the **snapshot** `data`, which is the full state;
- the **patch ops**, each an object with an `"op"` tag.

Design them for the *emitter*:
- Ops should be small and incremental, since a hot loop sends one per step.
- The snapshot should be easy to build from the solution's own data.
- Everything optional should default sensibly.

Write them down as serde types ([protocol.rs](src/asm/protocol.rs)). The state deserializes
them, and a Rust emitter can serialize them too.

> Gotcha: patch ops are internally tagged by `"op"`, so no op may have a *field* named `op`.
> `asm`'s `edit` therefore calls the new opcode `"opcode"`.

#### `asm` reference
**Props** (all optional; unknown keys are ignored):

| key | default | meaning |
|---|---|---|
| `registers` | `[]` | Display order. Registers not listed follow in first-seen order. |
| `radix` | `10` | 2, 8, 10 or 16, for register values and integer output. Any other value fails `init`. |
| `arrows` | `true` | Draw jump arrows. |
| `jump_ops` | `["jmp","jnz","jz","jgz","jie","jio","cpy"]` | Ops (case-insensitive) whose integer **last** argument is a jump operand. `cpy` is included so that a `jnz` turned into `cpy` by a toggle keeps its arrow. |
| `absolute_jumps` | `false` | Unsigned operands are absolute line numbers. Signed ones (`+3`, `-2`) are always relative. |

**Snapshot** (only `program` is required):
```json
{ "program": ["cpy 2 a", {"op": "jnz", "args": ["a", -1]}, {"op": "inc", "args": ["a"], "original": "dec a"}],
  "pc": 0, "registers": {"a": 0, "b": 0}, "output": [], "step": 0, "halted": false, "counts": [0, 0, 0] }
```
- `program` items are either text lines or `{op, args}` objects.
  - For a text line, the op is the first word. Arguments are split on whitespace or commas, so `jio a, +2` works, and anything after `;` is a comment.
  - For an object, `args` may mix strings and numbers, and its text is `op args…` joined by spaces.
  - `original` sets the line's original text, so a re-snapshot can keep showing a modification.
- `pc` may be outside the program, for example after halting.
- `counts` carries the heatmap across a re-snapshot and is padded or cut to the program length.
- A snapshot resets marks, change flags and the just-edited line. Props are kept. A bad snapshot changes nothing.

**Ops**:

| op | fields | effect |
|---|---|---|
| `step` | `pc`, `regs?` `{name: int}` (changed only), `executed?` | One instruction ran. It bumps the execution count of `executed`, or of the *previous* pc by default; a line outside the program counts nothing. It then clears the last step's change flags and the just-edited line, sets `regs` (flagging them changed), moves to `pc` (the next line to run) and increments the step counter. |
| `set_reg` | `name`, `value` | Sets a register outside a step and flags it changed. An empty name is an error. |
| `edit` | `line`, then `text` **or** `opcode` and/or `args` | Self-modification. `text` is re-parsed. `opcode` alone replaces only the first word, keeping the line's formatting. `args` rebuilds the text. The line keeps its original text and *is modified while its text differs from the original*, so toggling twice un-modifies it. It becomes the "just edited" line. Errors: line out of range, none of the fields, `text` together with `opcode`/`args`, or an empty `opcode`. |
| `out` | `value` | Appends to the output. Integers are shown in `radix`. |
| `halt` | `reason?` | Sets `halted`. |
| `mark` | `line`, `style` (`null` clears) | Sticky line style from the shared style table. A line out of range is an error. |

**Emission order per instruction:** `step` first, then that step's effects (`edit`, `out`,
`mark`, `halt`), then `frame`. The renderers rely on this: `step` clears the per-step flags, and
the effects set them again.

### Step 2 — The state (`ViewState`)
[state.rs](src/asm/state.rs) follows the rules from `crates/adv-viz/GUIDE.md`:
1. **Parse before mutating.** `apply_snapshot` deserializes the whole `AsmSnapshot` first, so a bad one leaves `self` untouched.
2. **Each op is independent.** `apply_patch` deserializes and applies op by op. A bad op changes nothing, the ops after it still apply, and the first error comes back as `BadData { kind: "asm", message: "op #i: …" }`. `apply_op` checks before it writes, so a failed edit leaves the line as it was.
3. **Deserialize from `&Value`** with `AsmOp::deserialize(raw)`, which avoids cloning the JSON.
4. **Precompute for renderers.** Renderers run every frame and must not parse anything. `AsmState` therefore keeps ready answers:
   - `lines()`, which are `AsmLine`s: `text`, `original`, `is_modified`, `edits`, `op`, `args`, `mark`;
   - `pc()` and `pc_line()`;
   - `registers()`, which is `Register { name, value, changed }` in display order;
   - `counts()`, `exec_count`, `max_count`, and `hotness(line)`, which is log-scaled to `0..=1`;
   - `jump_target(line)` and `jump_targets()`;
   - `output()`, `output_text()`, `steps()`, `halted()`, `halt_reason()`, `last_edit()`, `modified_count()`;
   - `format_value(v)`, which formats in the view's radix.
5. **`approx_bytes`** is a real estimate, because the timeline's memory cap depends on it.
6. **`to_json()`** gives a deterministic dump, used by tests (for example, v2 and v3 recordings must agree).
7. The state must be `Clone + Debug + Send + Sync`, because the timeline clones it into keyframes.

**Jump detection** (`jump_target`): the op must be in `jump_ops` and its last argument must parse
as an integer, with a leading `+` allowed. A signed operand, or any operand when `absolute_jumps`
is off, is relative (`line + v`). Otherwise the operand is the absolute line `v`. Register operands
(`jnz a c`) give no static target. The target may lie outside the program, and renderers show
that case specially.

**The factory.** `ASM_KIND` is `FnKind::new("asm", |props| Ok(Box::new(AsmState::new(props)?)))`.
`AsmState::new` validates the props, so a bad radix fails `init`, and the view is declared with
`state: None` and the JSON fallback.

### Step 3 — The TUI renderer
[tui.rs](src/asm/tui.rs), `AsmTui`, downcasts with
`state.as_any().downcast_ref::<AsmState>()`. When the downcast fails it shows a notice rather than
panicking. It draws only into `area`, using the `adv_viz_tui::util` helpers: `draw_str`,
`draw_spans` (clipped, with a horizontal skip), `fill_style`, `clamp_scroll`, `digits`, `dim` and
`notice`. Colors come from the shared `style_color` and `highlight_style`.

Layout, when at least `THREE_COLUMN_MIN_WIDTH` (48) columns wide: `listing │ registers │ status`.
- **Listing:** each row is laid out as `[heat][▶][arrow gutter ×2][line no] [~ ]text`.
  - The heat column is `HEAT_CHARS[heat_level]`, ` ░▒▓█`, colored by `HEAT_STYLES`.
  - A modified line is drawn as `~ new  (was: old)` in `MODIFIED_STYLE` (`#c678dd`) italic, with the `(was: …)` part dim. The just-edited line is also underlined.
  - A `mark` fills the row's background.
  - The pc line has the `▶` in the `current` color, and its text is bold.
- **Arrow:** drawn only from the pc line to its target: `┌─` … `│` … `└►` (mirrored for upward jumps), `│↓`/`│↑` where the arrow leaves the window, `↻` for a self-jump, and `↯` when the target is outside the program.
- **Auto-scroll** reuses `adv_viz_tui::kinds::follow_offset` and the `ctx.auto_scroll` convention, exactly like the built-in `code` renderer. The view follows the pc until the user scrolls, and `auto_scroll = None` resumes following. `scroll.0` scrolls the text horizontally.
- **Registers:** `name value` rows. A value changed in the last step gets `highlight_style("current")` and bold.
- **Status:** `step N`, `pc N`, `running` or `HALTED` (+ reason), `edits N`, then `out (n)` and the values, newest last, with `…` when older ones are elided.

When the area is narrower, the listing takes all but two rows, which show `a=1 b=7 …` and
`step N pc N out … HALTED`.

### Step 4 — The egui renderer
[egui.rs](src/asm/egui.rs), `AsmEgui`, shows the same information with more room:
- **Listing:** a `ScrollArea::show_rows` of painter rows: a hotness strip (`heat_color`, blended over the background), a gutter for the arrows, `▶` and the line number, then the text. Modified lines are drawn as in the TUI.
- **Jump arrows** are `CubicBezierShape` curves in the gutter, with triangular arrowheads.
  - The pc's arrow is drawn bold in `current`. Every other static jump is drawn faintly, up to `MAX_STATIC_ARROWS_LINES` program lines.
  - Row positions come from the first allocated row of the visible range, so arrows to off-screen rows are clipped, not lost.
- **Tooltips:** hovering a row shows [`tooltip_text`](src/asm/egui.rs:27): the line and its text, the execution count, the original text with the edit count, the jump target (flagged when outside the program) and the mark.
- **Overview bar:** a thin hotness color bar for the whole program, with the pc as a tick and a hover read-out. It is bucketed by pixel when there are more lines than pixels.
- **Side panel:** a register `Grid` where changed values have a `current` background, the status, and the output in a bottom-sticking scroll area.
- **Follow pc:** like the built-in `code` renderer, using `adv_viz_egui::simple::scroll_into_view` and a small struct in egui temp memory. All ids are salted with `ctx.id_salt`.

### Step 5 — Registration
In [lib.rs](src/lib.rs), each `register_*` adds the kind's piece. The kind name
(`ViewKind::name`, `TuiRenderer::kind`, `EguiRenderer::kind`) must be the same string in all
three. Renderer features are optional, so a headless consumer can depend on the crate with
`default-features = false` (the workspace does) and get only the state.

### Step 6 — Emitting from a solution
[examples/vm-toggle/src/main.rs](../../examples/vm-toggle/src/main.rs):
```rust
let view = ctx.custom("asm", "vm", json!({"registers": ["a","b","c","d"], "radix": 10, "arrows": true}))
    .title("toggle VM");
if view.enabled() {                                   // false below verbosity 2 → skip the work
    view.snapshot(json!({"program": program, "pc": 0, "registers": {"a":0,"b":0,"c":0,"d":0}}));
    ctx.frame("start");
}
// per instruction:
view.op(json!({"op": "step", "pc": vm.pc, "regs": changed}));
if let Some(line) = fx.edit { view.op(json!({"op": "edit", "line": line, "opcode": new_op})); }
if let Some(v) = fx.out    { view.op(json!({"op": "out", "value": v})); }
ctx.frame_with(|| format!("step {}", vm.steps));
// at the end:
view.op(json!({"op": "halt", "reason": "pc left the program"}));
```
How the SDK sends a custom view:
- At **verbosity 3** each op goes out as it happens, and consecutive ops are coalesced into one `patch` line.
- At **verbosity 2** the SDK can't mirror opaque ops, so it queues them and sends them as one patch at the next `frame`. The resulting timeline is identical, which `tests/example_fixture.rs` checks.

A Rust emitter may also build ops with the typed `adv_viz_custom::asm::AsmOp` and
`serde_json::to_value`. Other SDKs just write the JSON.

### Checklist for a new kind
1. Add `src/<kind>/protocol.rs` with the serde shapes, and document them here.
2. Add `src/<kind>/state.rs`, implementing `ViewState` with its accessors.
3. Add `src/<kind>/tui.rs` and `src/<kind>/egui.rs`, behind the features.
4. Add the kind to `KINDS` and to each `register_*`.
5. Add tests: state ops and errors, a TUI `Buffer` render, an egui headless render, and a recorded fixture through `Timeline`.
6. Add an example under `examples/`.

## Data flow & concurrency model
```
solution ──ctx.custom/op/frame──▶ NDJSON ──parse_line──▶ Timeline::push
   └─ Scene::apply → KindRegistry["asm"].init(props) → AsmState::apply_snapshot / apply_patch
front end ── Scene (live or scene_at(i)) ──▶ TuiRegistry/EguiRegistry["asm"] → AsmTui / AsmEgui
```
`AsmState` is plain data, cloned into timeline keyframes and replayed from the patch log when
scrubbing. Renderers are stateless unit structs (`Send + Sync`). Per-view UI state lives in the
caller's `TuiCtx`/`EguiCtx` and in egui temp memory, keyed by `id_salt`.

## Extension points
- **A new custom kind:** follow the checklist above.
- **Language-specific jump rules:** set `jump_ops` and `absolute_jumps` in the props. For something richer, such as register-indirect targets or conditional-taken hints, add an op (for example `step { …, jumped: true }`) and an accessor. Don't make the renderer guess.
- **Styles:** marks take any shared style name or `#rrggbb`. `MODIFIED_STYLE` and `HEAT_STYLES` are constants in [src/asm/mod.rs](src/asm/mod.rs).

## Testing
- `cargo test -p adv-viz-custom` runs 22 tests: `asm_state` 10, `asm_tui` 5, `asm_egui` 3 and `example_fixture` 4. With `--no-default-features`, the state and fixture tests still run.
- Lint: `cargo clippy -p adv-viz-custom --all-targets --all-features` is clean, and so is `--no-default-features`.
- **Fixtures:** `tests/fixtures/vm-toggle.v{2,3}.ndjson` are the exact stdout of the example on `sample.txt`, part 1. Regenerate them from `examples/vm-toggle` with:
  ```
  cargo run --release --quiet -- --year 2015 --day 25 --part 1 --format ndjson --verbosity 3 < sample.txt > ../../crates/adv-viz-custom/tests/fixtures/vm-toggle.v3.ndjson
  ```
  Use `--verbosity 2` for the v2 file. Every line must parse with `adv_protocol::parse_line`, and the test asserts it.

## Known limitations / TODO
- Jump detection is static and heuristic. Register operands (`jnz a c`) get no arrow, and a conditional jump's arrow is drawn whether or not it will be taken.
- Because `cpy` is in the default `jump_ops`, a valid `cpy 5 3`-style line in a language where `cpy` never jumps would get an arrow. Override `jump_ops` in that case.
- The TUI draws only the pc's arrow. The egui view draws every static arrow faintly, up to 5000 lines.
- Register values are `i64`. Wider values would need a string form.
- The egui listing measures its width from the first 5000 lines.
- The example uses `aoc/2015/25` as a placeholder id, so it shows up in that puzzle's solution list.

## Note for egui renderers: layouts inside scroll areas
A `ScrollArea` inherits its parent's layout. The `asm` listing is placed in a left-to-right layout, so its rows used
to be laid out horizontally: every row after the first was off-screen, and only line 0 was visible in the real app.
Rows are now wrapped in `ui.with_layout(Layout::top_down(..))`. Do the same in custom renderers. The test
`listing_rows_stack_vertically` checks row positions, not just that the text exists.
