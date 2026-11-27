# sdk/python — guide
**Purpose / where it fits:** this is the Python SDK for adv puzzle solutions (package `adv`,
Python 3.10+, standard library only). `adv` speaks the solution protocol of
[`crates/adv-protocol/GUIDE.md`](../../crates/adv-protocol/GUIDE.md): it parses flags and env,
reads stdin, dispatches on the part and emits NDJSON. `adv.kit` is the Python implementation of
[`sdk/spec/KIT.md`](../spec/KIT.md): input shaping, `Grid`, geometry, collections, searches, math
and self-visualization. Solutions made from [`templates/python`](../../templates/python) find
the SDK through `PYTHONPATH=${ADV_ROOT}/sdk/python`. Importing `adv` also appends the user's own
library [`lib/python`](../../lib/python) (package `user`) to `sys.path`. The design mirrors the
Rust SDK ([`crates/adv-sdk/GUIDE.md`](../../crates/adv-sdk/GUIDE.md)) and the Go SDK
([`sdk/go/GUIDE.md`](../go/GUIDE.md)).

## Using it
```python
from adv import run, layout
from adv.kit import *

def part1(inp, ctx):                       # inp: Input (a str with kit methods), ctx: Ctx
    g = inp.grid()                         # Grid[str]
    g.show(ctx, "map", title="Map", palette={"#": "#666666"})   # g[p] = v now patches the view
    start, goal = g.find("S"), g.find("E")
    r = bfs(start, lambda p: [q for q in g.neighbors4(p) if g[q] != "#"], goal,
            viz=(ctx, "map"))              # frontier/visited/path, one frame per BFS layer
    g[goal] = "X"
    ctx.frame("done")
    return r.goal_dist

def part2(inp, ctx):
    prog = inp.parse_lines("{op:w} {arg:d}")
    regs = ctx.map("regs").sorted()
    code = ctx.code("prog", inp.lines())
    ctx.layout(layout.row("prog", "regs"))
    for pc, p in enumerate(prog):
        code.pc(pc)
        regs[p["op"]] = p["arg"]
        ctx.frame(lambda: f"pc {pc}")      # a callable label is only built at verbosity >= 2
        ctx.progress(pc + 1, len(prog))
    ctx.log("ran", len(prog), "instructions")

    @memoize
    def ways(n):                           # deep recursion is fine (see "Data flow")
        return 1 if n <= 1 else ways(n - 1) + ways(n - 2)
    return ways(90)

run(part1, part2)
```
Run it by hand with `python main.py --part 2 < input.txt`, which prints only the answer
(`--year`/`--day` default to 0). adv runs it as
`python main.py --event aoc --year 2025 --day 3 --part 1 --verbosity 2 --format ndjson --input sample`.
The runnable demo is [`examples/demo.py`](examples/demo.py):
`printf '1 2 3\n10 -4\n' | python sdk/python/examples/demo.py --format ndjson --verbosity 2`.

