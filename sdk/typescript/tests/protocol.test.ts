// Protocol-layer tests: invocation parsing, exact wire strings, gating, verbosity-2 shadow
// behaviour, v3 coalescing, Grid.show auto-patching, search viz, run modes and exit codes.
// Run: node --test sdk/typescript/tests/

import { test } from "node:test";
import * as assert from "node:assert/strict";
import { Ctx, EXIT, InvocationError, layout, parseInvocation, runWith, todo, type Input } from "../adv.ts";
import * as kit from "../kit.ts";

const noEnv = () => undefined;

function capture(verbosity: number) {
  const chunks: string[] = [];
  const ctx = Ctx.toWriter(verbosity, (s) => chunks.push(s));
  const text = () => {
    ctx.flush();
    return chunks.join("");
  };
  const msgs = () =>
    text()
      .split("\n")
      .filter((l) => l !== "")
      .map((l) => JSON.parse(l));
  return { ctx, text, msgs, kinds: () => msgs().map((m) => m.$adv) };
}

async function runCapture(args: string[], stdin: string, p1: any, p2: any = null, env: (k: string) => string | undefined = noEnv) {
  let out = "";
  let err = "";
  const code = await runWith({ args, env, stdin, out: (s) => (out += s), err: (s) => (err += s) }, p1, p2);
  return { code, out, err };
}

test("wire: the hello SDK id can be set by a guest", async () => {
  let out = "";
  const code = await runWith(
    { args: ["--format", "ndjson"], env: noEnv, stdin: "", sdk: "javascript/0.1.0", out: (s) => (out += s), err: () => {} },
    () => 1,
    null,
  );
  assert.equal(code, 0);
  assert.equal(out.split("\n")[0], `{"$adv":"hello","protocol":1,"sdk":"javascript/0.1.0"}`);
});

// ---------------------------------------------------------------- invocation

test("invocation: roundtrip of the companion's flags", () => {
  const inv = parseInvocation(
    ["--event", "aoc", "--year", "2025", "--day", "3", "--part", "2", "--verbosity", "2", "--format", "ndjson", "--input", "sample"],
    noEnv,
  );
  assert.deepEqual(inv, { event: "aoc", year: 2025, day: 3, part: 2, verbosity: 2, format: "ndjson", input: "sample" });
});

test("invocation: --f=v, unknown flags and env fallback", () => {
  const env = (k: string) => ({ ADV_YEAR: "2024", ADV_PART: "2" })[k];
  const inv = parseInvocation(["--day=7", "--unknown", "x"], env);
  assert.deepEqual([inv.year, inv.day, inv.part, inv.verbosity, inv.format, inv.event], [2024, 7, 2, 0, "plain", "aoc"]);
});

test("invocation: flags win over env; last occurrence wins; trailing flag is absent", () => {
  const env = (k: string) => ({ ADV_PART: "2", ADV_DAY: "9" })[k];
  const inv = parseInvocation(["--part", "1", "--day", "4", "--day=5", "--verbosity"], env);
  assert.equal(inv.part, 1);
  assert.equal(inv.day, 5);
  assert.equal(inv.verbosity, 0);
});

test("invocation: year/day default to 0 for manual runs", () => {
  const inv = parseInvocation(["--part", "2"], noEnv);
  assert.deepEqual([inv.year, inv.day, inv.part], [0, 0, 2]);
});

test("invocation: errors", () => {
  assert.throws(() => parseInvocation(["--year", "x"], noEnv), (e: unknown) => e instanceof InvocationError && e.flag === "year");
  assert.throws(() => parseInvocation(["--format", "json"], noEnv), InvocationError);
  assert.throws(() => parseInvocation(["--input=fake"], noEnv), InvocationError);
  assert.throws(() => parseInvocation(["--part", "-1"], noEnv), InvocationError);
  assert.equal(parseInvocation(["--verbosity", " 3 "], noEnv).verbosity, 3);
});

// ---------------------------------------------------------------- wire strings

