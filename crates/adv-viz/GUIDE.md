# adv-viz — guide

**Purpose / where it fits:** this is the renderer-agnostic visualization model. A solution's protocol
messages (`view`, `snapshot`, `patch`, `frame`, `layout`, `value`, `progress`; see
`crates/adv-protocol/GUIDE.md`) are pushed into a [`Timeline`](src/lib.rs:302). The timeline keeps the live
[`Scene`](src/lib.rs:94) and lets a front end scrub to any frame. The renderer crates (`adv-viz-tui`,
`adv-viz-egui`, `adv-viz-custom`) never parse protocol JSON themselves. Instead they downcast each
view's `&dyn ViewState` to the concrete state structs in [`primitives`](src/primitives.rs) and read
them through accessors. This crate has no UI dependencies.

## Module map
| file | key items |
|---|---|
| [src/lib.rs](src/lib.rs) | `ViewState`, `ViewKind`, `KindRegistry` (contract); `Scene::apply` ([:117](src/lib.rs:117)), `Scene::{view, state, state_as, to_json, approx_bytes, effective_layout}`; `Timeline` ([:302](src/lib.rs:302)); `MAX_FALLBACK_PATCHES`, `MAX_ERRORS` |
| [src/primitives.rs](src/primitives.rs) | re-exports; `FnKind` (function-backed `ViewKind`), `BUILTIN`, `register_builtin`, `state_to_json` |
| [src/primitives/common.rs](src/primitives/common.rs) | `Highlights<K>`, `FxHasher`/`FxHashMap`, `value_bytes`, `display_value`; internal op helpers |
| [src/primitives/grid.rs](src/primitives/grid.rs) | `GridState`, `GridMarker`, `BLANK`, `MAX_GRID_CELLS` |
| [src/primitives/{text,array,map,tree,graph,code,memory,series}.rs](src/primitives/) | one state struct per kind |
| [tests/primitives.rs](tests/primitives.rs) | every op of every primitive, including errors |
| [tests/timeline.rs](tests/timeline.rs) | Scene rules, fallback, replay consistency, thinning, perf (`#[ignore]`) |

## State structs (for renderer authors)

Downcast with `scene.state_as::<GridState>("id")`, or with `state.as_any().downcast_ref::<GridState>()`.
Fields are private, so use the accessors below. Every state also has `to_json()`, a canonical,
deterministic dump that is useful for debugging and for `-vv` output.

**Highlights.** Every highlight set is a [`Highlights<K>`](src/primitives/common.rs:77): a sticky map
from style to a set of keys.
- `style_of(&k)` returns the style applied to `k` most recently, so when several styles cover a key, the latest `highlight` op wins.
- `styles_of(&k)` returns every style covering `k`, newest first.
- The set can also be read with `styles()`, `keys(style)`, `iter()`, `contains(style, &k)`, `len()` and `is_empty()`.
- A lookup costs one hash probe per style.
- String-keyed sets accept `&str` lookups.

Styles are free strings: the names in `adv_protocol::views::styles`, or `#rrggbb`.

| state | representation | accessors |
|---|---|---|
| `TextState` | one `String` | `text()`, `lines()`, `props()` |
| `GridState` | `width × height` row-major `Vec<u32>` of **symbol ids** (4 B/cell); an interned symbol table (`Vec<String>`) with a 128-entry ASCII fast path and an Fx-hashed map for other strings; id `BLANK`=0 is `" "` | `width()`, `height()`, `get(x,y) -> &str` (`""` out of bounds), `try_get`, `get_char`, `in_bounds`, `cell_id(x,y)`, `symbol(id)`, `symbols()`, `cell_ids()`, `row_ids(y)`, `row_string(y)`, `to_rows()`, `palette_style(v)`, `symbol_style(id)`, `cell_width()`, `props()`, `highlight_of(x,y)`, `highlights()`, `markers()`, `marker_at(x,y)` |
| `ArrayState` | `Vec<Value>`, named pointers (`IndexMap<String, usize>`), `Highlights<usize>` | `items()`, `len()`, `get(i)`, `item_text(i)`, `pointers()`, `pointer(name)`, `pointers_at(i)`, `highlight_of(i)`, `highlights()` |
| `MapState` | `IndexMap<String, Value>`, in insertion order or sorted (`props.sorted`, kept with `insert_sorted`) | `entries()`, `get(k)`, `len()`, `is_sorted()`, `highlight_of(k)`, `highlights()` |
| `TreeState` | id → `TreeNodeInfo { id, label, parent, children }` plus ordered roots | `roots()`, `children(id)`, `node(id)`, `label(id)`, `parent(id)`, `depth(id)`, `contains(id)`, `nodes()`, `walk() -> Vec<(depth, &node)>` (DFS pre-order), `highlight_of(id)` |
| `GraphState` | ordered `GraphNodeInfo { id, label, x, y }` and `GraphEdgeInfo { from, to, label }`, plus incrementally maintained out/in adjacency sets | `is_directed()`, `nodes()`, `node(id)`, `node_index(id)`, `node_count()`, `edges()`, `edge(from,to)`, `edge_count()`, `successors(id)`, `predecessors(id)`, `neighbors(id)`, `node_highlight_of(id)`, `edge_highlight_of(from,to)`, `node_highlights()`, `edge_highlights()` |
| `CodeState` | `Vec<String>` lines, `pc: Option<usize>`, `BTreeMap<line, annotation>`, `Highlights<usize>` | `lines()`, `line(i)`, `len()`, `pc()`, `annotation(line)`, `annotations()`, `highlight_of(line)` |
| `MemoryState` | `base: i64` plus `Vec<i64>`, named address pointers, `Highlights<i64>` | `base()`, `end()`, `cells()`, `get(addr)`, `radix()` (2/8/10/16, default 10), `row_width()` (default 16), `format_value(v)`, `pointers()`, `pointer(n)`, `pointers_at(addr)`, `highlight_of(addr)` |
| `SeriesState` | `BTreeMap<String, Vec<f64>>` | `names()`, `get(name)`, `iter()`, `len()`, `max_len()`, `y_range()` |