## Module map
| file | key items |
|---|---|
| [`adv/__init__.py`](adv/__init__.py) | `run` (argv/env, stdin, big-stack thread, recursion limit), `run_with` (testable core, returns the exit code), `Ctx` (`log`/`trace`/`debug`/`info`/`warn`/`error`, `progress`, `value`, `frame`, `layout`, `flush`, view constructors, `custom`, `find_view`, `send`, `to_stream`, `silent`), `Input`, `layout` (`view`, `hsplit`/`row`, `vsplit`/`column`), `EXIT_*`, `STACK_SIZE`, `RECURSION_LIMIT`, the `lib/python` path hook |
| [`adv/_invocation.py`](adv/_invocation.py) | `Invocation`, `parse_invocation` (an exact port of `invocation.rs`), `InvocationError` |
| [`adv/_emit.py`](adv/_emit.py) | `Emitter` (buffering, gating, lazy declaration, patch coalescing, v2 snapshot-on-frame, progress throttle), `encode`, `Marks` (highlight model), one `*Shadow` mirror per kind |
| [`adv/_views.py`](adv/_views.py) | `GridView`, `ArrayView`, `MapView`, `TreeView`, `GraphView`, `CodeView`, `MemoryView`, `SeriesView`, `TextView`, `CustomView` (one method per `views.rs` op, plus builders `title`, `prop`, `palette`, `cell_width`, `rulers`, `sorted`, `directed`, `radix`, `width`), `NULL_VIEW` |
| [`adv/kit/text.py`](adv/kit/text.py) | `lines`, `blocks`/`sections`, `words`, `chars`, `ints`, `uints`, `floats`, `int_rows`, `grid`, `digit_grid`, `parse`, `parse_lines`, `Pattern`, `PatternError` |
| [`adv/kit/grids.py`](adv/kit/grids.py) | `Grid[T]` (`new`, `from_rows`, `parse`, `parse_with`, `get`/`[]`/`set`/`fill`, `get_wrap`, `in_bounds`/`in`, `find`, `find_all`, `count`, `neighbors4/8`, `positions`, `items`, `rows`, `cols`, `transpose`, `rotate_cw/ccw`, `flip_h/v`, `map`, `to_string`, `show`) |
| [`adv/kit/geom.py`](adv/kit/geom.py) | `Point` (a NamedTuple: vector `+ - *`, row-major ordering, `manhattan`, `neighbors4/8`, `step`), `Dir` (IntEnum `N E S W`: `delta`, `turn_left/right`, `reverse`, `from_char`, `to_char`, `arrow`), `manhattan`, `DIRS4`, `DIRS8` |
| [`adv/kit/colls.py`](adv/kit/colls.py) | `Counter` (a `collections.Counter` subclass), `DefaultMap`, `Interval`, `IntervalSet`, `UnionFind` |
| [`adv/kit/search.py`](adv/kit/search.py) | `bfs`, `dfs`, `dijkstra`, `astar`, `flood_fill`, `regions`, `topo_sort`, `SearchResult` (`dist`, `prev`, `goal`, `path`, `goal_dist`, `path_to`), `AStarResult` |
| [`adv/kit/mathx.py`](adv/kit/mathx.py) | `gcd`, `lcm`, `egcd`, `mod_inv`, `crt`, `shoelace`, `lattice_points`, `binary_search`, `find_cycle`, `nth_state`, `memoize`, `combinations`, `permutations` |
| [`adv/kit/viz.py`](adv/kit/viz.py) | `Viz` (target grid view + `every`), `viz_pos` |
| [`conformance.py`](conformance.py) | the kit conformance runner (every adapter of `sdk/spec/GUIDE.md`) |
| [`tests/test_protocol.py`](tests/test_protocol.py) | protocol and instrumentation unit tests |
| [`examples/demo.py`](examples/demo.py) | the demo solution (the same invented puzzle as the Go demo) |

