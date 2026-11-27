# adv-viz-tui — guide

**Purpose / where it fits:** this crate holds the ratatui 0.30 renderers for `adv-viz` views. The TUI
(`adv-tui`) keeps a `Scene`, from `Timeline::live()` or `scene_at(i)`, plus a `BTreeMap<String, TuiCtx>`
of per-view scroll and focus state. Each frame it calls
[`TuiRegistry::render_scene`](src/lib.rs:116). Every built-in kind has a [`TuiRenderer`](src/lib.rs:48)
that downcasts `&dyn ViewState` to the `adv_viz::primitives` state struct and draws it straight into the
`Buffer`. A kind with no renderer falls back to pretty JSON. `adv-viz-custom` registers extra renderers
through `TuiRegistry::register`.

## Module map
| file | key items |
|---|---|
| [src/lib.rs](src/lib.rs) | `TuiCtx` ([:34](src/lib.rs:34)), `TuiRenderer`, `TuiRegistry::{builtin, register, get, render_view, render_scene}`, `render_fallback` ([:135](src/lib.rs:135)) |
| [src/style.rs](src/style.rs) | `style_color` ([:53](src/style.rs:53)), `NAMED_STYLES`, `HASH_PALETTE`, `fnv1a32`, `contrast_fg`, `highlight_style`, `FOCUS_COLOR` |
| [src/scene.rs](src/scene.rs) | `split_area` ([:22](src/scene.rs:22)) (weighted split); recursive layout rendering, placeholders |
| [src/widgets.rs](src/widgets.rs) | `TimelineBar` ([:27](src/widgets.rs:27)), `ValuesBar` ([:89](src/widgets.rs:89)) |
| [src/util.rs](src/util.rs) | public drawing helpers: `draw_spans` (clipped, with horizontal skip), `draw_str`, `wrap`, `truncate`, `clamp_scroll`, `render_json`, `notice`, `dim`, `digits`, `str_width` |
| [src/kinds/](src/kinds/mod.rs) | one renderer per kind: `TextRenderer`, `GridRenderer` (+ `grid_is_colorable`), `ArrayRenderer`, `MapRenderer`, `TreeRenderer` (+ `tree_lines`), `GraphRenderer`, `CodeRenderer` (+ `follow_offset`), `MemoryRenderer`, `SeriesRenderer` (+ `downsample`); `register_builtin` |
| [tests/render.rs](tests/render.rs) | buffer-level tests for every kind, layout, fallback, widgets; `#[ignore]` perf test |

## Shared style table
[`style_color`](src/style.rs:53) is the same mapping that `adv-viz-egui` uses. It always returns `Color::Rgb`.

| name | color |
|---|---|
| `current` | `#ffcc00` |
| `frontier` | `#4da6ff` |
| `visited` | `#3a5f7a` |
| `path` | `#33cc66` |
| `good` | `#2ecc71` |
| `bad` | `#e74c3c` |
| `dim` | `#666666` |
| `#rrggbb` | parsed as is (case-insensitive) |
| anything else | `HASH_PALETTE[fnv1a32(name) % 12]`, from `#e6194b #3cb44b #ffe119 #4363d8 #f58231 #911eb4 #46f0f0 #f032e6 #bcf60c #fabebe #008080 #e6beff` |

FNV-1a is the 32-bit variant: offset `0x811c9dc5`, prime `0x01000193`, over the UTF-8 bytes. Names are
case-sensitive, so `Current` is hashed.
- Grid palette values go through the same function, so `{"#": "#555555", "O": "good"}` works.
- Highlights are drawn as a **background** with a contrasting black or white foreground ([`highlight_style`](src/style.rs)).
- Palette colors are drawn as a **foreground**.

