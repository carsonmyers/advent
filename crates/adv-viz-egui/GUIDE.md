# adv-viz-egui — guide

**Purpose / where it fits:** egui 0.37 renderers for the `adv-viz` model. `adv-gui` (and the
`egui` feature of `adv-viz-custom`) hand this crate a [`Scene`](../adv-viz/src/lib.rs) taken from a
`Timeline`, and it draws the scene: a values/progress strip, then the layout tree with one titled
frame per view. Each frame holds a kind-specific renderer, or pretty JSON when no renderer exists.
Renderers never parse protocol JSON. They downcast `&dyn ViewState` to the
`adv_viz::primitives::*State` structs and read them through accessors (see `crates/adv-viz/GUIDE.md`).
The color semantics match `adv-viz-tui`.

## Module map
| file | key items |
|---|---|
| [src/lib.rs](src/lib.rs) | contract: `EguiCtx`, `EguiRenderer`, `EguiRegistry` ([:57](src/lib.rs:57)); `builtin` ([:63](src/lib.rs:63)), `view_ui` ([:94](src/lib.rs:94)), `scene_ui` ([:138](src/lib.rs:138)), `style_color` ([:201](src/lib.rs:201)), `kinds()`, `SPLIT_GAP` |
| [src/style.rs](src/style.rs) | `NAMED_STYLES` ([:7](src/style.rs:7)), `HASH_PALETTE` ([:19](src/style.rs:19)), `fnv1a32`, `parse_hex_color`, `style::style_color` ([:58](src/style.rs:58)), `contrast_text_color`, `blend` |
| [src/layout.rs](src/layout.rs) | `split_sizes` ([:11](src/layout.rs:11)) (weight ratios), `split_rects` ([:30](src/layout.rs:30)) |
| [src/nav.rs](src/nav.rs) | `zoom_about` ([:9](src/nav.rs:9)); crate-internal `handle_zoom_pan` (drag, ctrl+scroll/pinch, scroll) |
| [src/grid.rs](src/grid.rs) | `GridRenderer` ([:175](src/grid.rs:175)) with texture cache; `visible_range` ([:47](src/grid.rs:47)), `fit_view` ([:63](src/grid.rs:63)), `cell_at` ([:75](src/grid.rs:75)); thresholds `GRID_BASE_CELL`, `SHAPE_MIN_CELL`, `SHAPE_MAX_VISIBLE`, `GLYPH_MIN_CELL`, `GLYPH_MAX_VISIBLE` |
| [src/graph.rs](src/graph.rs) | `GraphRenderer` ([:130](src/graph.rs:130)), `graph_layout` ([:22](src/graph.rs:22)) (given positions / layered BFS / circle), `circle` |
| [src/simple.rs](src/simple.rs) | `TextRenderer`, `ArrayRenderer`, `MapRenderer`, `TreeRenderer` + `visible_tree_rows`, `CodeRenderer` + `scroll_into_view`, `MemoryRenderer` + `format_radix`, `SeriesRenderer` + `series_polylines` |
| [src/widgets.rs](src/widgets.rs) | `timeline_ui` ([:27](src/widgets.rs:27)) → `TimelineResponse`, `kind_badge`, `json_ui`, `pretty_json`, `values_strip` |
| [tests/helpers.rs](tests/helpers.rs) | pure helpers |
| [tests/render.rs](tests/render.rs) | headless rendering, interaction and perf |

## Rendering behavior
- **`view_ui`:** draws a `Frame::group` with a header holding the title (or the id), a kind badge, and the id when a title is set. Inside is the body:
  - the renderer, when the view has state and a renderer is registered;
  - collapsible pretty JSON of the state (`state_to_json`, else `Debug`) when the view has state but no egui renderer is registered;
  - collapsible pretty JSON of `View::fallback` for an unknown kind. This is capped at 64 KiB.

  When the available height is bounded, the frame fills the available space. If `ctx.id_salt` is empty, it is set to the view id.
- **`scene_ui`:**
  - It draws `values_strip` first: a progress bar, then `name: value` for each watched value.
  - It then takes the remaining rect (capped at 800×600 when unbounded) and walks `effective_layout()`. `h` splits become columns and `v` splits become rows, sized by `split_rects` with the split's weights and a 4 pt gap.
  - Each leaf is a `new_child` Ui clipped to its rect. Its `EguiCtx` comes from `ctxs[view id]` and is created on demand.
  - A leaf whose view is missing shows "missing view".
