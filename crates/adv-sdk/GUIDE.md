# adv-sdk — guide
> **New to the Rust SDK?** Start with the [tutorial](TUTORIAL.md). It goes step by step from a
> new solution to visualizations. This guide is the reference and covers the SDK's internals.

**Purpose / where it fits:** the Rust SDK for puzzle solutions. A solution is a standalone binary
crate that calls `adv_sdk::run(part1, part2)`. The SDK speaks the stdin/stdout protocol of
[`adv-protocol`](../adv-protocol/GUIDE.md): it parses the invocation, reads the input, sends
gated logs, views, patches and frames, and emits the answer. It also ships the **kit**
(`adv_sdk::kit`), the Rust implementation of [`sdk/spec/KIT.md`](../../sdk/spec/KIT.md). Its only
dependencies are `adv-protocol`, `serde_json` and `regex`. Solutions are scaffolded from
[`templates/rust`](../../templates/rust) and also depend on the user's own library
[`lib/rust`](../../lib/rust) (`adv-user`).

## Using it
```rust
use adv_sdk::prelude::*;           // run, Ctx, Input, layout, kit::*

fn part1(inp: &Input, ctx: &mut Ctx) -> usize {
    let mut g = inp.grid();                          // Grid<char>
    g.show(ctx, "map").title("Map").palette([("#", "#666666")]);
    let start = g.find(&'S').unwrap();
    let goal = g.find(&'E').unwrap();
    // draws frontier/visited/path on "map", one frame per BFS layer
    let r = bfs_viz(start, |&p| g.neighbors4(p).filter(|&q| g[q] != '#'), |&p| p == goal, (&*ctx, "map"));
    g.set(goal, 'X');                                // patches the shown view
    ctx.frame("done");
    r.goal_dist().unwrap()
}

fn part2(inp: &Input, ctx: &mut Ctx) -> i64 {
    let regs = ctx.map("regs").sorted(true);
    let code = ctx.code("prog", inp.lines());
    ctx.layout(layout::row(&["prog", "regs"]));
    for (pc, p) in inp.parse_lines("{op:w} {arg:d}").into_iter().enumerate() {
        let p = p.unwrap();
        code.pc(Some(pc));
        regs.set(p.str("op"), p.int("arg"));
        ctx.frame_with(|| format!("pc {pc}"));
        ctx.progress(pc as u64, None);
    }
    adv_sdk::log!(ctx, "ran {} instructions", inp.lines().len());
    inp.ints().iter().sum()
}

fn main() { run(part1, part2); }
```
A part may return any `Display` type, and the two parts may differ: the answer is the printed text
(compared trimmed). The template declares `-> impl Display + use<>`. The `use<>` is required:
without it, edition 2024's `impl Trait` captures the `&Input`/`&mut Ctx` lifetimes, and the part
no longer has the single return type `run` needs. It also means a part returns owned values
(`String`, not a `&str` slice of the input). Concrete types (`i64`, `String`) work just as well
and are easier to compare in unit tests. `Display` is in the prelude.

Run by hand: `cargo run --release -- --part 2 < input.txt` (plain format, verbosity 0: prints only
the answer; `--year`/`--day` default to 0). The companion runs
`... --format ndjson --verbosity N`. See [`examples/demo.rs`](examples/demo.rs) for a runnable
example (`echo 1 2 3 | cargo run -p adv-sdk --example demo -- --part 2 --format ndjson --verbosity 2`).