## Rendering rules per kind
The doc comment on each renderer is the spec. In brief:
- **Scrolling.** Every renderer clamps `ctx.scroll` to its content and writes the clamped value back, so the app can simply add to it on key presses.
- **text:** word-wrapped to the width. `scroll.1` counts lines.
- **grid:** see the [`GridRenderer` docs](src/kinds/grid.rs).
  - *1:1 mode:* each cell is `cell_width` columns, with its text right-aligned and truncated. The palette sets the fg, a highlight sets the bg, and a marker label replaces the cell text in bold, in its style color.
  - *Compact mode:* `▀` half-blocks, where fg is the upper row and bg the lower one.
  - **Mode heuristic:** `ctx.compact` overrides it. Otherwise compact is chosen when the grid doesn't fit 1:1 *and* [`grid_is_colorable`](src/kinds/grid.rs:43) holds, meaning every symbol in the symbol table except `" "` has a palette entry. That check is O(palette): if the table has more than palette + 1 symbols, the answer is no.
  - Compact color precedence is highlight > marker color (or white) > palette. An unmapped blank is the terminal background, drawn with `▄`/`' '`. Forcing compact on a grid that isn't colorable hashes the unmapped symbols.
  - `scroll` is in **grid cells** in both modes.
  - If the grid doesn't fit, the bottom line becomes a position indicator, `x 20-49/50 · y 0-7/20 · ▀ compact`.
  - `rulers` adds a top column ruler, labelled every 1/2/5/10/… columns so labels never touch, and a left row gutter.
  - Only the visible window is visited. Measured in release: a 1000×1000 grid in a 200×60 viewport, with 1000 highlights and a marker, renders in **0.16 ms** 1:1 and **0.22 ms** compact.
- **array:** boxed items `┌─┐│5│└─┘`, wrapped into bands, with the index below each box.
  - Pointers appear as `^name` carets under the box centre. Pointers on one index are merged, and up to 3 rows are used to avoid overlaps.
  - Pointers at or past `len` sit in an end slot, and past `len` they are labelled `^p@i`.
  - A highlight sets the content background and tints the border.
- **map:** `key │ value`. The key column is capped at half the width, and a highlighted row is filled across the full width.
- **tree:** DFS outline with `├─ `, `└─ ` and `│  ` guides, built iteratively so deep trees are safe. A highlight sets the label background.
- **graph:** an adjacency list, `a → b, c` for directed graphs and `a — b, c` for undirected ones. A node highlight sets the id background, and an edge highlight colors the neighbor.
  - When nodes have `x`/`y` and the area is at least 40 columns, the right 60% is a braille `Canvas` with y pointing down.
- **code:** `▶`, then the line number, the text, and `│ annotation` in a right column capped at a third of the width.
  - A highlight fills the whole line, and the pc line is bold.
  - **Auto-scroll** follows `pc` with a 2-line margin, re-centring it a third of the way down, while `ctx.auto_scroll` is `None` or equals `ctx.scroll`. When the user changes `scroll`, following stops. Set `auto_scroll = None` to resume.
- **memory:** `addr: v v v …  ◀ ip,sp`, in the view's radix, with `row_width` cells per row. Pointer targets are bold and underlined in the `current` color, and highlights set the background.
- **series:** in at least 20×6, a line `Chart` with a legend and min/max axis labels, downsampled to min/max per bucket. In smaller areas, one `Sparkline` row per series.
- **fallback / no renderer:** pretty JSON with x/y scrolling. A `null` value shows `(no data)`. A view whose *state* exists but whose kind has no TUI renderer shows its `state_to_json` dump, or the `Debug` output for custom states.

### Views and scenes
- [`render_view`](src/lib.rs:77) draws `Block::bordered()` titled ` <title|id> · <kind> `. When focused, the border is bold `#ffcc00` (`FOCUS_COLOR`); otherwise it is dark grey. The renderer gets the inner area.
- [`render_scene`](src/lib.rs:116):
  - If `scene.values` or `scene.progress` is set, the **top line** shows a [`ValuesBar`](src/widgets.rs:89): `name value │ name value` on the left and `label done/total ▕█████░░░░░▏ 50%` on the right. It sits at the top so the app can put its `TimelineBar` directly below the scene.
  - The layout is `scene.effective_layout()`. [`split_area`](src/scene.rs:22) uses the weights as ratios.
  - Missing or invalid weights count as the **mean** of the valid ones, or 1 if there are none, so a split with no weights is equal.
  - All-zero weights also give an equal split.
  - Remainders go by largest fraction, so the children tile the area exactly.
  - An unknown view id renders a placeholder box, `unknown view "zz"`. Nesting deeper than 32 levels renders `(layout too deep)`.
  - A `TuiCtx` is created in `ctxs` for every view that is drawn.
- [`TimelineBar { len, current, playing, labels }`](src/widgets.rs:27) is a one-line scrubber: `▶ 7/10 ━━━━━●──┆─── phase 2`.
  - `labels` holds `(frame, label)` pairs sorted by frame. They are drawn as ticks, and the newest label at or before `current` is shown.

