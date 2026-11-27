/**
 * Kit conformance runner (sdk/spec/GUIDE.md): runs every case in `$ADV_SPEC_DIR/*.json`
 * (default `../spec/kit` next to this file) and exits non-zero on any failure or unknown adapter.
 *
 *   node sdk/typescript/conformance.ts [-v]
 */

import * as fs from "node:fs";
import * as path from "node:path";
import { fileURLToPath } from "node:url";
import * as kit from "./kit.ts";
import { Counter, Dir, Grid, Interval, IntervalSet, Point, UnionFind } from "./kit.ts";

type Json = null | boolean | number | string | Json[] | { [k: string]: Json };
type Args = Record<string, any>;
type Adapter = (input: string, args: Args) => unknown;

const P = (p: [number, number]) => new Point(p[0], p[1]);
const G = (input: string) => kit.grid(input);

function wallNeighbors(g: Grid<string>, wall: string) {
  return (p: Point) => g.neighbors4(p).filter((q) => g.get(q) !== wall);
}

const adapters: Record<string, Adapter> = {
  lines: (i) => kit.lines(i),
  blocks: (i) => kit.blocks(i),
  words: (i) => kit.words(i),
  chars: (i) => kit.chars(i),
  ints: (i) => kit.ints(i),
  uints: (i) => kit.uints(i),
  floats: (i) => kit.floats(i),
  int_rows: (i) => kit.intRows(i),
  parse: (i, a) => kit.parse(a.pattern, i),
  parse_lines: (i, a) => kit.parseLines(a.pattern, i),

  grid_dims: (i) => [G(i).width, G(i).height],
  grid_to_string: (i) => G(i).toString(),
  grid_get: (i, a) => G(i).get(a.x, a.y) ?? null,
  grid_get_wrap: (i, a) => G(i).getWrap(a.x, a.y) ?? null,
  grid_find: (i, a) => G(i).find(a.v) ?? null,
  grid_find_all: (i, a) => G(i).findAll(a.v),
  grid_count: (i, a) => G(i).count(a.v),
  grid_neighbors4: (i, a) => G(i).neighbors4(a.x, a.y),
  grid_neighbors8: (i, a) => G(i).neighbors8(a.x, a.y),
  grid_transpose: (i) => G(i).transpose().toString(),
  grid_rotate_cw: (i) => G(i).rotateCw().toString(),
  grid_rotate_ccw: (i) => G(i).rotateCcw().toString(),
  grid_rows: (i) => G(i).rows(),
  grid_cols: (i) => G(i).cols(),
  grid_set: (i, a) => {
    const g = G(i);
    g.set(a.x, a.y, a.v);
    return g.toString();
  },
  digit_grid: (i) => kit.digitGrid(i).rows(),

  manhattan: (_, a) => kit.manhattan(a.a, a.b),
  dir_delta: (_, a) => Dir.fromChar(a.c).delta(),
  dir_turn: (_, a) => {
    const d = Dir.fromChar(a.c);
    const t = a.turn === "left" ? d.turnLeft() : a.turn === "right" ? d.turnRight() : a.turn === "reverse" ? d.reverse() : null;
    if (t === null) throw new Error(`bad turn ${a.turn}`);
    return t.toChar();
  },
  dir_arrow: (_, a) => Dir.fromChar(a.c).arrow(),
  point_neighbors4: (_, a) => P(a.p).neighbors4(),
  point_sort: (_, a) => (a.points as [number, number][]).map(P).sort(Point.compare),

  counter_most_common: (i) => new Counter(kit.words(i)).mostCommon(),
  interval_merge: (_, a) => Interval.merge(a.intervals),
  interval_total: (_, a) => Interval.merge(a.intervals).reduce((s, iv) => s + iv.len(), 0),
  interval_intersect: (_, a) => new Interval(a.a[0], a.a[1]).intersect(new Interval(a.b[0], a.b[1])),
  interval_len: (_, a) => new Interval(a.a[0], a.a[1]).len(),
  intervalset_ops: (_, a) => {
    const s = new IntervalSet();
    for (const [op, lo, hi] of a.ops) {
      if (op === "add") s.add(lo, hi);
      else if (op === "remove") s.remove(lo, hi);
      else throw new Error(`bad op ${op}`);
    }
    return { intervals: s.intervals(), total: s.total() };
  },
  union_find: (_, a) => {
    const u = new UnionFind(a.n);
    const merges = (a.unions as [number, number][]).map(([x, y]) => u.union(x, y));
    return { groups: u.groups(), sizes: u.groupSizes(), merges };
  },

  bfs_grid: (i, a) => {
    const g = G(i);
    const start = g.find(a.start)!;
    const goal = g.find(a.goal)!;
    const r = kit.bfs(start, wallNeighbors(g, a.wall), (p) => p.equals(goal));
    return r.goal === undefined ? null : { dist: r.goalDist, path_len: r.path!.length };
  },
  bfs_reachable: (i, a) => {
    const g = G(i);
    return kit.bfs(g.find(a.start)!, wallNeighbors(g, a.wall)).dist.size;
  },
  dfs_order: (_, a) => {
    const adj = new Map<string, string[]>();
    for (const [x, y] of a.edges as [string, string][]) adj.set(x, [...(adj.get(x) ?? []), y]);
    return kit.dfs(a.start as string, (n) => adj.get(n) ?? []);
  },
  dijkstra_digits: (i) => {
    const g = kit.digitGrid(i);
    const goal = new Point(g.width - 1, g.height - 1);
    const r = kit.dijkstra(
      new Point(0, 0),
      (p) => g.neighbors4(p).map((q) => [q, g.get(q)!] as const),
      (p) => p.equals(goal),
    );
    return r.goalDist ?? null;
  },
  astar_grid: (i, a) => {
    const g = G(i);
    const goal = g.find(a.goal)!;
    const r = kit.astar(
      g.find(a.start)!,
      (p) => wallNeighbors(g, a.wall)(p).map((q) => [q, 1] as const),
      (p) => p.manhattan(goal),
      (p) => p.equals(goal),
    );
    return r === null ? null : r.cost;
  },
  flood_fill_size: (i, a) => kit.floodFill(G(i), [a.x, a.y]).length,
  regions_sizes: (i) => kit.regions(G(i)).map((r) => r.length).sort((x, y) => y - x),
  topo_sort: (_, a) => kit.topoSort(a.nodes, a.edges),
  find_cycle_lcg: (_, a) => {
    const step = (x: number) => Number((BigInt(x) * BigInt(a.mul) + BigInt(a.add)) % BigInt(a.mod));
    const { mu, lambda } = kit.findCycle(a.start as number, step);
    return { mu, lambda, nth: kit.nthState(a.start as number, step, a.n) };
  },
  gcd: (_, a) => kit.gcd(a.a, a.b),
  lcm: (_, a) => kit.lcm(a.values),
  crt: (_, a) => kit.crt(a.residues, a.moduli),
  shoelace: (_, a) => kit.shoelace(a.points),
  lattice_points: (_, a) => kit.latticePoints(a.points),
  combinations: (_, a) => [...kit.combinations(a.items, a.k)],
  permutations: (_, a) => [...kit.permutations(a.items)],
  binary_search_square: (_, a) => kit.binarySearch(a.lo, a.hi, (x) => x * x >= a.threshold),
  count_paths_dag: (_, a) => {
    const adj = new Map<string, string[]>();
    for (const [x, y] of a.edges as [string, string][]) adj.set(x, [...(adj.get(x) ?? []), y]);
    const count = kit.memoize((n: string): number => (n === a.to ? 1 : (adj.get(n) ?? []).reduce((s, m) => s + count(m), 0)));
    return count(a.from);
  },
};