- **grid:**
  - **Placement:** cells are drawn at `rect.min + pan + (x, y) * 16 * zoom`.
  - **Navigation:** drag pans. ctrl+scroll or pinch zooms about the pointer, plain scroll pans, and a double-click fits. On first display, a grid that would overflow is fitted automatically; this is tracked per view id in egui temp memory.
  - **Shapes path:** used when cells are at least 3 pt and at most 60k cells are visible. It builds one `Mesh` of cell fills over the visible range only. Highlights are an 80 % overlay of the style color, applied to the latest style (`highlight_of`).
  - **Glyphs:** drawn when cells are at least 11 pt and at most 8k cells are visible. Text is black or white, whichever contrasts with the fill.
  - **Markers:** drawn as label pills, or as dots when cells are under 8 pt.
  - **Texture path:** used otherwise. The whole grid, with highlights baked in, goes into one `ColorImage` that uses `NEAREST` filtering. It is re-uploaded only when a content hash changes; the hash covers size, cell ids, symbol colors, highlights and background. A grid larger than the max texture side is down-sampled by striding. Cache entries are dropped after 600 passes without use.
  - **Hover:** an outline plus a tooltip showing `(x, y)`, the value, the highlight styles (newest first) and the marker.
  - **Cell colors:**
    - The palette style is used when there is one.
    - Otherwise `" "`, `"."` and `""` are left unfilled, and `#` is drawn neutral gray.
    - Any other symbol gets its hashed `style_color`, muted toward the background.
- **graph:**
  - **Layout:** uses `graph_layout`, which works in the unit square. Positions given by the solution are normalized with the aspect ratio preserved. Otherwise directed graphs get a layered BFS from the roots, and undirected graphs get a circle.
  - **Drawing:** the view is centered, and zoom and pan work like the grid; double-click resets. Node radius depends on node count and zoom. Off-screen nodes and edges are culled.
  - **Edges:** directed edges get arrowheads. Highlighted edges are thicker and drawn in the style color. Labels are drawn when they are readable.
  - **Hover:** a node tooltip with its id, label, degree and highlight.