## Data flow & concurrency model
Rendering is synchronous and allocation-light. Each frame reads the immutable `&dyn ViewState` and mutates
only the `Buffer` and that view's `TuiCtx`. Renderers are stateless unit structs (`Send + Sync`) behind
`Arc`, so a `TuiRegistry` is cheap to clone. Anything that must persist across frames, such as scroll,
follow state or a mode override, lives in `TuiCtx`, which the caller owns.

## Extension points
### Writing a `TuiRenderer` for a custom kind
```rust
use adv_viz_tui::{TuiCtx, TuiRenderer, TuiRegistry, highlight_style, util};
use ratatui::{buffer::Buffer, layout::Rect, style::Style, text::Span};

pub struct AsmTui;
impl TuiRenderer for AsmTui {
    fn kind(&self) -> &'static str { "asm" }
    fn render(&self, state: &dyn adv_viz::ViewState, area: Rect, buf: &mut Buffer, ctx: &mut TuiCtx) {
        let Some(s) = state.as_any().downcast_ref::<AsmState>() else {
            return util::notice(buf, area, "(not an asm state)");
        };
        // 1. clamp scroll to your content
        let (sx, sy) = util::clamp_scroll(ctx, 0, s.lines.len().saturating_sub(area.height as usize));
        // 2. draw only the visible window, clipped to `area`
        for (row, line) in s.lines.iter().skip(sy).take(area.height as usize).enumerate() {
            let style = s.hl(row + sy).map_or(Style::new(), highlight_style);
            util::draw_spans(buf, area.x, area.y + row as u16, area.width, sx, &[Span::styled(line.as_str(), style)]);
        }
    }
}
// registration (adv-viz-custom::register_tui):
// registry.register(std::sync::Arc::new(AsmTui));
```
Rules of thumb:
- Draw only inside `area`. It is already the inner area of the view's border.
- Never panic on tiny or zero areas.
- Clamp scroll and write it back.
- Resolve every style string through `style_color` or `highlight_style`.
- Reuse the built-in renderers by calling them on sub-areas, for example `GridRenderer.render(...)`.
- For auto-follow behaviour, use the `ctx.auto_scroll` convention (see `CodeRenderer`).

### Adding a built-in kind
Add `src/kinds/<kind>.rs`, re-export it in `kinds/mod.rs`, add it to `register_builtin`, and add buffer
tests to `tests/render.rs`.

## Testing
- `cargo test -p adv-viz-tui` runs 18 tests in under a second. Each one renders into a `Buffer` and checks cell symbols and colors:
  - style table, FNV vectors and hashing;
  - grid values, palette, highlights, markers, `cell_width` and rulers;
  - grid scroll clamping and the position indicator;
  - compact mode: auto selection, colors, blank handling, an unmapped symbol disabling it, forcing it;
  - array boxes, carets (including the end slot and overlap rows), highlights, band wrapping and scrolling;
  - map, tree connectors and scroll, graph list and canvas;
  - code pc marker, annotations, highlight, and auto-scroll follow/stop/resume;
  - memory, series in chart and sparkline form, text wrapping;
  - `render_view` title and focus, the JSON fallback and its scrolling;
  - `split_area` weights, `render_scene` with nested weights, placeholders, the values/progress bar and the default stacking;
  - `TimelineBar`.
- Perf: `cargo test -p adv-viz-tui --release --test render -- --ignored --nocapture` runs `perf_grid_1000x1000_viewport`, which asserts under 5 ms per frame. It measured about 0.2 ms.
- Lint: `cargo clippy -p adv-viz-tui --all-targets` is clean.

## Known limitations / TODO
- Width handling uses `unicode-width` per `char`, not grapheme clusters. Combining sequences and ZWJ emoji may misalign. In a grid with `cell_width` 1, a wide symbol is truncated to blank padding.
- `grid_is_colorable` looks at the whole symbol table, which can contain stale symbols. A symbol that was once on the grid but has no palette entry can stop automatic compact mode until the next snapshot or compaction.
- In compact mode, markers show only as colored cells, without labels.
- Array, tree, graph-list and map layouts are recomputed on every frame, at O(n) in the item count. That is fine for typical AoC sizes (≤ 100k items), but nothing is cached.
- Memory value width is computed over the visible rows, so columns may shift while scrolling through values of very different widths.
- The graph canvas only plots positioned nodes, and no automatic layout is done for the others. Edge labels are not drawn.
- Series charts plot against the index, and the x axis is shared by all series.