## Module map
| file | key items |
|---|---|
| [`src/lib.rs`](src/lib.rs) | re-exports, `prelude` |
| [`src/run.rs`](src/run.rs) | `run` (args/env, stdin, big-stack thread), `run_with` (testable core), panic/`todo!()` reporting, `exit` codes, `STACK_SIZE` |
| [`src/ctx.rs`](src/ctx.rs) | `Ctx` (`verbosity`, `viz`, `log`/`debug`/`warn`/`log_at`, `progress`, `value`, `frame`/`frame_with`, `layout`, view constructors, `custom(kind, id, props)`), `layout::{view,hsplit,vsplit,row,column,weighted}`, `log!` macro |
| [`src/views.rs`](src/views.rs) | `GridView`, `ArrayView`, `MapView`, `TreeView`, `GraphView`, `CodeView`, `MemoryView`, `SeriesView`, `TextView`, `CustomView`: one typed method per `adv_protocol::views` op, plus builders (`title`, `prop`, `palette`, `sorted`, `directed`, `radix`, …) |
| [`src/emit.rs`](src/emit.rs) | `Emitter`: the shared output handle (buffering, gating, lazy declaration, patch coalescing, v2 snapshot-on-frame) |
| [`src/shadow.rs`](src/shadow.rs) | per-kind mirrors of view state (`Shadow`), `Op`, highlight model (`Marks`) |
| [`src/input.rs`](src/input.rs) | `Input` (derefs to `str`; `lines`, `grid`, `ints`, `parse_lines`, …) |
| [`src/kit/text.rs`](src/kit/text.rs) | `lines`, `blocks`/`sections`, `words`, `chars`, `ints`, `uints`, `floats`, `int_rows`, `grid`, `digit_grid` |
| [`src/kit/parse.rs`](src/kit/parse.rs) | `parse`, `parse_lines`, `Pattern` (compiled, reusable), `Parsed` (`int`/`usize`/`float`/`str`/`char`/`get` by index or name, `to_json`), `Val` |
| [`src/kit/grid.rs`](src/kit/grid.rs) | `Grid<T>` (get/set/get_wrap/find/neighbors/rows/cols/transpose/rotate/map/Display/Index, `show`), `Neighbors` |
| [`src/kit/geom.rs`](src/kit/geom.rs) | `Point` (row-major `Ord`, ops, `neighbors4/8`), `Pos` (Point or `(x, y)` tuples), `Dir`, `manhattan` |
| [`src/kit/collections.rs`](src/kit/collections.rs) | `Counter`, `Interval`, `IntervalSet`, `UnionFind` |
| [`src/kit/search.rs`](src/kit/search.rs) | `bfs`/`bfs_all`/`bfs_viz`, `dfs`, `dijkstra`/`dijkstra_viz`, `astar`/`astar_viz`, `flood_fill`/`_by`/`_viz`, `regions`, `topo_sort`, `SearchResult`, `Cost` |
| [`src/kit/math.rs`](src/kit/math.rs) | `gcd`, `lcm`, `crt` (i128), `egcd`, `mod_inv`, `mod_pow`, `shoelace`, `lattice_points`, `binary_search`, `find_cycle`, `nth_state`, `memoize`/`Memo` |
| [`src/kit/combi.rs`](src/kit/combi.rs) | `combinations`, `permutations` (iterators, itertools order), `next_permutation` |
| [`src/kit/viz.rs`](src/kit/viz.rs) | `Viz` (target grid view + `every(n)`), `VizPos` |
| [`src/kit/hash.rs`](src/kit/hash.rs) | `FxHasher`, `FastMap`, `FastSet` |
| [`tests/conformance.rs`](tests/conformance.rs) | the kit conformance runner (all adapters of `sdk/spec/GUIDE.md`) |
| [`src/tests.rs`](src/tests.rs) | protocol-layer tests |

## Data flow & concurrency model
- `run` reads args, then `ADV_*` env, then all of stdin (invalid UTF-8 is replaced lossily). It
  calls the part on a thread with a 256 MiB stack (`STACK_SIZE`) because the Windows main thread has
  only 1 MiB, which deep memoized recursion overflows. That is why `part1`/`part2` must be
  `Send + 'static`; `fn` items always are.
- Everything is single-threaded inside the part. `Ctx`, every view handle, every shown `Grid` and
  every `Viz` hold a clone of one `Emitter` (`Rc<RefCell<Inner>>`). So instrumentation never
  needs `&mut ctx`, and all `Ctx` methods take `&self`. Handles are `!Send`.
- **Gating** ([`emit.rs`](src/emit.rs)): logs, progress and values are emitted at verbosity ≥ 1.
  Views, snapshots, frames and layout are emitted at ≥ 2, and only in ndjson. Patches are emitted at
  ≥ 3. With views disabled, `ctx.grid(..)` returns an inert handle, and its methods return after one
  `Option` check without converting arguments. In plain format, logs go to stderr and stdout carries
  only the answer.
- **Shadow state (snapshot-on-frame):** each declared view keeps a mirror (`Shadow`) that every
  patch updates. At verbosity 2, a patch only marks the view dirty: a *data* change sends a
  `snapshot` at the next `frame()`, followed by one `patch` that re-applies decorations
  (highlights, markers, pointers, annotations). A *decoration-only* change sends just a patch that
  clears the highlights and re-sends the current ones. At the end of `run`, changed views are
  flushed before the `answer`, without an extra frame. The mirror lives in the SDK rather than the
  kit structures so that every view kind, including raw `ctx.grid(..)` handles, works the same.
  A shown `Grid<T>` is therefore stored twice (as `T` and as strings), but only at verbosity ≥ 2.