### Semantics worth knowing
- **Patches:** each op is applied independently. A bad op, such as one with an unknown `op` tag, the wrong shape, or out-of-bounds coordinates, leaves the state unchanged for that op. The ops after it still apply, and the first error comes back as `VizError::BadData { message: "op #i: …" }`. `set_many` validates every cell before it applies any.
- **Snapshots:** a bad snapshot leaves the state completely unchanged. A good one replaces the data and clears highlights, markers, pointers and annotations. Props are kept.
- **Grid:**
  - `rows` snapshots split each string into chars. `cells` snapshots take arbitrary strings.
  - Ragged rows are padded with `" "`.
  - `resize` keeps the top-left content and fills new cells with `fill` (default `" "`).
  - Sizes above `MAX_GRID_CELLS` (2^26) are rejected.
  - Highlights and markers outside the grid are kept, so renderers should skip them.
  - The symbol table is rebuilt on snapshot and `fill`, and compacted when it grows beyond about 2× the cell count.
  - Renderer tip: resolve a style per symbol id once (`symbols()` plus `palette_style`), then index that table by `cell_ids()`.
- **Array:** pointers and highlights are positions. They are not shifted by `insert` or `remove`, and they may point past the end.
- **Tree:** `add_node` with a duplicate id or an unknown parent is an error. `remove` drops the whole subtree. A snapshot may list nodes in any order, but cycles and unknown parents are rejected.
- **Graph:**
  - `add_node` with an existing id updates the node.
  - `add_edge` auto-creates missing endpoints and updates the label of an existing edge.
  - An undirected graph treats `(a,b)` and `(b,a)` as one edge.
  - `remove_node` also removes its incident edges.
- **Code:** `insert_line` and `delete_line` shift annotations and highlights. `pc` is not shifted. `edit_line`, `delete_line` and `annotate` on a missing line are errors.
- **Memory:** `set` past the end grows the block with zeros, up to `MAX_MEMORY_CELLS` (2^24). `set` below `base` is an error. Radix values other than 2, 8, 10 and 16, or `width: 0`, fail `init`.
- **Series:** `clear {name}` removes that series. Clearing a missing name is not an error.

## Data flow & concurrency model
`Timeline::push(&Message)` takes one message at a time:
1. A scene message (`view`, `snapshot`, `patch`, `layout`, `value`, `progress`) is applied to the live scene, and any error is recorded. The first 1000 errors are kept and later ones are counted (`errors_dropped()`).
2. The same message is also appended, as compact JSON (`Box<str>`), to the current segment's log.
3. A `frame` message closes frame `i = len()`. Frame `i` is the scene right after the i-th `frame` message, and `live()` also includes everything after the last frame.
4. Every other message is ignored.

**Segments.** Frames are grouped into segments. A segment holds:
- a full `Scene` keyframe, cloned at its first frame;
- the log of the messages that follow it;
- `frame_ends`, the log offsets at which each of its frames ends.

A new segment starts every `keyframe_every` frames, or earlier once the current log is larger than `max_bytes / 16`. The early start bounds replay cost when frames are very chatty. Messages that arrive before the first frame are not logged, because they are captured by frame 0's keyframe.