test("wire: exact message strings", async () => {
  const r = await runCapture(["--format", "ndjson", "--verbosity", "2"], "3 4", (inp: Input, ctx: Ctx) => {
    ctx.log("hi", 1);
    ctx.warn("careful");
    ctx.progress(1, 2, "half");
    ctx.progress(2, 2);
    ctx.value("x", [1, 2]);
    ctx.value("big", 12345678901234567890n);
    ctx.frame();
    ctx.frame("step");
    ctx.layout(kit_layout());
    return inp.ints().reduce((a, b) => a + b, 0);
  });
  assert.equal(r.code, 0);
  assert.deepEqual(r.out.trimEnd().split("\n"), [
    `{"$adv":"hello","protocol":1,"sdk":"typescript/0.1"}`,
    `{"$adv":"log","level":"info","msg":"hi 1"}`,
    `{"$adv":"log","level":"warn","msg":"careful"}`,
    `{"$adv":"progress","done":1,"total":2,"label":"half"}`,
    `{"$adv":"progress","done":2,"total":2}`,
    `{"$adv":"value","name":"x","value":[1,2]}`,
    `{"$adv":"value","name":"big","value":12345678901234567890}`,
    `{"$adv":"frame"}`,
    `{"$adv":"frame","label":"step"}`,
    `{"$adv":"layout","root":{"split":"h","children":[{"view":"a"},{"view":"b"}],"weights":[2,1]}}`,
    `{"$adv":"answer","value":"7"}`,
  ]);
});

function kit_layout() {
  return layout.weighted(layout.row("a", "b"), [2, 1]);
}

test("wire: answer uses String(result), including bigint", async () => {
  const r = await runCapture(["--format=ndjson"], "", () => 2n ** 70n);
  assert.match(r.out, /\{"\$adv":"answer","value":"1180591620717411303424"\}\n$/);
});

test("wire: error message", async () => {
  const r = await runCapture(["--format", "ndjson"], "", () => {
    throw new Error("boom 7");
  });
  assert.equal(r.code, EXIT.ERROR);
  const last = JSON.parse(r.out.trimEnd().split("\n").pop()!);
  assert.equal(last.$adv, "error");
  assert.match(last.msg, /^part 1 threw at .*protocol\.test\.ts:\d+:\d+: Error: boom 7$/);
  assert.match(r.err, /error: part 1 threw/);
});

// ---------------------------------------------------------------- gating

test("gating by verbosity", () => {
  const expect = [[], ["log", "value"], ["log", "value", "view", "snapshot", "snapshot", "frame"], ["log", "value", "view", "snapshot", "patch", "frame"]];
  for (let v = 0; v <= 3; v++) {
    const c = capture(v);
    c.ctx.log("hi");
    c.ctx.value("x", 1);
    const g = c.ctx.grid("g", ["ab"]);
    g.set(0, 0, "#");
    c.ctx.frame("f");
    assert.deepEqual(c.kinds(), expect[v], `verbosity ${v}`);
  }
});

test("gating: below 2 view handles are inert", () => {
  const c = capture(1);
  const g = c.ctx.grid("g", ["ab"]);
  assert.equal(g.enabled, false);
  assert.equal(g.id, undefined);
  g.highlight([[0, 0]], "path");
  c.ctx.array("a", [1]).push(2);
  c.ctx.layout("g");
  assert.equal(c.text(), "");
});

test("plain mode: only the answer on stdout, logs on stderr at v1", async () => {
  const p1 = (inp: Input, ctx: Ctx) => {
    ctx.log("summing");
    ctx.value("n", 4);
    ctx.grid("g", ["x"]).set(0, 0, "y");
    ctx.frame("f");
    return inp.ints().reduce((a, b) => a + b, 0);
  };
  const r = await runCapture(["--verbosity", "3"], "1 2 -3 10", p1);
  assert.deepEqual([r.code, r.out, r.err], [0, "10\n", "summing\nn = 4\n"]);
  const quiet = await runCapture([], "1 2", p1);
  assert.deepEqual([quiet.out, quiet.err], ["3\n", ""]);
});

test("env fallback drives the run", async () => {
  const env = (k: string) => ({ ADV_FORMAT: "ndjson", ADV_PART: "2" })[k];
  const r = await runCapture([], "", () => 1, () => "two", env);
  assert.match(r.out, /"answer","value":"two"/);
});

// ---------------------------------------------------------------- verbosity 2