## Data flow & concurrency model
1. **`run`** ([adv/__init__.py:431](adv/__init__.py#L431)) parses `sys.argv[1:]` with `ADV_*` env
   fallback. It uses the Rust rules: `--f v` or `--f=v`, last one wins, a trailing `--f` counts as
   absent, unknown flags are ignored, `year`/`day` default to 0. A bad value prints `adv: …` to
   stderr and exits 2.
2. stdout and stderr are reconfigured to UTF-8 with `\n` newlines, so Windows pipes get no CRLF
   and no `cp1252` errors. All of stdin is read as bytes and decoded with replacement; a BOM is
   dropped. CRs are kept, because the kit strips them.
3. The part runs on a `threading.Thread` with a large stack: 1 GiB on 64-bit POSIX; on Windows
   CPython caps thread stacks just below 256 MiB, so `run` falls back through 512 MiB and
   256 MiB − 64 KiB. The recursion limit is raised to 1,000,000. On CPython 3.11+ plain
   Python-to-Python recursion does not use the C stack, so the limit is what bounds it.
   `kit.memoize` is a pure-Python wrapper for the same reason (see below).
4. **`run_with`** ([adv/__init__.py:356](adv/__init__.py#L356)) is the testable core. It sends
   `hello` (ndjson only), calls the part, flushes changed views and pending progress
   (`Emitter.finish`), and then emits `answer` = `str(result)`. In plain mode the answer is the
   only stdout line.
5. **Exit codes:**

   | code | when | Rust | Go |
   |---|---|---|---|
   | 0 | ok | 0 | 0 |
   | 1 | the part raised, or returned `None` | 101 (panic) | 1 |
   | 2 | bad flag value / unknown part | 2 | 2 (bad args), 1 (unknown part) |
   | 3 | `NotImplementedError`, returning `NotImplemented`, or `part2` omitted | 3 (`todo!()`) | 1 |

   Errors are reported as an `error` message, also echoed to stderr as `error: …`, with the
   innermost location (`part 1 raised ValueError: boom (at main.py:12)`). The full traceback goes
   to stderr; for a `RecursionError` only the innermost 40 frames are printed. `sys.exit(n)` inside a
   part returns `n`.
6. **Gating** ([adv/_emit.py](adv/_emit.py)): `log`/`progress`/`value` at verbosity ≥ 1, views,
   snapshots, frames and layout at ≥ 2 (ndjson only), and every patch at ≥ 3. `Ctx` caches the
   checks as plain attributes (`ctx.viz`, `ctx._log_on`), so `ctx.frame()` and `ctx.log()` below
   their level cost one attribute test (about 0.05 µs). Below verbosity 2 every view constructor
   returns `NULL_VIEW`, whose methods are no-ops that return the handle. `Grid.show` then links
   nothing, so `g[p] = v` costs one `is None` check. In plain format logs go to stderr (with a
   `[warn] ` style prefix), while values, progress and views are dropped (as in Rust; Go prints
   values to stderr).
7. **Shadow state (verbosity 2)** works as in Rust. Each declared view keeps a mirror
   (`*Shadow` in `_emit.py`) that every op updates, and a mirrored op only marks the view dirty.
   At `frame()` ([`_sync_dirty`, adv/_emit.py:672](adv/_emit.py#L672)), in declaration order:
   - *Data* changes send `snapshot` followed by one patch that re-applies every sticky decoration:
     highlights, grid markers, array/memory pointers and code annotations. Pointers, `pc` and
     annotations count as data, as in Rust.
   - *Decoration-only* changes send one patch: `clear_highlight` (plus `clear_markers` for grids),
     then the current highlights and markers.
   - The highlight model keeps the **latest style per target**, and `clear_highlight(style)` drops
     that style's targets. Groups are sent sorted by style name with sorted targets.
   - Custom kinds are opaque. Their ops are queued and sent as one patch at the frame, after the
     latest snapshot if it changed.
   - At the end of the part, changed views are sent before the `answer`, without an extra frame.
   - The mirror is also kept at verbosity 3, so changing a title after declaration can re-declare
     the view with a current snapshot.
8. **Lazy declaration:** `ctx.grid(..)` only records the view. The `view` and initial `snapshot`
   lines are written just before the next output, so builders like `.title()` and `.palette()` are
   free. Calling one after the view was emitted re-declares the view.
9. **Output:** messages are encoded with one shared
   `json.JSONEncoder(separators=(',', ':'), ensure_ascii=False)`. Keys follow serde's field order,
   and optional fields are omitted (`clear_highlight` without a style has no `style` key). Values
   that are not JSON-able fall back to sets → sorted lists, `to_json()`, iterables → lists, then
   `str`. Everything is written to `sys.stdout`'s own buffer, so a stray `print()` stays in order.
   The stream is flushed at most every 50 ms when a message completes, and at the answer. Consecutive
   ops on one view are coalesced into a single `patch` line of up to 1024 ops; any other message
   closes the line first. `Grid.set` on a shown grid has a hand-formatted fast path
   ([`grid_set`, adv/_emit.py:783](adv/_emit.py#L783)). Rough cost of 1M `g[p] = v`: 0.4 s at
   verbosity 0–1, 0.8 s at verbosity 3 (37 MB). Progress is throttled to one message per 20 ms;
   `done >= total` always goes out, and the last suppressed value is sent at the end. A closed pipe
   stops output silently.
10. **Concurrency:** single-threaded. `Ctx` and handles are not locked; call them from the part's
    thread only.

### Search visualization
`bfs`, `dijkstra`, `astar` and `flood_fill` take `viz=(ctx, "map")`, `viz=(ctx, "map", every)`
or `viz=Viz(ctx, "map", every=50, pos=fn)`. The view must be a grid view declared earlier,
usually with `g.show(ctx, "map")`; otherwise a warning is logged and the search runs without
drawing. The search draws:
- BFS: one frame per layer, with the previous layer marked `visited` and the next one `frontier`.
- Dijkstra/A*: popped nodes marked `visited` and pushed ones `frontier`, with a frame every `every` pops.
- At the end: the `path` highlight, then a `path` or `done` frame.

Node positions come from `viz_pos`: a `Point` or int pair, a tuple starting with one (such as
`(pos, dir)` states), or an object with `.pos`. Pass `pos=` for anything else. Below verbosity 2,
`Viz.make` returns None, and each step costs one `is None` check.

## Extension points
- **Add a kit function (spec-first):**
  1. Document it in `sdk/spec/KIT.md`, add cases to `sdk/spec/kit/*.json`, and add an adapter row
     to `sdk/spec/GUIDE.md` if it needs a new adapter.
  2. Implement it in the matching `adv/kit/*.py` module with a docstring, and add it to the
     imports and `__all__` in [`adv/kit/__init__.py`](adv/kit/__init__.py). If it shapes input,
     also add an `Input` method.
  3. Add the adapter branch to `adapter()` in [`conformance.py`](conformance.py#L85). It returns
     plain values; `to_json` converts Points, tuples, Intervals and NamedTuples. Unknown adapters
     fail the run.
  4. Run `cargo xtask sdk-test python` and the unit tests.
- **Instrument a kit structure:** give it `show(ctx, id)`, which creates a view through `ctx`
  (inert below 2) and keeps the handle only if `view.enabled`. Its mutators then call the
  handle's methods when the handle is not None (see `Grid.show`).
- **Add a view kind or op** (after `adv-protocol` gains it): add a `*Shadow` class to `_emit.py`
  with `apply` (True = data change), `data` and `decorations`, a handle class in `_views.py`, and
  a constructor on `Ctx`. The `_NullView` method table is built from the handle classes
  automatically.
- **Your own helpers:** put them in `lib/python/user/` and use `from user import ...`.

## Testing
- `cargo xtask sdk-test python`, which runs `python -I sdk/python/conformance.py` with
  `ADV_SPEC_DIR`, runs all 92 cases. Use `-q` to hide the `PASS` lines. The comparison is deep and
  numeric (ints exact, floats within 1e-9 abs/rel, bools distinct from numbers) and ignores key
  order. Set `ADV_CONFORMANCE_TRACE=1` for tracebacks.
- `python -m unittest discover -s sdk/python/tests` runs 37 tests:
  - exact wire strings (`{"$adv":"answer","value":"7"}`, log, progress, value, frame, layout, view
    and snapshot)
  - flag parsing: roundtrip, `--f=v`, unknown flags, env fallback, flags winning over env,
    last-wins, a trailing flag, year/day defaulting to 0, errors
  - gating at verbosity 0–3, `NULL_VIEW`, and plain mode
  - the progress throttle
  - verbosity-2 snapshots with sticky highlights and markers re-sent, latest-style-wins and
    clearing, every kind's mirror, custom op queuing, and the final flush
  - verbosity-3 coalescing and the 1024-op cap
  - exit codes 1/2/3
  - `Grid.show` auto-patching, BFS and Dijkstra viz frames
  - deep memoized recursion
- Both suites also pass on Python 3.12. 3.10 was not available to test; no 3.11+ syntax is used.
- The template was checked by rendering it into `solutions/_tmp_check/` (since deleted):
  - `python main.py` worked with and without `PYTHONPATH`, giving answer and exit 0 for part 1, and
    exit 3 for the `NotImplementedError` part 2.
  - `import user` resolved via the SDK's `lib/python` hook.
  - `adv.toml` parsed.

## Known limitations / TODO
- **Verbosity 2 re-sends whole snapshots** of changed views at each frame, which costs O(cells) in
  Python. 1000 frames of a fully changing 1000×1000 grid take about 35 s and 1 GB. Use
  `Viz(..., every=N)` or fewer frames for big grids, or verbosity 3 for sparse changes.
- **`kit.memoize` is not `functools.cache`.** It is a dict wrapper written in Python, so that memoized
  recursion beyond about 100k levels does not overflow the native stack on Windows. Hits are about
  1.5× slower. Each level costs two Python frames, so the practical depth is about 500k with the
  1M recursion limit. `memoize(maxsize=n)` uses `functools.lru_cache`.
- The highlight mirror does not shift indices on structural ops (array insert/remove, code
  insert/delete line), the same as Rust and Go.
- `Grid` mutations through `g.cells[y][x] = v` bypass instrumentation. Use `g[p] = v` or `g.set`.
- `Point` is a `NamedTuple`, so it equals the plain tuple `(x, y)`; only its `<` is row-major. Sorting
  mixed lists of Points and tuples gives inconsistent orders.
- `Interval.__len__` is clamped at 0 (Python requires it), while `Interval.len()` follows the spec.
- The template assumes `python` is on `PATH`; edit `command[0]` for `python3` or `py -3`.