**Scrubbing.** `scene_at(i)` binary-searches for the segment, clones its keyframe and replays the log up to `frame_ends`, so it replays at most one segment. `values_at(i)` does the same but replays only `value` messages, so it never clones view states.

**Memory.** The tracked size is the sum of each keyframe's `Scene::approx_bytes()` plus the log string sizes. When it exceeds `max_bytes`, the oldest segments are dropped. The newest segment is never dropped.
- Frames older than `first_available()` then report `available: false`, and `scene_at` and `values_at` return `None` for them.
- `len()` and the labels stay.

Measured in release on the dev machine, with 1M single-cell patches on a 200×200 grid, a frame every 100 patches, and `keyframe_every` 32: push took 0.52 s, an average `scene_at` took about 2 ms, and about 128 MiB was tracked.

**Concurrency.** `Timeline` and `Scene` are plain `Send + Sync` data with no interior locking. The owner, `adv-app`'s `PuzzleSession`, pushes messages and hands out clones from `scene_at` or `&live()`. `KindRegistry` is cheap to clone because it holds `Arc`'d kinds.

## Extension points
### Adding a custom view kind
For example, `adv-viz-custom`'s `asm`:
1. Define a state struct deriving `Debug` and `Clone`, and implement `adv_viz::ViewState` for it:
   - `kind()` returns the kind name.
   - `apply_snapshot` parses the whole data value before touching `self`, so that a bad snapshot changes nothing.
   - `apply_patch` handles each op and returns `VizError::BadData` for bad ones.
   - `as_any()` returns `self`.
   - `approx_bytes()` gives a rough size. It drives the timeline's memory cap, so don't return 0 for big states.

   Parse with `serde` from `&Value`, for example `MyOp::deserialize(op)`, so the JSON isn't cloned. `Highlights<K>` can be reused for sticky styles.
2. Register a factory with `registry.register(Arc::new(FnKind::new("asm", |props| Ok(Box::new(AsmState::new(props)?)))))`. You can also implement `ViewKind` by hand.
3. Write renderers in the TUI and egui crates that downcast to your struct.
4. For deterministic tests, compare `to_json()`-style dumps. `Scene::to_json` falls back to the `Debug` string for custom states.

Unregistered kinds still work: the view gets `state: None` and the renderer shows `View::fallback` as JSON. The fallback holds the last snapshot, with patch ops appended to `"patches"`. Only the last `MAX_FALLBACK_PATCHES` (1000) are kept, `"patches_dropped"` counts the rest, and non-object data is wrapped as `{"data": …}`.

### Adding a built-in primitive
1. Add its schemas to `adv-protocol/src/views.rs`.
2. Add a module under `src/primitives/`.
3. Add it to `BUILTIN` and `state_to_json` in [src/primitives.rs](src/primitives.rs).
4. Add tests to `tests/primitives.rs`.

## Testing
- `cargo test -p adv-viz` runs 28 tests in about 6 s in debug:
  - `tests/primitives.rs`: every op and error path of all 9 primitives, `Highlights`, a custom kind through `FnKind`, and grid symbol compaction.
  - `tests/timeline.rs`:
    - Scene apply rules, re-declaration, init errors, and the unknown-kind fallback and its cap.
    - Timeline basics, labels, `values_at` and the error cap.
    - **Property-style consistency:** a seeded xorshift stream of about 6000 random valid and invalid messages over grid, array, tree, series and custom views. For every frame, `scene_at(i).to_json()` must equal a directly applied `Scene` snapshot. This runs across several `keyframe_every` values and with adaptive keyframes.
    - Thinning with a small cap and with a 1-byte cap.
- Perf: `cargo test -p adv-viz --release --test timeline -- --ignored --nocapture` runs `perf_million_grid_patches`, which asserts that push takes under 2 s.
- Lint: `cargo clippy -p adv-viz --all-targets` is clean.

## Known limitations / TODO
- `approx_bytes` values are estimates. Real memory use differs by allocator overhead, and the live scene is not counted.
- Thinning is all-or-nothing per segment, and the newest segment is never dropped. A single enormous keyframe can therefore exceed `max_bytes` on its own.
- Replay decodes JSON. A `scene_at` costs about one keyframe clone plus up to one segment of message decoding, which measured about 2 ms in the benchmark. A UI that scrubs continuously may want to cache the last reconstructed scene, and step forward from it by replaying.
- Highlights and markers are never garbage-collected when their keys disappear, for example after a deleted map key, a removed tree node or a grid shrink. They stop matching, so renderers draw nothing for them.
- The `Highlights` recency counter is per state. It orders styles within one view only.
