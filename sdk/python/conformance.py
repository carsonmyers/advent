"""Kit conformance runner: executes every case in ``$ADV_SPEC_DIR/*.json`` (default
``sdk/spec/kit``) against ``adv.kit`` and prints ``PASS``/``FAIL`` per case plus a summary.

Run from the repo root: ``python -I sdk/python/conformance.py`` (what ``cargo xtask sdk-test
python`` does). ``-I`` drops the script dir from ``sys.path``, so it is inserted explicitly.
Exits 1 on any failure, including an unknown adapter.
"""

import glob
import json
import math
import os
import sys
import traceback

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

from adv import kit  # noqa: E402
from adv.kit import Grid, Interval, IntervalSet, Point, UnionFind, Dir  # noqa: E402


class UnknownAdapter(Exception):
    pass


def to_json(v):
    """Convert kit results (Points, tuples, Intervals, NamedTuples) to JSON-shaped values."""
    if v is None or isinstance(v, (bool, int, float, str)):
        return v
    if isinstance(v, Interval):
        return [v.lo, v.hi]
    if isinstance(v, dict):
        return {str(k): to_json(x) for k, x in v.items()}
    if isinstance(v, (list, tuple)):
        return [to_json(x) for x in v]
    if hasattr(v, "__iter__"):
        return [to_json(x) for x in v]
    raise TypeError(f"cannot convert {type(v).__name__} to JSON")


def same(a, b):
    """Deep equality: numbers numerically (floats within 1e-9 abs/rel), key order ignored."""
    if isinstance(a, bool) or isinstance(b, bool):
        return isinstance(a, bool) and isinstance(b, bool) and a == b
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        if isinstance(a, int) and isinstance(b, int):
            return a == b
        if math.isnan(a) or math.isnan(b):
            return False
        d = abs(a - b)
        return d <= 1e-9 or d <= 1e-9 * max(abs(a), abs(b))
    if isinstance(a, list) and isinstance(b, list):
        return len(a) == len(b) and all(same(x, y) for x, y in zip(a, b))
    if isinstance(a, dict) and isinstance(b, dict):
        return a.keys() == b.keys() and all(same(a[k], b[k]) for k in a)
    return type(a) is type(b) and a == b


def pt(v):
    return Point(int(v[0]), int(v[1]))


def grid_search(inp, args):
    g = kit.grid(inp)
    start = g.find(args["start"])
    goal = g.find(args["goal"]) if "goal" in args else None
    wall = args["wall"]
    if start is None:
        raise ValueError("no start")

    def nbrs(p):
        return [q for q in g.neighbors4(p) if g[q] != wall]

    return g, start, goal, nbrs


def adjacency(edges):
    adj = {}
    for a, b in edges:
        adj.setdefault(a, []).append(b)
    return adj