/** Normalize a result to plain JSON (Points → [x, y], bigint → number, undefined → null). */
function toJson(v: unknown): Json {
  const s = JSON.stringify(v, (_k, x) => (typeof x === "bigint" ? Number(x) : x));
  return s === undefined ? null : JSON.parse(s);
}

function numEq(a: number, b: number): boolean {
  if (a === b) return true;
  const d = Math.abs(a - b);
  return d <= 1e-9 || d <= 1e-9 * Math.max(Math.abs(a), Math.abs(b));
}

/** Deep equality per sdk/spec/GUIDE.md: numeric numbers, 1e-9 float tolerance, key order ignored. */
export function deepEqual(a: Json, b: Json): boolean {
  if (typeof a === "number" && typeof b === "number") return numEq(a, b);
  if (a === null || b === null || typeof a !== "object" || typeof b !== "object") return a === b;
  if (Array.isArray(a) || Array.isArray(b)) {
    if (!Array.isArray(a) || !Array.isArray(b) || a.length !== b.length) return false;
    return a.every((x, i) => deepEqual(x, b[i]));
  }
  const ka = Object.keys(a);
  if (ka.length !== Object.keys(b).length) return false;
  return ka.every((k) => k in b && deepEqual(a[k], b[k]));
}

function main(): number {
  const verbose = process.argv.includes("-v");
  const here = path.dirname(fileURLToPath(import.meta.url));
  const dir = process.env.ADV_SPEC_DIR || path.join(here, "..", "spec", "kit");
  const files = fs
    .readdirSync(dir)
    .filter((f) => f.endsWith(".json"))
    .sort();
  let pass = 0;
  let fail = 0;
  for (const f of files) {
    const spec = JSON.parse(fs.readFileSync(path.join(dir, f), "utf8"));
    for (const c of spec.cases) {
      const id = `${spec.suite}/${c.name}`;
      const ad = adapters[c.fn];
      let ok = false;
      let detail = "";
      if (ad === undefined) detail = `unknown adapter ${JSON.stringify(c.fn)}`;
      else {
        try {
          const got = toJson(ad(c.input ?? "", c.args ?? {}));
          ok = deepEqual(c.expect, got);
          if (!ok) detail = `expected ${JSON.stringify(c.expect)} got ${JSON.stringify(got)}`;
        } catch (e) {
          detail = `threw ${e instanceof Error ? e.stack : String(e)}`;
        }
      }
      if (ok) {
        pass++;
        if (verbose) console.log(`PASS ${id}`);
      } else {
        fail++;
        console.log(`FAIL ${id}: ${detail}`);
      }
    }
  }
  console.log(`typescript kit conformance: ${pass} passed, ${fail} failed`);
  return fail === 0 && pass > 0 ? 0 : 1;
}

process.exitCode = main();