- **Highlight model:** the mirror keeps the *latest* style per target, and `clear_highlight(s)`
  drops the targets whose style is `s`. This matches a viewer that draws one style per cell.
- **Custom kinds** are opaque. Snapshots are mirrored, and at verbosity 2 the ops since the last frame
  are queued and sent as one patch at the frame.
- **Lazy declaration:** `ctx.grid(..)` records the view. The `view` and initial `snapshot` lines
  are written just before the next output, so builder calls (`.title()`, `.palette()`) are free.
  Calling a builder after the view was emitted re-declares it with a snapshot of the mirror.
- **Output performance:** stdout goes through a 64 KiB `BufWriter` over a locked stdout. The buffer
  is flushed at exit and at most every 50 ms when a message completes. Consecutive ops on the same
  view are coalesced into one `patch` line of up to 1024 ops, and any other message closes the line
  first, so ordering is exact. Ops are serialized straight from the typed `adv_protocol::views`
  enums without an intermediate `Value`. 1M `Grid::set` patches at verbosity 3 take about 0.2 s in
  release (35 MB of output). Progress messages are throttled to one per 20 ms, except the final
  one.
- **Errors:** a panic in a part is caught and reported as an `error` message, also echoed to
  stderr, with the panic location and exit code 101. `todo!()` and `unimplemented!()` report
  "part N is not implemented yet" with exit code 3. An unknown part or a bad flag gives exit
  code 2. A closed stdout (the companion killed the run) silently stops output.

## Extension points
- **Add a kit function (spec-first):** document it in `sdk/spec/KIT.md`, add cases to
  `sdk/spec/kit/*.json` and an adapter row to `sdk/spec/GUIDE.md`. Then implement it in the
  matching `src/kit/*.rs` file, re-export it from [`src/kit/mod.rs`](src/kit/mod.rs), and add the
  adapter arm in `adapter()` in [`tests/conformance.rs`](tests/conformance.rs). Unknown adapters
  fail the run. Finally, run `cargo xtask sdk-test rust`.
- **Instrument a new kit structure:** give it a `show(&mut self, ctx, id) -> XView` method that
  creates the view through `ctx` and stores the handle (see `Grid::show` and its `Link`). Its
  mutators then call the handle's typed methods, which are no-ops when views are disabled.
- **Add a view kind / op** after `adv-protocol` gains it: add a variant to `Op` and `Shadow` in
  [`src/shadow.rs`](src/shadow.rs), with `apply`, `write_snapshot` and `decorations` arms. Then add
  a handle type in [`src/views.rs`](src/views.rs) and a constructor on `Ctx`.
- **Viz for new searches:** take `viz: impl Into<Viz>` and `N: VizPos`, then call
  `highlight`/`tick`/`finish` (see `bfs_impl`).

## Testing
- `cargo test -p adv-sdk` runs three sets of tests:
  - **unit tests:** shadow mirrors, gating at every verbosity, v2 snapshot and decoration
    behavior, v3 coalescing, `Grid::show` auto-patching, BFS viz frames, custom views, all
    `run_with` modes (plain, ndjson, `todo!`, panic, unknown part) and a 1M-patch performance
    check.
  - **the conformance runner.**
  - **doc tests.**
- `cargo test -p adv-sdk --test conformance` or `cargo xtask sdk-test rust` runs all 92 cases. The
  runner reads `$ADV_SPEC_DIR` and defaults to `../../sdk/spec/kit` relative to the crate.
- The template was verified by rendering it into `solutions/_tmp_check/{a,b}`, which was then
  deleted. Both renders built with the shared `CARGO_TARGET_DIR`, and `cargo run` worked in each.
  The workspace inheritance of `adv-sdk` resolves from a standalone path dependency. Two
  solutions with the same `name` no longer overwrite each other's binary.

## Known limitations / TODO
- `Grid::get_mut` bypasses instrumentation by design. Use `set`.
- The code view mirror does not shift annotations or highlights when lines are inserted or deleted.
- At verbosity 2, decoration patches re-send *all* current highlights every frame where they
  changed. That costs O(highlighted cells) per frame and is fine for samples, but heavy for
  1M-cell grids. A diff-based approach could replace it.
- Only grid views can be targets of search `Viz`.
- Integers in `ints`/`parse` that overflow `i64` panic with a clear message.
- No `DefaultMap` (use `entry().or_default()`).