def adapter(fn, inp, args):
    G = lambda: kit.grid(inp)  # noqa: E731
    if fn in ("lines", "blocks", "words", "ints", "uints", "floats", "int_rows", "chars"):
        return getattr(kit, fn)(inp)
    if fn == "parse":
        return kit.parse(args["pattern"], inp)
    if fn == "parse_lines":
        return kit.parse_lines(args["pattern"], inp)
    if fn == "grid_dims":
        g = G()
        return [g.width, g.height]
    if fn == "grid_to_string":
        return G().to_string()
    if fn == "grid_get":
        return G().get(args["x"], args["y"])
    if fn == "grid_get_wrap":
        return G().get_wrap(args["x"], args["y"])
    if fn == "grid_find":
        return G().find(args["v"])
    if fn == "grid_find_all":
        return G().find_all(args["v"])
    if fn == "grid_count":
        return G().count(args["v"])
    if fn == "grid_neighbors4":
        return G().neighbors4(args["x"], args["y"])
    if fn == "grid_neighbors8":
        return G().neighbors8(args["x"], args["y"])
    if fn == "grid_transpose":
        return G().transpose().to_string()
    if fn == "grid_rotate_cw":
        return G().rotate_cw().to_string()
    if fn == "grid_rotate_ccw":
        return G().rotate_ccw().to_string()
    if fn == "grid_rows":
        return G().rows()
    if fn == "grid_cols":
        return G().cols()
    if fn == "grid_set":
        g = G()
        g.set(args["x"], args["y"], args["v"])
        return g.to_string()
    if fn == "digit_grid":
        return kit.digit_grid(inp).rows()
    if fn == "manhattan":
        return kit.manhattan(pt(args["a"]), pt(args["b"]))
    if fn == "dir_delta":
        return Dir.from_char(args["c"]).delta()
    if fn == "dir_turn":
        d = Dir.from_char(args["c"])
        t = args["turn"]
        if t == "left":
            d = d.turn_left()
        elif t == "right":
            d = d.turn_right()
        elif t == "reverse":
            d = d.reverse()
        else:
            raise ValueError(f"bad turn {t!r}")
        return d.to_char()
    if fn == "dir_arrow":
        return Dir.from_char(args["c"]).arrow()
    if fn == "point_neighbors4":
        return pt(args["p"]).neighbors4()
    if fn == "point_sort":
        return sorted(pt(p) for p in args["points"])
    if fn == "counter_most_common":
        return kit.Counter(kit.words(inp)).most_common()
    if fn == "interval_merge":
        return Interval.merge(Interval(a, b) for a, b in args["intervals"])
    if fn == "interval_total":
        return sum(len(i) for i in Interval.merge(Interval(a, b) for a, b in args["intervals"]))
    if fn == "interval_intersect":
        return Interval(*args["a"]).intersect(Interval(*args["b"]))
    if fn == "interval_len":
        return Interval(*args["a"]).len()
    if fn == "intervalset_ops":
        s = IntervalSet()
        for op, lo, hi in args["ops"]:
            if op == "add":
                s.add(lo, hi)
            elif op == "remove":
                s.remove(lo, hi)
            else:
                raise ValueError(f"bad op {op!r}")
        return {"intervals": s.intervals, "total": s.total()}
    if fn == "union_find":
        uf = UnionFind(args["n"])
        merges = [uf.union(a, b) for a, b in args["unions"]]
        return {"groups": uf.groups(), "sizes": uf.group_sizes(), "merges": merges}
    if fn == "bfs_grid":
        g, start, goal, nbrs = grid_search(inp, args)
        if goal is None:
            raise ValueError("no goal")
        r = kit.bfs(start, nbrs, lambda p: p == goal)
        if r.goal is None:
            return None
        return {"dist": r.goal_dist, "path_len": len(r.path)}
    if fn == "bfs_reachable":
        g, start, _, nbrs = grid_search(inp, args)
        return len(kit.bfs(start, nbrs).dist)
    if fn == "dfs_order":
        adj = adjacency(args["edges"])
        return kit.dfs(args["start"], lambda n: adj.get(n, []))
    if fn == "dijkstra_digits":
        g = kit.digit_grid(inp)
        goal = (g.width - 1, g.height - 1)
        r = kit.dijkstra(Point(0, 0), lambda p: [(q, g[q]) for q in g.neighbors4(p)], goal)
        return r.goal_dist
    if fn == "astar_grid":
        g, start, goal, nbrs = grid_search(inp, args)
        r = kit.astar(start, lambda p: [(q, 1) for q in nbrs(p)], lambda p: kit.manhattan(p, goal), goal)
        return None if r is None else r.cost
    if fn == "flood_fill_size":
        return len(kit.flood_fill(G(), (args["x"], args["y"])))
    if fn == "regions_sizes":
        return sorted((len(r) for r in kit.regions(G())), reverse=True)
    if fn == "topo_sort":
        return kit.topo_sort(args["nodes"], [tuple(e) for e in args["edges"]])
    if fn == "find_cycle_lcg":
        mul, add, mod = args["mul"], args["add"], args["mod"]
        step = lambda x: (x * mul + add) % mod  # noqa: E731
        mu, lam = kit.find_cycle(args["start"], step)
        return {"mu": mu, "lambda": lam, "nth": kit.nth_state(args["start"], step, args["n"])}
    if fn == "gcd":
        return kit.gcd(args["a"], args["b"])
    if fn == "lcm":
        return kit.lcm(args["values"])
    if fn == "crt":
        return kit.crt(args["residues"], args["moduli"])
    if fn == "shoelace":
        return kit.shoelace(args["points"])
    if fn == "lattice_points":
        r = kit.lattice_points(args["points"])
        return {"interior": r.interior, "boundary": r.boundary}
    if fn == "combinations":
        return list(kit.combinations(args["items"], args["k"]))
    if fn == "permutations":
        return list(kit.permutations(args["items"]))
    if fn == "binary_search_square":
        t = args["threshold"]
        return kit.binary_search(args["lo"], args["hi"], lambda x: x * x >= t)
    if fn == "count_paths_dag":
        adj = adjacency(args["edges"])
        to = args["to"]

        @kit.memoize
        def count(n):
            return 1 if n == to else sum(count(m) for m in adj.get(n, ()))

        return count(args["from"])
    raise UnknownAdapter(f"unknown adapter {fn!r}")


def spec_dir():
    d = os.environ.get("ADV_SPEC_DIR")
    if d:
        return d
    return os.path.normpath(os.path.join(HERE, "..", "spec", "kit"))


def main(argv):
    verbose = "-q" not in argv
    files = sorted(glob.glob(os.path.join(spec_dir(), "*.json")))
    if not files:
        print(f"no spec files in {spec_dir()}", file=sys.stderr)
        return 1
    passed = failed = 0
    for path in files:
        with open(path, encoding="utf-8") as f:
            suite = json.load(f)
        name = suite.get("suite", os.path.basename(path))
        for case in suite["cases"]:
            label = f"{name}/{case['name']}"
            expect = case.get("expect")
            try:
                got = to_json(adapter(case["fn"], case.get("input", ""), case.get("args") or {}))
            except UnknownAdapter as e:
                failed += 1
                print(f"FAIL {label}: {e}")
                continue
            except Exception as e:  # noqa: BLE001
                failed += 1
                print(f"FAIL {label}: expected {json.dumps(expect)} got exception "
                      f"{type(e).__name__}: {e}")
                if os.environ.get("ADV_CONFORMANCE_TRACE"):
                    traceback.print_exc()
                continue
            if same(expect, got):
                passed += 1
                if verbose:
                    print(f"PASS {label}")
            else:
                failed += 1
                print(f"FAIL {label}: expected {json.dumps(expect)} got {json.dumps(got)}")
    print(f"python kit conformance: {passed} passed, {failed} failed")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