test("v2: snapshot at frames, sticky highlights re-sent", () => {
  const c = capture(2);
  const g = c.ctx.grid("g", ["...", "..."]).title("Map");
  g.set(1, 1, "#");
  g.highlight([[0, 0]], "path");
  c.ctx.frame("1");
  g.highlight([new kit.Point(2, 0)], "frontier"); // decoration-only change
  c.ctx.frame("2");
  c.ctx.frame("3"); // nothing changed
  const m = c.msgs();
  assert.deepEqual(
    m.map((x) => x.$adv),
    ["view", "snapshot", "snapshot", "patch", "frame", "patch", "frame", "frame"],
  );
  assert.deepEqual(m[0], { $adv: "view", id: "g", kind: "grid", title: "Map" });
  assert.deepEqual(m[1].data, { rows: ["...", "..."] });
  assert.deepEqual(m[2].data, { rows: ["...", ".#."] });
  assert.deepEqual(m[3].ops, [{ op: "highlight", cells: [[0, 0]], style: "path" }]);
  assert.deepEqual(m[5].ops, [
    { op: "clear_highlight" },
    { op: "clear_markers" },
    { op: "highlight", cells: [[2, 0]], style: "frontier" },
    { op: "highlight", cells: [[0, 0]], style: "path" },
  ]);
});

test("v2: latest style per target; clear_highlight(style) drops it", () => {
  const c = capture(2);
  const a = c.ctx.array("a", [1, 2, 3]);
  a.highlight([0, 1], "visited");
  a.highlight([1], "current");
  a.pointer("lo", 2);
  c.ctx.frame();
  a.clearHighlight("visited");
  c.ctx.frame();
  const m = c.msgs();
  assert.deepEqual(m.map((x) => x.$adv), ["view", "snapshot", "snapshot", "patch", "frame", "patch", "frame"]);
  assert.deepEqual(m[3].ops, [
    { op: "pointer", name: "lo", i: 2 },
    { op: "highlight", indices: [1], style: "current" },
    { op: "highlight", indices: [0], style: "visited" },
  ]);
  assert.deepEqual(m[5].ops, [{ op: "clear_highlight" }, { op: "highlight", indices: [1], style: "current" }]);
});

test("v2: changed views are flushed at the end of a run, before the answer", async () => {
  const r = await runCapture(["--format", "ndjson", "--verbosity", "2"], "", (_: Input, ctx: Ctx) => {
    const m = ctx.map("regs", { a: 1 }, { sorted: true });
    m.set("b", 2);
    return 1;
  });
  const lines = r.out.trimEnd().split("\n").map((l) => JSON.parse(l));
  assert.deepEqual(lines.map((x) => x.$adv), ["hello", "view", "snapshot", "snapshot", "answer"]);
  assert.deepEqual(lines[1], { $adv: "view", id: "regs", kind: "map", props: { sorted: true } });
  assert.deepEqual(lines[3].data, { entries: [["a", 1], ["b", 2]] });
});

test("v2: custom views queue ops until the frame", () => {
  const c = capture(2);
  const v = c.ctx.custom("asm", "vm", { regs: 4 });
  v.snapshot({ pc: 0 });
  c.ctx.frame();
  v.patch({ op: "step" });
  c.ctx.frame();
  const m = c.msgs();
  assert.deepEqual(m.map((x) => x.$adv), ["view", "snapshot", "frame", "patch", "frame"]);
  assert.deepEqual(m[0], { $adv: "view", id: "vm", kind: "asm", props: { regs: 4 } });
  assert.deepEqual(m[1].data, { pc: 0 });
  assert.deepEqual(m[3].ops, [{ op: "step" }]);
});