- **code:** painter rows inside `ScrollArea::show_rows`. Each row has a gutter with the line number and a `▶` at the pc. The pc row gets a `current` tint and outline, highlight styles fill their rows, and annotations (`; …`) sit right-aligned. When pc changes and its row is out of view, the area scrolls so the pc sits a third of the way down.
- **memory:** a radix toggle (the view's native radix, dec, hex) and a pointer list. Below that is a `show_rows` table with an address column and `row_width` cells per row. Cells are highlight-filled, outlined in the pointer's color when a pointer targets them, and have tooltips.
- **array:** a horizontal `show_viewport` strip of fixed-width cells, sized from the widest of the first 1000 items and clamped to 3..16 chars. Only visible cells are painted. An index sits above each cell, `^name` pointers sit below, and a pointer may sit one past the end.
- **map:** an `egui::Grid` inside `show_rows`, using `start_row`. Highlighted rows are filled with their style color and other rows are striped.
- **tree:** an indented `show_rows` list. Clicking a row that has children toggles collapse, and the collapse state lives in egui temp memory. Highlighted rows are filled.
- **series:** a painter line plot with min/max labels, a zero line, a legend that includes each series' last value, and a hover read-out. Series are decimated per pixel bucket (min and max), so a million points stay cheap. Each series is colored with `style_color(name)`.
- **text:** a monospace label that does not wrap, inside `ScrollArea::both`.

## Data flow & concurrency model
Rendering runs on the UI thread: `&Scene` in, shapes out, nothing kept between frames except the following.
- `EguiCtx`, which holds zoom, pan and the salt. The caller owns it and keys it by view id.
- egui temp memory, which holds the per-view fit flag, tree collapse state, the code view's last pc and scroll offset, and the memory view's radix.
- `GridRenderer`'s texture cache, a `Mutex<HashMap<Id, …>>`. Renderers are `Send + Sync` and shared through `Arc`, and `EguiRegistry` is cheap to clone.

Ids derive from `ctx.id_salt`, so two views shown at once need distinct salts. `scene_ui` defaults the salt to the view id. A GUI that shows several sessions should set the salt to `"<session>/<view>"`.

## Extension points
### Writing an `EguiRenderer` for a custom kind
```rust
use adv_viz_egui::{EguiCtx, EguiRenderer, EguiRegistry, style_color};
struct AsmEgui;
impl EguiRenderer for AsmEgui {
    fn kind(&self) -> &'static str { "asm" }            // must equal the ViewKind name
    fn ui(&self, state: &dyn adv_viz::ViewState, ui: &mut egui::Ui, ctx: &mut EguiCtx) {
        let Some(s) = state.as_any().downcast_ref::<AsmState>() else { return };
        // Salt every persistent id/scroll area with ctx.id_salt so two views don't collide:
        egui::ScrollArea::vertical().id_salt(("asm", &ctx.id_salt)).show(ui, |ui| {
            for (i, line) in s.lines().iter().enumerate() {
                let rt = egui::RichText::new(line).monospace();
                ui.label(if Some(i) == s.pc() { rt.background_color(style_color("current")) } else { rt });
            }
        });
    }
}
let mut reg = EguiRegistry::builtin();
reg.register(std::sync::Arc::new(AsmEgui));   // replaces any renderer of the same kind
```
Guidelines:
- Fill `ui.available_size()`, or use `grid::canvas_size`, which bounds infinite heights. Don't assume a fixed size.
- Cull to the clip or viewport rect. `ScrollArea::show_rows` and `show_viewport`, and `visible_range` for cell-like data, all help.
- Use `style_color` for styles. Use `contrast_text_color` for text drawn on a fill.
- For zoom and pan, store them in `ctx.zoom` and `ctx.pan`, and use `zoom_about` for anchored zoom.
- Paint with the `Painter` from `allocate_painter`, which is already clipped.

### Adding a built-in renderer
Add the type in `simple.rs` (or its own module), register it in `EguiRegistry::builtin`, and add it to the all-kinds scene in `tests/render.rs`.

## Testing
- `cargo test -p adv-viz-egui` runs 16 tests, plus 1 ignored perf test:
  - `tests/helpers.rs`:
    - the exact style mapping, FNV-1a vectors and the hash-palette index;
    - split ratios and rects;
    - grid culling, fit, `zoom_about` and `cell_at`;
    - graph layout determinism (layered, circle, positioned, cyclic);
    - series decimation, tree collapse rows, radix formatting and scroll-into-view.
  - `tests/render.rs` (headless `Context::run_ui` with `CentralPanel`):
    - a scene with every kind plus an unknown kind and a missing view, asserting on the text shapes;
    - default vertical stacking and 3:1 horizontal weights, measured from text positions;
    - grid hover tooltip and `Event::Zoom` about the pointer;
    - a 1000×1000 grid that auto-fits, draws through the texture, makes no re-upload on an unchanged frame, and draws bounded glyph counts when zoomed in;
    - custom renderer override and the no-renderer JSON fallback;
    - timeline playback and clamping, and degenerate or empty states.
- Perf: `cargo test -p adv-viz-egui --release --test render -- --ignored --nocapture`. Steady frames for a 1000×1000 grid, including tessellation, measured on the dev machine: about 0.55 ms fitted (texture path, about 5 ms on the first frame because of image build and upload), about 1.0 ms at zoom 1 with glyphs, and about 0.65 ms at zoom 0.25 (shapes).
- Lint: `cargo clippy -p adv-viz-egui --all-targets` is clean.

## Known limitations / TODO
- Grid `props.rulers` is not drawn yet, and `cell_width` (a TUI concept) is ignored.
- The texture path computes the content hash every frame, which is O(cells + highlights) and about 0.3 ms per 1M cells in release. `adv-viz` has no generation counter to skip it; see the requests in `docs/log/2d.md`.
- Down-sampled textures pick one cell per block by striding, so single-cell features can disappear when zoomed far out on grids larger than the max texture side.
- Graph auto-layout is simple. Layered BFS stacks components side by side within shared layers, and there is no crossing minimisation or force layout. A mix of positioned and unpositioned nodes can overlap.
- Playback in `timeline_ui` advances one frame per call, so its speed is the repaint rate. Callers that want a fixed speed should drive `current` themselves.
- The map renderer assumes one-line values, so long values are truncated with an ellipsis and there is no tooltip with the full value yet.

## Grid first view (auto-fit)
While the user hasn't zoomed or panned, the grid view is re-fitted whenever the canvas or grid size
changes (`grid::first_view`):
- Large grids shrink to fit.
- Small grids are enlarged, up to `GRID_MAX_FIRST_ZOOM` (3×), and centred.

Once the user zooms or pans, auto-fit stops; a double-click re-fits. Before this, the fit was computed once, which
left a centred grid off-screen after the window shrank.
