# sdk/spec — guide

This directory is the cross-language contract for the **kit** utility libraries.

- `KIT.md` is the API reference: names, semantics and naming conventions per language.
- `kit/*.json` holds the conformance cases. Every SDK must pass every case.

## Case file format
```json
{
  "suite": "input",
  "description": "…",
  "cases": [
    {"name": "ints signs", "fn": "ints", "input": "p=-3,4", "args": {}, "expect": [-3, 4]}
  ]
}
```
- `fn` is an **adapter name**, listed below. Each adapter is a few lines in the SDK's runner that call the kit and convert the result to JSON.
- `input` (string, optional, default `""`) is passed as the raw input text.
- `args` (object, optional) holds the adapter arguments.
- `expect` is the expected JSON result. `null` means "no result" (none/nil/null/`Option::None`).

**Comparison:** deep equality. Numbers compare numerically, so `3` equals `3.0`. Floats are equal if they are within `1e-9` relatively or absolutely. Object key order is ignored.

**Runner contract:**
- The runner reads every `*.json` in `$ADV_SPEC_DIR`, defaulting to `sdk/spec/kit` relative to the repo root, and runs each case.
- It prints `PASS`/`FAIL <suite>/<name>: expected … got …` per case, plus a summary.
- It exits non-zero on any failure **or on an unknown adapter**, so a missing implementation counts as a failure.
- `cargo xtask sdk-test [<lang>]` runs the runners. Each SDK declares its runner in the
  `[conformance]` table of `sdk/<lang>/lang.toml` (`cwd` relative to the repo root, `cmd`), and
  `requires` lists the programs it needs. SDKs without a runner or toolchain are skipped.

| SDK | runner location | run command (from repo root unless noted) |
|---|---|---|
| Rust | `crates/adv-sdk/tests/conformance.rs` | `cargo test -p adv-sdk --test conformance` |
| Go | `sdk/go/kit/conformance_test.go` | `go test ./...` (in `sdk/go`) |
| Python | `sdk/python/conformance.py` | `python -I sdk/python/conformance.py` |
| TypeScript | `sdk/typescript/conformance.ts` | `node sdk/typescript/conformance.ts` |

The protocol side of an SDK (template wiring, flags, NDJSON, views) is tested separately by the
probe: [`PROBE.md`](PROBE.md), `cargo xtask lang-check <lang>`.

## Adapters
`G` = `grid(input)`. Points are `[x, y]`.

| adapter | args | result |
|---|---|---|
| `lines`, `blocks`, `words`, `ints`, `uints`, `floats`, `int_rows` | — | kit fn applied to `input` |
| `chars` | — | `chars(input)` |
| `parse` | `pattern` | `parse(pattern, input)` (list, object or null) |
| `parse_lines` | `pattern` | `parse_lines(pattern, input)` |
| `grid_dims` | — | `[G.width, G.height]` |
| `grid_to_string` | — | `G.to_string()` |
| `grid_get` / `grid_get_wrap` | `x, y` | the cell or null |
| `grid_find` | `v` | `[x, y]` or null |
| `grid_find_all` | `v` | `[[x, y]]` |
| `grid_count` | `v` | int |
| `grid_neighbors4` / `grid_neighbors8` | `x, y` | `[[x, y]]` in spec order |
| `grid_transpose` / `grid_rotate_cw` / `grid_rotate_ccw` | — | resulting `to_string()` |
| `grid_rows` / `grid_cols` | — | `[[cell]]` |
| `grid_set` | `x, y, v` | `to_string()` after the set |
| `digit_grid` | — | `digit_grid(input).rows()` |
| `manhattan` | `a, b` | int |
| `dir_delta` | `c` | `[dx, dy]` of `Dir.from_char(c)` |
| `dir_turn` | `c`, `turn` ∈ `left`/`right`/`reverse` | the resulting `Dir.to_char()` |
| `dir_arrow` | `c` | `Dir.from_char(c).arrow()` |
| `point_neighbors4` | `p` | `[[x, y]]` |
| `point_sort` | `points` | sorted with Point ordering (row-major) |
| `counter_most_common` | — | `Counter(words(input)).most_common()` as `[[key, count]]` |
| `interval_merge` | `intervals` | `merge(...)` as `[[lo, hi]]` |
| `interval_total` | `intervals` | the sum of `len` over the merged intervals |
| `interval_intersect` | `a, b` | `[lo, hi]` or null |
| `interval_len` | `a` | int |
| `intervalset_ops` | `ops`: `[["add"\|"remove", lo, hi]]` | `{"intervals": [[lo, hi]], "total": n}` |
| `union_find` | `n`, `unions` | `{"groups", "sizes" (descending), "merges" (the result of each union)}` |
| `bfs_grid` | `start, goal, wall` chars | `{"dist": d, "path_len": len(path)}` or null. Uses generic `bfs` with `G.neighbors4`, excluding walls. |
| `bfs_reachable` | `start, wall` | the number of cells reachable from start, **including start** |
| `dfs_order` | `start`, `edges` (directed) | the preorder visit list, with neighbors in edge order |
| `dijkstra_digits` | — | min cost from top-left to bottom-right of `digit_grid(input)`. Entering a cell costs its digit; the start cell costs nothing. |
| `astar_grid` | `start, goal, wall` | cost with the Manhattan heuristic and unit costs, or null |
| `flood_fill_size` | `x, y` | `len(flood_fill(G, (x, y)))` |
| `regions_sizes` | — | the sizes of `regions(G)`, sorted descending |
| `topo_sort` | `nodes`, `edges` | the list, or null on a cycle |
| `find_cycle_lcg` | `start, mul, add, mod, n` | with `step(x) = (x*mul + add) % mod`: `{"mu", "lambda", "nth": nth_state(start, step, n)}` |
| `gcd` | `a, b` | int |
| `lcm` | `values` | int |
| `crt` | `residues, moduli` | `[x, M]` or null |
| `shoelace` | `points` | float |
| `lattice_points` | `points` | `{"interior", "boundary"}` |
| `combinations` | `items, k` | list of lists |
| `permutations` | `items` | list of lists |
| `binary_search_square` | `lo, hi, threshold` | `binary_search(lo, hi, x => x*x >= threshold)` |
| `count_paths_dag` | `from, to, edges` | the number of paths, computed with the kit's `memoize` helper |

## Adding a utility
1. Document it in `KIT.md`.
2. Add cases, and an adapter row here if it needs a new adapter.
3. Implement it in every SDK, each of which must pass `cargo xtask sdk-test`.
4. Log the change in `docs/LOG.md`.