test("v2: every view kind snapshots its shadow", () => {
  const c = capture(2);
  const t = c.ctx.tree("t", [{ id: "r", label: "root" }]);
  t.addNode("c", "child", "r");
  t.addNode("d", "grand", "c");
  t.remove("c");
  const gr = c.ctx.graph("gr").directed();
  gr.addNode("a", "A", { x: 1, y: 2 });
  gr.addNode("b");
  gr.addEdge("a", "b", "w");
  const code = c.ctx.code("prog", ["inc a", "jmp 0"]);
  code.pc(1);
  code.annotate(0, "hot");
  const mem = c.ctx.memory("mem", [0, 0], 10).radix(16);
  mem.set(13, 7);
  const s = c.ctx.series("s");
  s.push("b", 1);
  s.push("a", 2.5);
  const tx = c.ctx.text("tx", "x");
  tx.append("y");
  c.ctx.frame();
  const snaps = Object.fromEntries(
    c
      .msgs()
      .filter((m) => m.$adv === "snapshot")
      .map((m) => [m.id, m.data]),
  );
  assert.deepEqual(snaps.t, { nodes: [{ id: "r", label: "root" }] });
  assert.deepEqual(snaps.gr, { nodes: [{ id: "a", label: "A", x: 1, y: 2 }, { id: "b" }], edges: [{ from: "a", to: "b", label: "w" }] });
  assert.deepEqual(snaps.prog, { lines: ["inc a", "jmp 0"], pc: 1 });
  assert.deepEqual(snaps.mem, { cells: [0, 0, 0, 7], base: 10 });
  assert.deepEqual(snaps.s, { series: { a: [2.5], b: [1] } });
  assert.deepEqual(snaps.tx, { text: "xy" });
  const views = c.msgs().filter((m) => m.$adv === "view");
  assert.deepEqual(views.find((v) => v.id === "gr").props, { directed: true });
  assert.deepEqual(views.find((v) => v.id === "mem").props, { radix: 16 });
  const annot = c.msgs().find((m) => m.$adv === "patch" && m.id === "prog");
  assert.deepEqual(annot.ops, [{ op: "annotate", line: 0, text: "hot" }]);
});

// ---------------------------------------------------------------- verbosity 3

test("v3: consecutive ops coalesce per view, in order", () => {
  const c = capture(3);
  const a = c.ctx.array("a", [1, 2]);
  const m = c.ctx.map("m").sorted();
  a.push(3);
  a.swap(0, 1);
  m.set("k", "v");
  a.pointer("lo", 0);
  const msgs = c.msgs();
  assert.deepEqual(msgs.map((x) => x.$adv), ["view", "snapshot", "view", "snapshot", "patch", "patch", "patch"]);
  assert.deepEqual(msgs[3], { $adv: "snapshot", id: "m", data: { entries: [] } });
  assert.deepEqual(msgs[4], { $adv: "patch", id: "a", ops: [{ op: "push", v: 3 }, { op: "swap", i: 0, j: 1 }] });
  assert.deepEqual(msgs[6].ops, [{ op: "pointer", name: "lo", i: 0 }]);
});

test("v3: many patches are coalesced 1024 per line and fast", () => {
  const c = capture(3);
  const g = new kit.Grid(100, 100, 0);
  g.show(c.ctx, "g");
  const t = performance.now();
  for (let i = 0; i < 200_000; i++) g.set(i % 100, Math.floor(i / 100) % 100, i % 10);
  const text = c.text();
  const el = performance.now() - t;
  const lines = text.split("\n").filter((l) => l !== "");
  assert.ok(lines.length < 200 + 10, `${lines.length} lines`);
  assert.ok(el < 5000, `took ${el} ms`);
  let ops = 0;
  for (const l of lines.slice(2)) ops += JSON.parse(l).ops.length; // every line parses
  assert.equal(ops, 200_000);
});

// ---------------------------------------------------------------- kit instrumentation

test("Grid.show auto-patches; clones are unlinked; inert below 2", () => {
  const c = capture(3);
  const g = kit.grid("ab\ncd\n");
  g.show(c.ctx, "g", "Title");
  g.set(1, 0, "X");
  const cl = g.clone();
  cl.set(0, 0, "Y");
  const m = c.msgs();
  assert.deepEqual(m[0], { $adv: "view", id: "g", kind: "grid", title: "Title" });
  assert.deepEqual(m[m.length - 1], { $adv: "patch", id: "g", ops: [{ op: "set", x: 1, y: 0, v: "X" }] });

  const q = capture(1);
  const h = kit.grid("ab\n");
  assert.equal(h.show(q.ctx, "g").enabled, false);
  h.set(0, 0, "z");
  assert.equal(q.text(), "");
});

test("digit grids snapshot as cells", () => {
  const c = capture(2);
  kit.digitGrid("1x\n").show(c.ctx, "d");
  assert.deepEqual(c.msgs()[1].data, { cells: [["1", "-1"]] });
});

test("bfs viz: one frame per layer, then the path", () => {
  const c = capture(2);
  const g = kit.grid("S..\n.#.\n..E\n");
  g.show(c.ctx, "map");
  const goal = g.find("E")!;
  const r = kit.bfs(g.find("S")!, (p) => g.neighbors4(p).filter((q) => g.get(q) !== "#"), (p) => p.equals(goal), { viz: [c.ctx, "map"] });
  assert.equal(r.goalDist, 4);
  const m = c.msgs();
  assert.deepEqual(
    m.filter((x) => x.$adv === "frame").map((x) => x.label),
    ["bfs depth 0", "bfs depth 1", "bfs depth 2", "bfs depth 3", "bfs depth 4", "path"],
  );
  const last = m.filter((x) => x.$adv === "patch").pop();
  assert.ok(last.ops.some((o: any) => o.style === "path" && o.cells.length === 5));
});

test("dijkstra viz frames every N pops; missing view warns and stays inert", () => {
  const c = capture(2);
  const g = kit.digitGrid("123\n456\n");
  g.show(c.ctx, "d");
  kit.dijkstra(new kit.Point(0, 0), (p) => g.neighbors4(p).map((q) => [q, g.get(q)!] as const), { viz: { ctx: c.ctx, view: "d", every: 2 } });
  const frames = c.msgs().filter((x) => x.$adv === "frame").map((x) => x.label);
  assert.deepEqual(frames, ["pop 2", "pop 4", "pop 6", "done"]);

  const w = capture(2);
  kit.bfs(0, (n) => (n < 3 ? [n + 1] : []), { viz: [w.ctx, "nope"] });
  assert.deepEqual(w.kinds(), ["log"]);
});

// ---------------------------------------------------------------- run modes and exit codes

test("run: async parts are awaited", async () => {
  const r = await runCapture(["--format", "ndjson"], "", async () => {
    await new Promise((res) => setTimeout(res, 5));
    return 42;
  });
  assert.equal(r.code, 0);
  assert.match(r.out, /"answer","value":"42"/);
});

test("run: exit codes", async () => {
  const nd = ["--format", "ndjson"];
  const missing = await runCapture([...nd, "--part", "2"], "", () => 1, null);
  assert.equal(missing.code, EXIT.NOT_IMPLEMENTED);
  assert.match(missing.out, /"error","msg":"part 2 is not implemented yet"/);

  const t = await runCapture(nd, "", () => todo());
  assert.equal(t.code, EXIT.NOT_IMPLEMENTED);
  assert.match(t.out, /part 1 is not implemented yet \(not implemented at /);

  const undef = await runCapture(nd, "", () => undefined);
  assert.equal(undef.code, EXIT.ERROR);

  const rejected = await runCapture(nd, "", async () => {
    throw new TypeError("nope");
  });
  assert.equal(rejected.code, EXIT.ERROR);
  assert.match(rejected.out, /TypeError: nope/);

  const usage = await runCapture(["--part", "3"], "", () => 1);
  assert.equal(usage.code, EXIT.USAGE);
  const bad = await runCapture(["--year", "x"], "", () => 1);
  assert.deepEqual([bad.code, bad.out], [EXIT.USAGE, ""]);
  assert.match(bad.err, /invalid value "x" for --year/);
});

test("run: console.* is captured as log messages in ndjson and sent to stderr in plain", async () => {
  const p = () => {
    console.log("from console", 3);
    console.warn("w");
    return 1;
  };
  const nd = await runCapture(["--format", "ndjson"], "", p);
  assert.match(nd.out, /\{"\$adv":"log","level":"info","msg":"from console 3"\}\n\{"\$adv":"log","level":"warn","msg":"w"\}/);
  const plain = await runCapture([], "", p);
  assert.deepEqual([plain.out, plain.err], ["1\n", "from console 3\n[warn] w\n"]);
});

test("run: BOM stripped from stdin", async () => {
  const r = await runCapture([], "﻿12\n", (inp: Input) => inp.lines()[0]);
  assert.equal(r.out, "12\n");
});
