/**
 * adv TypeScript SDK: the protocol layer (crates/adv-protocol/GUIDE.md).
 *
 * ```ts
 * import { run, type Input, type Ctx } from "../../sdk/typescript/adv.ts";
 *
 * function part1(input: Input, ctx: Ctx) {
 *   const g = input.grid();
 *   g.show(ctx, "map", { title: "Map" });   // a grid view; g.set() patches it automatically
 *   ctx.log("size", g.width, g.height);
 *   return g.count("#");
 * }
 * run(part1, null);
 * ```
 *
 * Runs on Node >= 23.6 with native type stripping (erasable syntax only, no dependencies). The
 * kit utility library is `kit.ts`, next to this file.
 *
 * Output gating (identical to the Rust and Go SDKs):
 *  - 0: answer only;  1: + log / progress / value;  2: + views, snapshots at frames, layout;
 *  - 3: + every patch. Plain format (a human run) caps the effective verbosity at 1, logs go to
 *    stderr and stdout carries only the answer.
 */

import * as fs from "node:fs";
import { format as utilFormat, inspect } from "node:util";
import * as kit from "./kit.ts";
import type { Grid, Point } from "./kit.ts";

/** Protocol version sent in `hello`. */
export const PROTOCOL_VERSION = 1;
/** SDK id sent in `hello`. */
export const SDK_NAME = "typescript/0.1";

/** Exit codes used by {@link run} (same meanings as the Rust SDK; see GUIDE.md). */
export const EXIT = {
  OK: 0,
  /** The part threw, or returned `undefined`/`null`. */
  ERROR: 1,
  /** Bad invocation: unparseable flag value or unknown part. */
  USAGE: 2,
  /** The part is missing (`null`) or threw {@link NotImplementedError} (see {@link todo}). */
  NOT_IMPLEMENTED: 3,
} as const;

// ------------------------------------------------------------------------------------------
// Invocation

export type Format = "plain" | "ndjson";
export type InputKind = "sample" | "real";

/** How the solution was invoked (flags, then `ADV_*` env vars; see invocation.rs). */
export interface Invocation {
  event: string;
  /** Puzzle set (AoC: year); 0 = unknown (manual run). */
  year: number;
  /** Puzzle within the set (AoC: day); 0 = unknown (manual run). */
  day: number;
  part: number;
  verbosity: number;
  format: Format;
  input: InputKind;
}

/** A flag (or its env var) has a value that cannot be parsed. */
export class InvocationError extends Error {
  readonly flag: string;
  readonly value: string;
  constructor(flag: string, value: string) {
    super(`invalid value ${JSON.stringify(value)} for --${flag}`);
    this.name = "InvocationError";
    this.flag = flag;
    this.value = value;
  }
}

/**
 * Parse an invocation exactly like `Invocation::parse` in invocation.rs: `--flag value` or
 * `--flag=value`, the last occurrence wins, a trailing `--flag` without a value counts as absent,
 * unknown flags are ignored, and `ADV_<FLAG>` is the fallback. `--year`/`--day` default to 0.
 */
export function parseInvocation(args: readonly string[], env: (key: string) => string | undefined): Invocation {
  const get = (flag: string): string | undefined => {
    const long = `--${flag}`;
    const eq = `--${flag}=`;
    let found: string | undefined;
    for (let i = 0; i < args.length; i++) {
      const a = args[i];
      if (a === long) {
        found = args[i + 1];
        i++;
      } else if (a.startsWith(eq)) {
        found = a.slice(eq.length);
      }
    }
    return found ?? env(`ADV_${flag.toUpperCase()}`);
  };
  const num = (flag: string, def: number, max: number): number => {
    const v = get(flag);
    if (v === undefined) return def;
    const t = v.trim();
    if (!/^\+?\d+$/.test(t)) throw new InvocationError(flag, v);
    const n = Number(t);
    if (!Number.isSafeInteger(n) || n > max) throw new InvocationError(flag, v);
    return n;
  };
  const year = num("year", 0, 0xffffffff);
  const day = num("day", 0, 0xffffffff);
  const part = num("part", 1, 255);
  const verbosity = num("verbosity", 0, 255);
  const f = get("format");
  let format: Format;
  if (f === undefined || f === "plain") format = "plain";
  else if (f === "ndjson") format = "ndjson";
  else throw new InvocationError("format", f);
  const k = get("input");
  let input: InputKind;
  if (k === undefined || k === "real") input = "real";
  else if (k === "sample") input = "sample";
  else throw new InvocationError("input", k);
  return { event: get("event") ?? "aoc", year, day, part, verbosity, format, input };
}

// ------------------------------------------------------------------------------------------
// Errors a part can throw

/** Thrown by {@link todo}; reported as "part N is not implemented yet" with exit code 3. */
export class NotImplementedError extends Error {
  constructor(msg = "not implemented") {
    super(msg);
    this.name = "NotImplementedError";
  }
}

/** Mark a part as unfinished: `function part2() { return todo(); }`. */
export function todo(msg?: string): never {
  throw new NotImplementedError(msg);
}

// ------------------------------------------------------------------------------------------
// JSON helpers

function bigintReplacer(_k: string, v: unknown): unknown {
  return typeof v === "bigint" ? (JSON as any).rawJSON(v.toString()) : v;
}

/** JSON-encode a value: bigints become exact JSON numbers, `undefined` becomes `null`. */
export function encodeJSON(v: unknown): string {
  let s: string | undefined;
  try {
    s = JSON.stringify(v);
  } catch {
    try {
      s = JSON.stringify(v, bigintReplacer);
    } catch {
      s = JSON.stringify(String(v));
    }
  }
  return s ?? "null";
}

/** Top-level conversion for user values: Map → object, Set → array. */
function jsonValue(v: unknown): unknown {
  if (v instanceof Map) return Object.fromEntries([...v].map(([k, x]) => [String(k), x]));
  if (v instanceof Set) return [...v];
  return v;
}

const str = (v: unknown): string => (typeof v === "string" ? v : String(v));

// ------------------------------------------------------------------------------------------
// Output plumbing

/** A sink for output text. */
export type Writer = (text: string) => void;

const sleepCell = new Int32Array(new SharedArrayBuffer(4));

/** Write a string fully to a file descriptor, synchronously (retries EAGAIN on non-blocking pipes). */
export function writeFdSync(fd: number, text: string): void {
  const buf = Buffer.from(text, "utf8");
  let off = 0;
  while (off < buf.length) {
    try {
      off += fs.writeSync(fd, buf, off, buf.length - off);
    } catch (e) {
      if ((e as NodeJS.ErrnoException).code === "EAGAIN") {
        Atomics.wait(sleepCell, 0, 0, 1);
        continue;
      }
      throw e;
    }
  }
}

const FLUSH_INTERVAL_MS = 50;
const PROGRESS_INTERVAL_MS = 20;
const BUFFER_LIMIT = 64 * 1024;
const MAX_OPS_PER_LINE = 1024;

const DATA = 0;
const DECO = 1;
type Change = typeof DATA | typeof DECO;

/** Op objects are plain JSON objects with an `op` field (adv_protocol::views). */
export type Op = { op: string; [k: string]: unknown };

/** Per-view mirror of the viewer's state (needed at verbosity 2 to re-send snapshots). */
interface Shadow {
  apply(op: Op): Change;
  /** Snapshot data, or `undefined` when there is none (a custom view before its first snapshot). */
  data(): unknown;
  /** Ops that re-create the decorations (see Rust `Shadow::decorations`). */
  decorations(afterSnapshot: boolean): Op[];
  /** Drop decorations (an explicit snapshot resets them in the viewer). */
  reset(): void;
}

/** One declared view. */
class Slot {
  id: string;
  idJson: string;
  kind: string;
  title: string | undefined;
  props: Record<string, unknown> | undefined;
  shadow: Shadow;
  declared = false;
  dataDirty = false;
  decoDirty = false;
  constructor(id: string, kind: string, shadow: Shadow) {
    this.id = id;
    this.idJson = JSON.stringify(id);
    this.kind = kind;
    this.shadow = shadow;
  }
}

/**
 * The shared output handle behind a {@link Ctx}: buffering, gating, lazy view declaration,
 * patch coalescing and the verbosity-2 snapshot-on-frame logic. One per run.
 */
export class Emitter {
  readonly verbosity: number;
  readonly ndjson: boolean;
  readonly viewsOn: boolean;
  readonly patchesOn: boolean;
  private out: Writer;
  private err: Writer;
  private buf = "";
  private broken = false;
  private lastFlush = performance.now();
  private lastProgress = -Infinity;
  private pendingProgress: string | null = null;
  private slots: Slot[] = [];
  private byId = new Map<string, Slot>();
  private pendingDecl = false;
  private openPatch: Slot | null = null;
  private openOps = 0;

  constructor(verbosity: number, format: Format, out: Writer, err: Writer) {
    this.ndjson = format === "ndjson";
    let v = Math.max(0, Math.min(3, Math.trunc(verbosity) || 0));
    if (!this.ndjson) v = Math.min(v, 1);
    this.verbosity = v;
    this.viewsOn = this.ndjson && v >= 2;
    this.patchesOn = this.ndjson && v >= 3;
    this.out = out;
    this.err = err;
  }

  // ---- raw output

  private put(s: string): void {
    this.buf += s;
    if (this.buf.length >= BUFFER_LIMIT) this.flushNow();
  }

  /** Write everything buffered to the output now. */
  flushNow(): void {
    this.lastFlush = performance.now();
    if (this.buf.length === 0) return;
    const b = this.buf;
    this.buf = "";
    if (this.broken) return;
    try {
      this.out(b);
    } catch {
      this.broken = true; // the companion closed the pipe: stop output silently
    }
  }

  private maybeFlush(): void {
    if (performance.now() - this.lastFlush >= FLUSH_INTERVAL_MS) this.flushNow();
  }

  private closePatch(): void {
    if (this.openPatch !== null) {
      this.openPatch = null;
      this.put("]}\n");
    }
  }

  /** Prepare for a complete message line. */
  private begin(): void {
    this.closePatch();
    if (this.pendingDecl) this.declarePending();
  }

  private line(json: string): void {
    this.begin();
    this.put(json + "\n");
    this.maybeFlush();
  }

  /** Write a raw protocol message object (ndjson only, ungated). */
  send(msg: Record<string, unknown>): void {
    if (this.ndjson) this.line(encodeJSON(msg));
  }

  /** Declare pending views, close any open patch line and flush. */
  flush(): void {
    if (this.viewsOn) this.begin();
    else this.closePatch();
    this.flushNow();
  }

  private errLine(s: string): void {
    try {
      this.err(s + "\n");
    } catch {
      /* ignore */
    }
  }

  // ---- messages

  hello(sdk: string = SDK_NAME): void {
    if (this.ndjson) this.line(`{"$adv":"hello","protocol":${PROTOCOL_VERSION},"sdk":${JSON.stringify(sdk)}}`);
  }

  /** Ungated log (used for console.* redirection). */
  rawLog(level: string, msg: string): void {
    if (this.ndjson) this.line(`{"$adv":"log","level":"${level}","msg":${JSON.stringify(msg)}}`);
    else this.errLine(level === "info" ? msg : `[${level}] ${msg}`);
  }

  log(level: string, msg: string): void {
    if (this.verbosity >= 1) this.rawLog(level, msg);
  }

  progress(done: number, total: number | undefined, label: string | undefined): void {
    if (this.verbosity < 1 || !this.ndjson) return;
    let m = `{"$adv":"progress","done":${Math.max(0, Math.trunc(done))}`;
    if (total !== undefined && total !== null && total >= 0) m += `,"total":${Math.trunc(total)}`;
    if (label) m += `,"label":${JSON.stringify(label)}`;
    m += "}";
    const now = performance.now();
    const last = total !== undefined && total !== null && total >= 0 && done >= total;
    if (last || now - this.lastProgress >= PROGRESS_INTERVAL_MS) {
      this.lastProgress = now;
      this.pendingProgress = null;
      this.line(m);
    } else {
      this.pendingProgress = m; // the latest value is delivered at the next frame / exit
    }
  }

  private flushProgress(): void {
    if (this.pendingProgress !== null) {
      const m = this.pendingProgress;
      this.pendingProgress = null;
      this.line(m);
    }
  }

  value(name: string, v: unknown): void {
    if (this.verbosity < 1) return;
    if (this.ndjson) this.line(`{"$adv":"value","name":${JSON.stringify(name)},"value":${encodeJSON(jsonValue(v))}}`);
    else this.errLine(`${name} = ${typeof v === "string" ? v : inspect(v, { depth: 4, breakLength: Infinity })}`);
  }

  frame(label: string | undefined): void {
    if (!this.viewsOn) return;
    this.flushProgress();
    this.syncDirty();
    this.line(label ? `{"$adv":"frame","label":${JSON.stringify(label)}}` : `{"$adv":"frame"}`);
  }

  layout(root: LayoutNode): void {
    if (this.viewsOn) this.line(`{"$adv":"layout","root":${encodeJSON(root)}}`);
  }

  answer(value: string): void {
    this.flushProgress();
    if (this.ndjson) this.line(`{"$adv":"answer","value":${JSON.stringify(value)}}`);
    else {
      this.closePatch();
      this.put(value + "\n");
    }
    this.flushNow();
  }

  error(msg: string, detail?: string): void {
    if (this.ndjson) this.line(`{"$adv":"error","msg":${JSON.stringify(msg)}}`);
    this.flush();
    this.errLine(`error: ${msg}`);
    if (detail) this.errLine(detail);
  }

  // ---- views

  /** Declare (or re-declare) a view; `null` when views are disabled. */
  declare(id: string, kind: string, shadow: Shadow): Slot | null {
    if (!this.viewsOn) return null;
    const slot = new Slot(id, kind, shadow);
    const old = this.byId.get(id);
    if (old !== undefined) {
      if (this.openPatch === old) this.closePatch();
      this.slots[this.slots.indexOf(old)] = slot;
    } else {
      this.slots.push(slot);
    }
    this.byId.set(id, slot);
    this.pendingDecl = true;
    return slot;
  }

  /** Change title/props; the view is re-declared (with a snapshot) before the next output. */
  setMeta(slot: Slot, f: (s: Slot) => void): void {
    if (this.openPatch === slot) this.closePatch();
    f(slot);
    slot.declared = false;
    this.pendingDecl = true;
  }

  lookup(id: string): Slot | undefined {
    return this.byId.get(id);
  }

  /** Apply an op: mirror it, then emit it (v3) or mark the view dirty (v2). */
  op(slot: Slot, op: Op): void {
    if (this.pendingDecl) {
      this.closePatch();
      this.declarePending();
    }
    if (this.patchesOn) {
      this.writeOp(slot, encodeJSON(op));
      if (!(slot.shadow instanceof CustomShadow)) slot.shadow.apply(op);
    } else if (slot.shadow.apply(op) === DATA) slot.dataDirty = true;
    else slot.decoDirty = true;
  }

  /** Replace a view's whole state (an explicit snapshot). */
  replace(slot: Slot, set: () => void): void {
    if (this.openPatch === slot) this.closePatch();
    set();
    slot.shadow.reset();
    if (!slot.declared) return; // the pending declaration carries the new snapshot
    if (this.patchesOn) {
      this.begin();
      this.writeSnapshot(slot);
      this.maybeFlush();
    } else slot.dataDirty = true;
  }

  /** End of a run: declare pending views and sync views changed since the last frame (no frame). */
  finish(): void {
    this.flushProgress();
    if (this.viewsOn) this.syncDirty();
    this.closePatch();
  }

  private declarePending(): void {
    this.pendingDecl = false;
    for (const s of this.slots) {
      if (s.declared) continue;
      s.declared = true;
      s.dataDirty = false;
      s.decoDirty = false;
      let m = `{"$adv":"view","id":${s.idJson},"kind":${JSON.stringify(s.kind)}`;
      if (s.title !== undefined) m += `,"title":${JSON.stringify(s.title)}`;
      if (s.props !== undefined) m += `,"props":${encodeJSON(s.props)}`;
      this.put(m + "}\n");
      if (s.shadow.data() !== undefined) this.writeSnapshot(s);
    }
  }

  private writeSnapshot(s: Slot): void {
    this.put(`{"$adv":"snapshot","id":${s.idJson},"data":${encodeJSON(s.shadow.data())}}\n`);
    this.writePatchLine(s, s.shadow.decorations(true));
  }

  private writePatchLine(s: Slot, ops: unknown[]): void {
    if (ops.length === 0) return;
    this.put(`{"$adv":"patch","id":${s.idJson},"ops":[${ops.map(encodeJSON).join(",")}]}\n`);
  }

  private writeOp(s: Slot, op: string): void {
    if (this.openPatch !== s || this.openOps >= MAX_OPS_PER_LINE) {
      this.begin();
      this.put(`{"$adv":"patch","id":${s.idJson},"ops":[${op}`);
      this.openPatch = s;
      this.openOps = 1;
    } else {
      this.put("," + op);
      this.openOps++;
    }
    if (this.openOps >= MAX_OPS_PER_LINE) {
      this.closePatch();
      this.maybeFlush();
    }
  }

  /** v2: turn dirty mirrors into snapshots / decoration patches. */
  private syncDirty(): void {
    this.begin();
    for (const s of this.slots) {
      if (!s.declared || !(s.dataDirty || s.decoDirty)) continue;
      const data = s.dataDirty;
      s.dataDirty = s.decoDirty = false;
      const sh = s.shadow;
      if (sh instanceof CustomShadow) {
        const pending = sh.pending;
        sh.pending = [];
        if (data && sh.value !== undefined) this.writeSnapshot(s);
        this.writePatchLine(s, pending);
        continue;
      }
      if (data) this.writeSnapshot(s);
      else this.writePatchLine(s, sh.decorations(false));
    }
  }
}

// ------------------------------------------------------------------------------------------
// Shadows (verbosity >= 2 mirrors)

/** A position: a kit Point, an `{x, y}` object or an `[x, y]` pair. */
export type Pos = { readonly x: number; readonly y: number } | readonly [number, number];
const posX = (p: Pos): number => ((p as any).x ?? (p as readonly number[])[0]) as number;
const posY = (p: Pos): number => ((p as any).y ?? (p as readonly number[])[1]) as number;

const cmpNum = (a: number, b: number) => a - b;
const cmpStr = (a: string, b: string) => (a < b ? -1 : a > b ? 1 : 0);
const cmpPair = (a: readonly [number, number], b: readonly [number, number]) => a[0] - b[0] || a[1] - b[1];

/** Highlight model: the latest style per target (like the Rust SDK). */
class Marks<K> {
  private m = new Map<string | number, { t: K; s: string }>();
  add(key: string | number, t: K, style: string): void {
    this.m.set(key, { t, s: style });
  }
  clear(style: unknown): void {
    if (style === undefined || style === null) this.m.clear();
    else for (const [k, v] of this.m) if (v.s === style) this.m.delete(k);
  }
  /** `[style, sorted targets]`, sorted by style name. */
  groups(cmp: (a: K, b: K) => number): [string, K[]][] {
    const by = new Map<string, K[]>();
    for (const { t, s } of this.m.values()) {
      let l = by.get(s);
      if (l === undefined) by.set(s, (l = []));
      l.push(t);
    }
    return [...by].sort((a, b) => cmpStr(a[0], b[0])).map(([s, ts]) => [s, ts.sort(cmp)]);
  }
  get size(): number {
    return this.m.size;
  }
}

const clearOp = (): Op => ({ op: "clear_highlight" });

function isOneChar(s: string): boolean {
  if (s.length === 1) return true;
  if (s.length === 2) {
    const c = s.charCodeAt(0);
    return c >= 0xd800 && c <= 0xdbff;
  }
  return false;
}

class GridShadow implements Shadow {
  w: number;
  h: number;
  cells: string[];
  marks = new Marks<[number, number]>();
  markers = new Map<string, Op>();
  constructor(rows: string[][]) {
    this.h = rows.length;
    this.w = rows.reduce((m, r) => Math.max(m, r.length), 0);
    this.cells = new Array(this.w * this.h);
    for (let y = 0; y < this.h; y++) for (let x = 0; x < this.w; x++) this.cells[y * this.w + x] = rows[y][x] ?? " ";
  }
  private setCell(x: number, y: number, v: string): void {
    if (x >= 0 && y >= 0 && x < this.w && y < this.h) this.cells[y * this.w + x] = v;
  }
  apply(op: Op): Change {
    switch (op.op) {
      case "set":
        this.setCell(op.x as number, op.y as number, op.v as string);
        return DATA;
      case "set_many":
        for (const [x, y, v] of op.cells as [number, number, string][]) this.setCell(x, y, v);
        return DATA;
      case "fill":
        this.cells.fill(op.v as string);
        return DATA;
      case "resize": {
        const w = op.width as number;
        const h = op.height as number;
        const fill = (op.fill as string | undefined) ?? " ";
        const cells: string[] = new Array(w * h);
        for (let y = 0; y < h; y++)
          for (let x = 0; x < w; x++) cells[y * w + x] = x < this.w && y < this.h ? this.cells[y * this.w + x] : fill;
        this.w = w;
        this.h = h;
        this.cells = cells;
        return DATA;
      }
      case "highlight":
        for (const [x, y] of op.cells as [number, number][]) this.marks.add(`${x},${y}`, [x, y], op.style as string);
        return DECO;
      case "clear_highlight":
        this.marks.clear(op.style);
        return DECO;
      case "marker":
        this.markers.set(`${op.x},${op.y}`, op);
        return DECO;
      case "clear_markers":
        this.markers.clear();
        return DECO;
    }
    return DATA;
  }
  data(): unknown {
    const rows: string[][] = [];
    let single = true;
    for (let y = 0; y < this.h; y++) {
      const r = this.cells.slice(y * this.w, (y + 1) * this.w);
      if (single && !r.every(isOneChar)) single = false;
      rows.push(r);
    }
    return single ? { rows: rows.map((r) => r.join("")) } : { cells: rows };
  }
  decorations(after: boolean): Op[] {
    const ops: Op[] = [];
    if (!after) ops.push(clearOp(), { op: "clear_markers" });
    for (const [style, cells] of this.marks.groups(cmpPair)) ops.push({ op: "highlight", cells, style });
    const ms = [...this.markers.values()].sort((a, b) => (a.x as number) - (b.x as number) || (a.y as number) - (b.y as number));
    ops.push(...ms);
    return ops;
  }
  reset(): void {
    this.marks = new Marks();
    this.markers.clear();
  }
}

class ArrayShadow implements Shadow {
  items: unknown[];
  marks = new Marks<number>();
  pointers = new Map<string, number>();
  constructor(items: unknown[]) {
    this.items = items;
  }
  apply(op: Op): Change {
    const a = this.items;
    const i = op.i as number;
    switch (op.op) {
      case "set":
        if (i >= 0 && i < a.length) a[i] = op.v;
        return DATA;
      case "push":
        a.push(op.v);
        return DATA;
      case "pop":
        a.pop();
        return DATA;
      case "insert":
        if (i >= 0 && i <= a.length) a.splice(i, 0, op.v);
        return DATA;
      case "remove":
        if (i >= 0 && i < a.length) a.splice(i, 1);
        return DATA;
      case "swap": {
        const j = op.j as number;
        if (i >= 0 && j >= 0 && i < a.length && j < a.length) [a[i], a[j]] = [a[j], a[i]];
        return DATA;
      }
      case "pointer":
        if (op.i === null || op.i === undefined) this.pointers.delete(op.name as string);
        else this.pointers.set(op.name as string, i);
        return DATA; // pointers are re-sent after the snapshot
      case "highlight":
        for (const k of op.indices as number[]) this.marks.add(k, k, op.style as string);
        return DECO;
      case "clear_highlight":
        this.marks.clear(op.style);
        return DECO;
    }
    return DATA;
  }
  data(): unknown {
    return { items: this.items };
  }
  decorations(after: boolean): Op[] {
    const ops: Op[] = [];
    if (!after) ops.push(clearOp());
    else for (const [name, i] of this.pointers) ops.push({ op: "pointer", name, i });
    for (const [style, indices] of this.marks.groups(cmpNum)) ops.push({ op: "highlight", indices, style });
    return ops;
  }
  reset(): void {
    this.marks = new Marks();
    this.pointers.clear();
  }
}

class MapShadow implements Shadow {
  entries: Map<string, unknown>;
  marks = new Marks<string>();
  constructor(entries: Map<string, unknown>) {
    this.entries = entries;
  }
  apply(op: Op): Change {
    switch (op.op) {
      case "set":
        this.entries.set(op.k as string, op.v);
        return DATA;
      case "del":
        this.entries.delete(op.k as string);
        return DATA;
      case "clear":
        this.entries.clear();
        return DATA;
      case "highlight":
        for (const k of op.keys as string[]) this.marks.add(k, k, op.style as string);
        return DECO;
      case "clear_highlight":
        this.marks.clear(op.style);
        return DECO;
    }
    return DATA;
  }
  data(): unknown {
    return { entries: [...this.entries] };
  }
  decorations(after: boolean): Op[] {
    const ops: Op[] = after ? [] : [clearOp()];
    for (const [style, keys] of this.marks.groups(cmpStr)) ops.push({ op: "highlight", keys, style });
    return ops;
  }
  reset(): void {
    this.marks = new Marks();
  }
}

/** A tree view node; `parent` omitted for roots. */
export interface TreeNode {
  id: string;
  label: string;
  parent?: string;
}

const treeNode = (id: string, label: string, parent?: string | null): TreeNode =>
  parent === undefined || parent === null ? { id, label } : { id, label, parent };

class TreeShadow implements Shadow {
  nodes: TreeNode[];
  marks = new Marks<string>();
  constructor(nodes: TreeNode[]) {
    this.nodes = nodes;
  }
  apply(op: Op): Change {
    switch (op.op) {
      case "add_node":
        this.nodes.push(treeNode(op.id as string, op.label as string, op.parent as string | undefined));
        return DATA;
      case "set_label":
        for (const n of this.nodes) if (n.id === op.id) n.label = op.label as string;
        return DATA;
      case "remove": {
        const gone = new Set([op.id as string]);
        for (let changed = true; changed; ) {
          changed = false;
          for (const n of this.nodes)
            if (!gone.has(n.id) && n.parent !== undefined && gone.has(n.parent)) {
              gone.add(n.id);
              changed = true;
            }
        }
        this.nodes = this.nodes.filter((n) => !gone.has(n.id));
        return DATA;
      }
      case "highlight":
        for (const k of op.ids as string[]) this.marks.add(k, k, op.style as string);
        return DECO;
      case "clear_highlight":
        this.marks.clear(op.style);
        return DECO;
    }
    return DATA;
  }
  data(): unknown {
    return { nodes: this.nodes };
  }
  decorations(after: boolean): Op[] {
    const ops: Op[] = after ? [] : [clearOp()];
    for (const [style, ids] of this.marks.groups(cmpStr)) ops.push({ op: "highlight", ids, style });
    return ops;
  }
  reset(): void {
    this.marks = new Marks();
  }
}

/** A graph view node; `x`/`y` are an optional fixed position. */
export interface GraphNode {
  id: string;
  label?: string;
  x?: number;
  y?: number;
}
/** A graph view edge. */
export interface GraphEdge {
  from: string;
  to: string;
  label?: string;
}
/** Graph snapshot data. */
export interface GraphData {
  nodes: GraphNode[];
  edges: GraphEdge[];
}

function graphNode(n: GraphNode): GraphNode {
  const o: GraphNode = { id: str(n.id) };
  if (n.label !== undefined && n.label !== null) o.label = str(n.label);
  if (n.x !== undefined && n.x !== null) o.x = n.x;
  if (n.y !== undefined && n.y !== null) o.y = n.y;
  return o;
}
function graphEdge(e: GraphEdge): GraphEdge {
  const o: GraphEdge = { from: str(e.from), to: str(e.to) };
  if (e.label !== undefined && e.label !== null) o.label = str(e.label);
  return o;
}

class GraphShadow implements Shadow {
  nodes: GraphNode[];
  edges: GraphEdge[];
  nodeMarks = new Marks<string>();
  edgeMarks = new Marks<[string, string]>();
  constructor(d: GraphData) {
    this.nodes = d.nodes;
    this.edges = d.edges;
  }
  apply(op: Op): Change {
    switch (op.op) {
      case "add_node":
        this.nodes.push(op.node as GraphNode);
        return DATA;
      case "add_edge":
        this.edges.push(op.edge as GraphEdge);
        return DATA;
      case "remove_node":
        this.nodes = this.nodes.filter((n) => n.id !== op.id);
        this.edges = this.edges.filter((e) => e.from !== op.id && e.to !== op.id);
        return DATA;
      case "remove_edge":
        this.edges = this.edges.filter((e) => e.from !== op.from || e.to !== op.to);
        return DATA;
      case "set_label":
        for (const n of this.nodes) if (n.id === op.id) n.label = op.label as string;
        return DATA;
      case "highlight":
        for (const k of (op.nodes as string[]) ?? []) this.nodeMarks.add(k, k, op.style as string);
        for (const e of (op.edges as [string, string][]) ?? []) this.edgeMarks.add(`${e[0]}\u0000${e[1]}`, e, op.style as string);
        return DECO;
      case "clear_highlight":
        this.nodeMarks.clear(op.style);
        this.edgeMarks.clear(op.style);
        return DECO;
    }
    return DATA;
  }
  data(): unknown {
    return { nodes: this.nodes, edges: this.edges };
  }
  decorations(after: boolean): Op[] {
    const ops: Op[] = after ? [] : [clearOp()];
    const by = new Map<string, { nodes: string[]; edges: [string, string][] }>();
    const at = (s: string) => {
      let g = by.get(s);
      if (g === undefined) by.set(s, (g = { nodes: [], edges: [] }));
      return g;
    };
    for (const [s, n] of this.nodeMarks.groups(cmpStr)) at(s).nodes = n;
    for (const [s, e] of this.edgeMarks.groups((a, b) => cmpStr(a[0], b[0]) || cmpStr(a[1], b[1]))) at(s).edges = e;
    for (const [style, g] of [...by].sort((a, b) => cmpStr(a[0], b[0]))) ops.push({ op: "highlight", nodes: g.nodes, edges: g.edges, style });
    return ops;
  }
  reset(): void {
    this.nodeMarks = new Marks();
    this.edgeMarks = new Marks();
  }
}

class CodeShadow implements Shadow {
  lines: string[];
  pc: number | null;
  notes = new Map<number, string>();
  marks = new Marks<number>();
  constructor(lines: string[], pc: number | null) {
    this.lines = lines;
    this.pc = pc;
  }
  apply(op: Op): Change {
    const l = op.line as number;
    switch (op.op) {
      case "pc":
        this.pc = (op.line as number | null) ?? null;
        return DATA;
      case "edit_line":
        if (l >= 0 && l < this.lines.length) this.lines[l] = op.text as string;
        return DATA;
      case "insert_line":
        if (l >= 0 && l <= this.lines.length) this.lines.splice(l, 0, op.text as string);
        return DATA;
      case "delete_line":
        if (l >= 0 && l < this.lines.length) this.lines.splice(l, 1);
        return DATA;
      case "annotate":
        if (op.text === "") this.notes.delete(l);
        else this.notes.set(l, op.text as string);
        return DATA; // annotations are re-sent after the snapshot
      case "highlight":
        for (const k of op.lines as number[]) this.marks.add(k, k, op.style as string);
        return DECO;
      case "clear_highlight":
        this.marks.clear(op.style);
        return DECO;
    }
    return DATA;
  }
  data(): unknown {
    return this.pc === null ? { lines: this.lines } : { lines: this.lines, pc: this.pc };
  }
  decorations(after: boolean): Op[] {
    const ops: Op[] = [];
    if (!after) ops.push(clearOp());
    else for (const [line, text] of [...this.notes].sort((a, b) => a[0] - b[0])) ops.push({ op: "annotate", line, text });
    for (const [style, lines] of this.marks.groups(cmpNum)) ops.push({ op: "highlight", lines, style });
    return ops;
  }
  reset(): void {
    this.marks = new Marks();
    this.notes.clear();
  }
}

class MemoryShadow implements Shadow {
  cells: number[];
  base: number;
  pointers = new Map<string, number>();
  marks = new Marks<number>();
  constructor(cells: number[], base: number) {
    this.cells = cells;
    this.base = base;
  }
  apply(op: Op): Change {
    switch (op.op) {
      case "set": {
        const addr = op.addr as number;
        if (this.cells.length === 0) this.base = addr;
        if (addr < this.base) {
          this.cells = [...new Array(this.base - addr).fill(0), ...this.cells];
          this.base = addr;
        }
        while (this.cells.length <= addr - this.base) this.cells.push(0);
        this.cells[addr - this.base] = op.v as number;
        return DATA;
      }
      case "pointer":
        if (op.addr === null || op.addr === undefined) this.pointers.delete(op.name as string);
        else this.pointers.set(op.name as string, op.addr as number);
        return DATA;
      case "highlight":
        for (const k of op.addrs as number[]) this.marks.add(k, k, op.style as string);
        return DECO;
      case "clear_highlight":
        this.marks.clear(op.style);
        return DECO;
    }
    return DATA;
  }
  data(): unknown {
    return { cells: this.cells, base: this.base };
  }
  decorations(after: boolean): Op[] {
    const ops: Op[] = [];
    if (!after) ops.push(clearOp());
    else for (const [name, addr] of this.pointers) ops.push({ op: "pointer", name, addr });
    for (const [style, addrs] of this.marks.groups(cmpNum)) ops.push({ op: "highlight", addrs, style });
    return ops;
  }
  reset(): void {
    this.marks = new Marks();
    this.pointers.clear();
  }
}

class SeriesShadow implements Shadow {
  series = new Map<string, number[]>();
  apply(op: Op): Change {
    if (op.op === "push") {
      const name = op.name as string;
      let s = this.series.get(name);
      if (s === undefined) this.series.set(name, (s = []));
      s.push(op.v as number);
    } else if (op.op === "clear") {
      if (op.name === undefined || op.name === null) this.series.clear();
      else this.series.delete(op.name as string);
    }
    return DATA;
  }
  data(): unknown {
    const o: Record<string, number[]> = {};
    for (const k of [...this.series.keys()].sort(cmpStr)) o[k] = this.series.get(k)!;
    return { series: o };
  }
  decorations(): Op[] {
    return [];
  }
  reset(): void {}
}

class TextShadow implements Shadow {
  text: string;
  constructor(text: string) {
    this.text = text;
  }
  apply(op: Op): Change {
    if (op.op === "set") this.text = op.text as string;
    else if (op.op === "append") this.text += op.text as string;
    return DATA;
  }
  data(): unknown {
    return { text: this.text };
  }
  decorations(): Op[] {
    return [];
  }
  reset(): void {}
}

/** Opaque custom-kind data: the latest snapshot, plus ops queued until the next frame (v2). */
class CustomShadow implements Shadow {
  value: unknown = undefined;
  pending: Op[] = [];
  apply(op: Op): Change {
    this.pending.push(op);
    return DECO;
  }
  data(): unknown {
    return this.value;
  }
  decorations(): Op[] {
    return [];
  }
  reset(): void {
    this.pending = [];
  }
}

// ------------------------------------------------------------------------------------------
// View handles

/** Options accepted by every view constructor; kind-specific props are ignored elsewhere. */
export interface ViewOptions {
  title?: string;
  /** Extra props, merged after the typed ones. */
  props?: Record<string, unknown>;
  /** grid: cell value → style or `#rrggbb`. */
  palette?: Record<string, string> | Map<string, string>;
  /** grid: display width per cell (TUI). */
  cellWidth?: number;
  /** grid: show row/column rulers. */
  rulers?: boolean;
  /** map: keep keys sorted. */
  sorted?: boolean;
  /** graph: draw edges as arrows. */
  directed?: boolean;
  /** memory: display radix (10 or 16). */
  radix?: number;
  /** memory: cells per display row. */
  rowWidth?: number;
}

function propsOf(o: ViewOptions | undefined): Record<string, unknown> | undefined {
  if (o === undefined) return undefined;
  const p: Record<string, unknown> = {};
  if (o.palette !== undefined) p.palette = o.palette instanceof Map ? Object.fromEntries(o.palette) : o.palette;
  if (o.cellWidth !== undefined) p.cell_width = o.cellWidth;
  if (o.rulers !== undefined) p.rulers = o.rulers;
  if (o.sorted !== undefined) p.sorted = o.sorted;
  if (o.directed !== undefined) p.directed = o.directed;
  if (o.radix !== undefined) p.radix = o.radix;
  if (o.rowWidth !== undefined) p.width = o.rowWidth;
  if (o.props !== undefined) Object.assign(p, o.props);
  return Object.keys(p).length > 0 ? p : undefined;
}

/**
 * Base of every view handle. Below verbosity 2 a handle is inert: every method returns after
 * one null check without converting its arguments.
 */
export class View {
  protected em: Emitter;
  protected slot: Slot | null;
  /** @internal */
  constructor(em: Emitter, slot: Slot | null, opts?: ViewOptions) {
    this.em = em;
    this.slot = slot;
    if (slot !== null && opts !== undefined) {
      slot.title = opts.title;
      slot.props = propsOf(opts);
    }
  }
  /** True when the view is live (verbosity >= 2). Use it to skip building expensive arguments. */
  get enabled(): boolean {
    return this.slot !== null;
  }
  /** The view id (`undefined` when disabled). */
  get id(): string | undefined {
    return this.slot?.id;
  }
  /** Set the title (re-declares the view if it was already sent). */
  title(title: string): this {
    if (this.slot !== null) this.em.setMeta(this.slot, (s) => (s.title = title));
    return this;
  }
  /** Set one props key (re-declares the view if it was already sent). */
  prop(key: string, value: unknown): this {
    if (this.slot !== null) this.em.setMeta(this.slot, (s) => ((s.props ??= {})[key] = value));
    return this;
  }
  /** Send a raw op (it must match the kind's schema in adv_protocol::views). */
  op(op: Op): void {
    if (this.slot !== null) this.em.op(this.slot, op);
  }
}

const cellsOfPos = (cells: Iterable<Pos>): [number, number][] => Array.from(cells, (p) => [posX(p), posY(p)]);

/** A `grid` view of string cells. For a kit `Grid`, prefer `grid.show(ctx, id)`. */
export class GridView extends View {
  palette(p: Record<string, string> | Map<string, string>): this {
    return this.prop("palette", p instanceof Map ? Object.fromEntries(p) : p);
  }
  cellWidth(w: number): this {
    return this.prop("cell_width", w);
  }
  rulers(on = true): this {
    return this.prop("rulers", on);
  }
  /** Set one cell: `set(x, y, v)` or `set(pos, v)`. */
  set(x: number, y: number, v: unknown): void;
  set(p: Pos, v: unknown): void;
  set(a: number | Pos, b: unknown, c?: unknown): void {
    const s = this.slot;
    if (s === null) return;
    if (typeof a === "number") this.em.op(s, { op: "set", x: a, y: b as number, v: str(c) });
    else this.em.op(s, { op: "set", x: posX(a), y: posY(a), v: str(b) });
  }
  /** Set several cells in one op: `[x, y, v]` triples. */
  setMany(cells: Iterable<readonly [number, number, unknown]>): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "set_many", cells: Array.from(cells, ([x, y, v]) => [x, y, str(v)]) });
  }
  fill(v: unknown): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "fill", v: str(v) });
  }
  /** Resize, keeping cells at the top-left; new cells get `fill` (renderer default otherwise). */
  resize(width: number, height: number, fill?: unknown): void {
    if (this.slot === null) return;
    const op: Op = { op: "resize", width, height };
    if (fill !== undefined) op.fill = str(fill);
    this.em.op(this.slot, op);
  }
  /** Highlight cells with a style (sticky until cleared). */
  highlight(cells: Iterable<Pos>, style: string): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "highlight", cells: cellsOfPos(cells), style });
  }
  /** Clear one style, or every highlight when `style` is omitted. */
  clearHighlight(style?: string): void {
    if (this.slot !== null) this.em.op(this.slot, style === undefined ? clearOp() : { op: "clear_highlight", style });
  }
  /** Draw a text label at a cell. */
  marker(p: Pos, label: unknown, style?: string): void {
    if (this.slot === null) return;
    const op: Op = { op: "marker", x: posX(p), y: posY(p), label: str(label) };
    if (style !== undefined) op.style = style;
    this.em.op(this.slot, op);
  }
  clearMarkers(): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "clear_markers" });
  }
  /** Replace the whole grid with rows (one character per cell). */
  snapshot(rows: Iterable<string>): void {
    const s = this.slot;
    if (s !== null) {
      const sh = new GridShadow(Array.from(rows, (r) => Array.from(r)));
      this.em.replace(s, () => (s.shadow = sh));
    }
  }
  /** Replace the whole grid with string cells (row-major). */
  snapshotCells(cells: Iterable<Iterable<unknown>>): void {
    const s = this.slot;
    if (s !== null) {
      const sh = new GridShadow(Array.from(cells, (r) => Array.from(r, str)));
      this.em.replace(s, () => (s.shadow = sh));
    }
  }
}

/** An `array` view of JSON values. */
export class ArrayView extends View {
  set(i: number, v: unknown): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "set", i, v });
  }
  push(v: unknown): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "push", v });
  }
  pop(): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "pop" });
  }
  insert(i: number, v: unknown): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "insert", i, v });
  }
  remove(i: number): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "remove", i });
  }
  swap(i: number, j: number): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "swap", i, j });
  }
  /** Place a named index pointer (e.g. `lo`); `null` removes it. */
  pointer(name: string, i: number | null): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "pointer", name, i });
  }
  highlight(indices: Iterable<number>, style: string): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "highlight", indices: Array.from(indices), style });
  }
  clearHighlight(style?: string): void {
    if (this.slot !== null) this.em.op(this.slot, style === undefined ? clearOp() : { op: "clear_highlight", style });
  }
  snapshot(items: Iterable<unknown>): void {
    const s = this.slot;
    if (s !== null) {
      const sh = new ArrayShadow(Array.from(items));
      this.em.replace(s, () => (s.shadow = sh));
    }
  }
}

type Entries = Iterable<readonly [unknown, unknown]> | Record<string, unknown>;
function entryMap(e: Entries | undefined): Map<string, unknown> {
  const m = new Map<string, unknown>();
  if (e === undefined) return m;
  const it = Symbol.iterator in (e as object) ? (e as Iterable<readonly [unknown, unknown]>) : Object.entries(e);
  for (const [k, v] of it) m.set(str(k), v);
  return m;
}

/** A `map` view: string keys to JSON values (also good for registers). */
export class MapView extends View {
  sorted(on = true): this {
    return this.prop("sorted", on);
  }
  set(k: unknown, v: unknown): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "set", k: str(k), v });
  }
  del(k: unknown): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "del", k: str(k) });
  }
  clear(): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "clear" });
  }
  highlight(keys: Iterable<unknown>, style: string): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "highlight", keys: Array.from(keys, str), style });
  }
  clearHighlight(style?: string): void {
    if (this.slot !== null) this.em.op(this.slot, style === undefined ? clearOp() : { op: "clear_highlight", style });
  }
  snapshot(entries: Entries): void {
    const s = this.slot;
    if (s !== null) {
      const sh = new MapShadow(entryMap(entries));
      this.em.replace(s, () => (s.shadow = sh));
    }
  }
}

/** A `tree` view. */
export class TreeView extends View {
  addNode(id: unknown, label: unknown, parent?: unknown): void {
    if (this.slot === null) return;
    const n = treeNode(str(id), str(label), parent === undefined || parent === null ? undefined : str(parent));
    this.em.op(this.slot, { op: "add_node", ...n });
  }
  setLabel(id: unknown, label: unknown): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "set_label", id: str(id), label: str(label) });
  }
  /** Remove a node and its subtree. */
  remove(id: unknown): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "remove", id: str(id) });
  }
  highlight(ids: Iterable<unknown>, style: string): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "highlight", ids: Array.from(ids, str), style });
  }
  clearHighlight(style?: string): void {
    if (this.slot !== null) this.em.op(this.slot, style === undefined ? clearOp() : { op: "clear_highlight", style });
  }
  snapshot(nodes: Iterable<TreeNode>): void {
    const s = this.slot;
    if (s !== null) {
      const sh = new TreeShadow(Array.from(nodes, (n) => treeNode(str(n.id), str(n.label), n.parent)));
      this.em.replace(s, () => (s.shadow = sh));
    }
  }
}

/** A `graph` view. */
export class GraphView extends View {
  directed(on = true): this {
    return this.prop("directed", on);
  }
  /** Add a node, optionally at a fixed position. */
  addNode(id: unknown, label?: unknown, pos?: { x: number; y: number }): void {
    if (this.slot === null) return;
    const node = graphNode({ id: str(id), label: label === undefined || label === null ? undefined : str(label), x: pos?.x, y: pos?.y });
    this.em.op(this.slot, { op: "add_node", node });
  }
  addEdge(from: unknown, to: unknown, label?: unknown): void {
    if (this.slot === null) return;
    this.em.op(this.slot, { op: "add_edge", edge: graphEdge({ from: str(from), to: str(to), label: label as string | undefined }) });
  }
  /** Remove a node and its incident edges. */
  removeNode(id: unknown): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "remove_node", id: str(id) });
  }
  removeEdge(from: unknown, to: unknown): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "remove_edge", from: str(from), to: str(to) });
  }
  setLabel(id: unknown, label: unknown): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "set_label", id: str(id), label: str(label) });
  }
  /** Highlight nodes and `[from, to]` edges with a style. */
  highlight(nodes: Iterable<unknown>, edges: Iterable<readonly [unknown, unknown]>, style: string): void {
    if (this.slot === null) return;
    this.em.op(this.slot, { op: "highlight", nodes: Array.from(nodes, str), edges: Array.from(edges, ([a, b]) => [str(a), str(b)]), style });
  }
  highlightNodes(nodes: Iterable<unknown>, style: string): void {
    this.highlight(nodes, [], style);
  }
  highlightEdges(edges: Iterable<readonly [unknown, unknown]>, style: string): void {
    this.highlight([], edges, style);
  }
  clearHighlight(style?: string): void {
    if (this.slot !== null) this.em.op(this.slot, style === undefined ? clearOp() : { op: "clear_highlight", style });
  }
  snapshot(data: { nodes?: Iterable<GraphNode>; edges?: Iterable<GraphEdge> }): void {
    const s = this.slot;
    if (s !== null) {
      const sh = new GraphShadow({ nodes: Array.from(data.nodes ?? [], graphNode), edges: Array.from(data.edges ?? [], graphEdge) });
      this.em.replace(s, () => (s.shadow = sh));
    }
  }
}

/** A `code` view: a listing with a program counter (assembly-style puzzles). */
export class CodeView extends View {
  /** Set the current instruction (zero-based line); `null` removes it. */
  pc(line: number | null): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "pc", line });
  }
  editLine(line: number, text: unknown): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "edit_line", line, text: str(text) });
  }
  insertLine(line: number, text: unknown): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "insert_line", line, text: str(text) });
  }
  deleteLine(line: number): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "delete_line", line });
  }
  /** Gutter annotation; `""` removes it. */
  annotate(line: number, text: unknown): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "annotate", line, text: str(text) });
  }
  highlight(lines: Iterable<number>, style: string): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "highlight", lines: Array.from(lines), style });
  }
  clearHighlight(style?: string): void {
    if (this.slot !== null) this.em.op(this.slot, style === undefined ? clearOp() : { op: "clear_highlight", style });
  }
  snapshot(lines: Iterable<unknown>, pc: number | null = null): void {
    const s = this.slot;
    if (s !== null) {
      const sh = new CodeShadow(Array.from(lines, str), pc);
      this.em.replace(s, () => (s.shadow = sh));
    }
  }
}

/** A `memory` view: integer cells starting at address `base`. */
export class MemoryView extends View {
  radix(r: number): this {
    return this.prop("radix", r);
  }
  rowWidth(w: number): this {
    return this.prop("width", w);
  }
  set(addr: number, v: number): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "set", addr, v });
  }
  /** Named address pointer (e.g. `ip`); `null` removes it. */
  pointer(name: string, addr: number | null): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "pointer", name, addr });
  }
  highlight(addrs: Iterable<number>, style: string): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "highlight", addrs: Array.from(addrs), style });
  }
  clearHighlight(style?: string): void {
    if (this.slot !== null) this.em.op(this.slot, style === undefined ? clearOp() : { op: "clear_highlight", style });
  }
  snapshot(cells: Iterable<number>, base = 0): void {
    const s = this.slot;
    if (s !== null) {
      const sh = new MemoryShadow(Array.from(cells), base);
      this.em.replace(s, () => (s.shadow = sh));
    }
  }
}

/** A `series` view: named numeric series plotted against their index. */
export class SeriesView extends View {
  push(name: string, v: number): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "push", name, v });
  }
  /** Empty one series, or all when `name` is omitted. */
  clear(name?: string): void {
    if (this.slot !== null) this.em.op(this.slot, name === undefined ? { op: "clear" } : { op: "clear", name });
  }
  snapshot(series: Record<string, Iterable<number>> | Map<string, Iterable<number>>): void {
    const s = this.slot;
    if (s === null) return;
    const sh = new SeriesShadow();
    for (const [k, v] of series instanceof Map ? series : Object.entries(series)) sh.series.set(k, Array.from(v));
    this.em.replace(s, () => (s.shadow = sh));
  }
}

/** A `text` view. */
export class TextView extends View {
  set(text: unknown): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "set", text: str(text) });
  }
  append(text: unknown): void {
    if (this.slot !== null) this.em.op(this.slot, { op: "append", text: str(text) });
  }
}

/**
 * A view of a custom kind (rendered by a plugin, or as JSON when none is registered). Its data is
 * opaque, so at verbosity 2 ops are queued and sent as one patch at the next frame, after the
 * latest snapshot if it changed.
 */
export class CustomView extends View {
  /** Replace the view's data (any JSON value). */
  snapshot(data: unknown): void {
    const s = this.slot;
    if (s !== null) this.em.replace(s, () => ((s.shadow as CustomShadow).value = data === undefined ? null : data));
  }
  /** Send kind-specific ops. */
  patch(...ops: Op[]): void {
    if (this.slot !== null) for (const o of ops) this.em.op(this.slot, o);
  }
}

// ------------------------------------------------------------------------------------------
// Layout

/** Layout tree: `{view: id}` or `{split: "h"|"v", children, weights?}`. */
export type LayoutNode = { view: string } | { split: "h" | "v"; children: LayoutNode[]; weights?: number[] };
type LayoutArg = LayoutNode | string;
const node = (n: LayoutArg): LayoutNode => (typeof n === "string" ? { view: n } : n);

/** Layout builders: `ctx.layout(layout.row("map", "regs"))`. Strings are view ids. */
export const layout = {
  view: (id: string): LayoutNode => ({ view: id }),
  /** Children side by side. */
  hsplit: (...children: LayoutArg[]): LayoutNode => ({ split: "h", children: children.map(node) }),
  /** Children stacked vertically. */
  vsplit: (...children: LayoutArg[]): LayoutNode => ({ split: "v", children: children.map(node) }),
  row: (...ids: LayoutArg[]): LayoutNode => layout.hsplit(...ids),
  column: (...ids: LayoutArg[]): LayoutNode => layout.vsplit(...ids),
  /** Set relative child sizes of a split. */
  weighted: (n: LayoutNode, weights: number[]): LayoutNode => ("split" in n ? { ...n, weights } : n),
};

// ------------------------------------------------------------------------------------------
// Ctx

export type LogLevel = "trace" | "debug" | "info" | "warn" | "error";

/**
 * The solution's handle on the companion: logs, progress, watched values, views and frames.
 * Every method may be called unconditionally; output is gated on the verbosity.
 */
export class Ctx {
  readonly invocation: Invocation;
  /** The effective verbosity (0..3; at most 1 in plain format). */
  readonly verbosity: number;
  /** Views are live (verbosity >= 2, ndjson). */
  readonly viz: boolean;
  /** Every patch is sent (verbosity >= 3). */
  readonly vizPatches: boolean;
  /** @internal */
  readonly emitter: Emitter;

  constructor(invocation: Invocation, emitter: Emitter) {
    this.invocation = invocation;
    this.emitter = emitter;
    this.verbosity = emitter.verbosity;
    this.viz = emitter.viewsOn;
    this.vizPatches = emitter.patchesOn;
  }

  /** A context writing NDJSON at `verbosity` to `out` (for tests and custom drivers). Call `flush()`. */
  static toWriter(verbosity: number, out: Writer, err: Writer = () => {}, format: Format = "ndjson"): Ctx {
    const inv: Invocation = { event: "aoc", year: 0, day: 0, part: 1, verbosity, format, input: "real" };
    return new Ctx(inv, new Emitter(verbosity, format, out, err));
  }

  /** A context that outputs nothing (e.g. to call instrumented kit code from unit tests). */
  static silent(): Ctx {
    return Ctx.toWriter(0, () => {});
  }

  get part(): number {
    return this.invocation.part;
  }
  get isSample(): boolean {
    return this.invocation.input === "sample";
  }

  // ---- logs, progress, values

  /** Log at info level; arguments are formatted like `console.log`. */
  log(...args: unknown[]): void {
    if (this.verbosity >= 1) this.emitter.log("info", utilFormat(...args));
  }
  trace(...args: unknown[]): void {
    if (this.verbosity >= 1) this.emitter.log("trace", utilFormat(...args));
  }
  debug(...args: unknown[]): void {
    if (this.verbosity >= 1) this.emitter.log("debug", utilFormat(...args));
  }
  warn(...args: unknown[]): void {
    if (this.verbosity >= 1) this.emitter.log("warn", utilFormat(...args));
  }
  error(...args: unknown[]): void {
    if (this.verbosity >= 1) this.emitter.log("error", utilFormat(...args));
  }
  logAt(level: LogLevel, ...args: unknown[]): void {
    if (this.verbosity >= 1) this.emitter.log(level, utilFormat(...args));
  }

  /** Progress: `done` out of `total` (omit when unknown). Throttled to one message per 20 ms; the latest is always delivered. */
  progress(done: number, total?: number | null, label?: string): void {
    if (this.verbosity >= 1) this.emitter.progress(done, total ?? undefined, label);
  }

  /** A watched scalar (any JSON value; latest wins per frame). */
  value(name: string, value: unknown): void {
    if (this.verbosity >= 1) this.emitter.value(name, value);
  }

  // ---- frames and layout

  /**
   * End a timeline step. At verbosity 2 every view changed since the previous frame is re-sent
   * as a snapshot first. A function label is only called when frames are on. No-op below 2.
   */
  frame(label?: string | (() => string)): void {
    if (!this.viz) return;
    this.emitter.frame(typeof label === "function" ? label() : label);
  }

  /** Arrange views (verbosity >= 2). A string is a single view id. */
  layout(root: LayoutNode | string): void {
    if (this.viz) this.emitter.layout(node(root));
  }

  /** Flush buffered output now (normally done for you). */
  flush(): void {
    this.emitter.flush();
  }

  // ---- views

  private decl(id: string, kind: string, make: () => Shadow): Slot | null {
    return this.viz ? this.emitter.declare(str(id), kind, make()) : null;
  }

  /** A grid view from rows (one character per cell). */
  grid(id: string, rows: Iterable<string>, opts?: ViewOptions): GridView {
    return new GridView(this.emitter, this.decl(id, "grid", () => new GridShadow(Array.from(rows, (r) => Array.from(r)))), opts);
  }
  /** A grid view whose cells are arbitrary short strings (row-major). */
  gridCells(id: string, cells: Iterable<Iterable<unknown>>, opts?: ViewOptions): GridView {
    return new GridView(this.emitter, this.decl(id, "grid", () => new GridShadow(Array.from(cells, (r) => Array.from(r, str)))), opts);
  }
  array(id: string, items: Iterable<unknown> = [], opts?: ViewOptions): ArrayView {
    return new ArrayView(this.emitter, this.decl(id, "array", () => new ArrayShadow(Array.from(items))), opts);
  }
  map(id: string, entries?: Entries, opts?: ViewOptions): MapView {
    return new MapView(this.emitter, this.decl(id, "map", () => new MapShadow(entryMap(entries))), opts);
  }
  tree(id: string, nodes: Iterable<TreeNode> = [], opts?: ViewOptions): TreeView {
    return new TreeView(
      this.emitter,
      this.decl(id, "tree", () => new TreeShadow(Array.from(nodes, (n) => treeNode(str(n.id), str(n.label), n.parent)))),
      opts,
    );
  }
  graph(id: string, data: { nodes?: Iterable<GraphNode>; edges?: Iterable<GraphEdge> } = {}, opts?: ViewOptions): GraphView {
    return new GraphView(
      this.emitter,
      this.decl(id, "graph", () => new GraphShadow({ nodes: Array.from(data.nodes ?? [], graphNode), edges: Array.from(data.edges ?? [], graphEdge) })),
      opts,
    );
  }
  code(id: string, lines: Iterable<unknown>, opts?: ViewOptions & { pc?: number }): CodeView {
    return new CodeView(this.emitter, this.decl(id, "code", () => new CodeShadow(Array.from(lines, str), opts?.pc ?? null)), opts);
  }
  memory(id: string, cells: Iterable<number> = [], base = 0, opts?: ViewOptions): MemoryView {
    return new MemoryView(this.emitter, this.decl(id, "memory", () => new MemoryShadow(Array.from(cells), base)), opts);
  }
  series(id: string, opts?: ViewOptions): SeriesView {
    return new SeriesView(this.emitter, this.decl(id, "series", () => new SeriesShadow()), opts);
  }
  text(id: string, text: unknown = "", opts?: ViewOptions): TextView {
    return new TextView(this.emitter, this.decl(id, "text", () => new TextShadow(str(text))), opts);
  }
  /** A view of a custom kind with arbitrary props; call `snapshot(data)` to give it state. */
  custom(kind: string, id: string, props?: Record<string, unknown>, opts?: ViewOptions): CustomView {
    const slot = this.decl(id, kind, () => new CustomShadow());
    const v = new CustomView(this.emitter, slot, opts);
    if (slot !== null && props !== undefined) slot.props = { ...propsOf(opts), ...props };
    return v;
  }

  /** The grid view declared with `id`, if any (used by search visualization). */
  findGrid(id: string): GridView | undefined {
    const s = this.emitter.lookup(id);
    return s !== undefined && s.kind === "grid" ? new GridView(this.emitter, s) : undefined;
  }
}

// ------------------------------------------------------------------------------------------
// Input

/** The puzzle input (stdin, exactly as read), with the kit's shaping functions as methods. */
export class Input {
  readonly text: string;
  constructor(text: string) {
    this.text = text;
  }
  toString(): string {
    return this.text;
  }
  /** The text without surrounding whitespace. */
  trimmed(): string {
    return this.text.trim();
  }
  lines(): string[] {
    return kit.lines(this.text);
  }
  blocks(): string[] {
    return kit.blocks(this.text);
  }
  sections(): string[] {
    return kit.blocks(this.text);
  }
  words(): string[] {
    return kit.words(this.text);
  }
  chars(): string[] {
    return kit.chars(this.text);
  }
  ints(): number[] {
    return kit.ints(this.text);
  }
  uints(): number[] {
    return kit.uints(this.text);
  }
  floats(): number[] {
    return kit.floats(this.text);
  }
  intRows(): number[][] {
    return kit.intRows(this.text);
  }
  grid(): Grid<string> {
    return kit.grid(this.text);
  }
  digitGrid(): Grid<number> {
    return kit.digitGrid(this.text);
  }
  /** Match the whole input (trailing newlines removed) against a pattern (kit `parse`). */
  parse<T = any>(pattern: string): T | null {
    return kit.parse<T>(pattern, this.text.replace(/[\r\n]+$/, ""));
  }
  /** `parse` applied to every line (kit `parseLines`). */
  parseLines<T = any>(pattern: string): (T | null)[] {
    return kit.parseLines<T>(pattern, this.text);
  }
}

// ------------------------------------------------------------------------------------------
// run

/** A part: returns the answer (anything `String()`-able, or a Promise of it). */
export type Part = (input: Input, ctx: Ctx) => unknown;

export interface RunOptions {
  /** Process arguments without the node/script prefix (default `process.argv.slice(2)`). */
  args?: readonly string[];
  /** Env lookup (default `process.env`). */
  env?: (key: string) => string | undefined;
  /** The puzzle input (default: all of stdin). */
  stdin?: string;
  /** stdout sink (default: synchronous writes to fd 1). */
  out?: Writer;
  /** stderr sink (default: synchronous writes to fd 2). */
  err?: Writer;
  /** Redirect `console.*` while a part runs (default true; see GUIDE.md). */
  captureConsole?: boolean;
  /**
   * The SDK id sent in `hello` (default {@link SDK_NAME}; {@link run} picks `javascript/…` when the
   * main script is a `.js`/`.mjs`/`.cjs` file). Guest languages built on this SDK set their own.
   */
  sdk?: string;
}

/** SDK id sent in `hello` by plain-JavaScript solutions (the javascript guest of this SDK). */
export const JS_SDK_NAME = "javascript/0.1.0";

/** The `hello` SDK id for the running main script: `javascript/…` for `.js` files, else ours. */
function defaultSdkName(): string {
  const main = process.argv[1] ?? "";
  return /\.[cm]?js$/i.test(main) ? JS_SDK_NAME : SDK_NAME;
}

/** Stack frames inside this file are skipped when locating an error (e.g. `todo()` itself). */
const SELF = /[\\/]sdk[\\/]typescript[\\/]adv\.ts:\d+:\d+$/;

function location(e: unknown): string {
  const stack = e instanceof Error ? e.stack : undefined;
  if (!stack) return "";
  for (const l of stack.split("\n").slice(1)) {
    const m = /\(?((?:file:\/\/|[A-Za-z]:|\/)[^()]*?:\d+:\d+)\)?\s*$/.exec(l.trim());
    if (m && !m[1].includes("node:") && !SELF.test(m[1])) return ` at ${m[1]}`;
  }
  return "";
}

const CONSOLE_LEVELS: [keyof Console, LogLevel][] = [
  ["log", "info"],
  ["info", "info"],
  ["debug", "debug"],
  ["trace", "trace"],
  ["warn", "warn"],
  ["error", "error"],
];

function captureConsole(em: Emitter): () => void {
  const saved = CONSOLE_LEVELS.map(([m]) => [m, console[m]] as const);
  for (const [m, level] of CONSOLE_LEVELS) (console as any)[m] = (...a: unknown[]) => em.rawLog(level, utilFormat(...a));
  return () => {
    for (const [m, f] of saved) (console as any)[m] = f;
  };
}

/**
 * The testable core of {@link run}: everything except exiting. Resolves to the exit code.
 */
export async function runWith(opts: RunOptions, part1: Part | null | undefined, part2: Part | null | undefined): Promise<number> {
  const out = opts.out ?? ((s: string) => writeFdSync(1, s));
  const err = opts.err ?? ((s: string) => writeFdSync(2, s));
  let inv: Invocation;
  try {
    inv = parseInvocation(opts.args ?? process.argv.slice(2), opts.env ?? ((k) => process.env[k]));
  } catch (e) {
    err(`adv-sdk: ${e instanceof Error ? e.message : String(e)}\n`);
    return EXIT.USAGE;
  }
  const em = new Emitter(inv.verbosity, inv.format, out, err);
  em.hello(opts.sdk ?? SDK_NAME);
  let text = opts.stdin ?? readStdin();
  if (text.charCodeAt(0) === 0xfeff) text = text.slice(1);
  const ctx = new Ctx(inv, em);
  const part = inv.part;
  const fn = part === 1 ? part1 : part === 2 ? part2 : undefined;
  if (part !== 1 && part !== 2) {
    em.error(`unknown part ${part} (expected 1 or 2)`);
    return EXIT.USAGE;
  }
  if (fn === undefined || fn === null) {
    em.error(`part ${part} is not implemented yet`);
    return EXIT.NOT_IMPLEMENTED;
  }
  const restore = opts.captureConsole === false ? () => {} : captureConsole(em);
  let result: unknown;
  let failure: unknown;
  let failed = false;
  try {
    result = fn(new Input(text), ctx);
    if (result !== null && typeof result === "object" && typeof (result as any).then === "function") result = await result;
  } catch (e) {
    failed = true;
    failure = e;
  } finally {
    restore();
  }
  em.finish();
  if (failed) {
    const e = failure;
    const msg = e instanceof Error ? e.message : String(e);
    const at = location(e);
    if (e instanceof NotImplementedError) {
      em.error(`part ${part} is not implemented yet (${msg}${at})`);
      return EXIT.NOT_IMPLEMENTED;
    }
    const name = e instanceof Error ? e.name : "thrown";
    em.error(`part ${part} threw${at}: ${name}: ${msg}`, e instanceof Error ? e.stack : undefined);
    return EXIT.ERROR;
  }
  if (result === undefined || result === null) {
    em.error(`part ${part} returned ${result} (return the answer)`);
    return EXIT.ERROR;
  }
  em.answer(String(result));
  return EXIT.OK;
}

function readStdin(): string {
  try {
    return fs.readFileSync(0).toString("utf8");
  } catch (e) {
    const code = (e as NodeJS.ErrnoException).code;
    if (code === "EOF" || code === "EAGAIN" || code === "EISDIR") return "";
    throw e;
  }
}

/**
 * Run a solution: parse the invocation (flags, then `ADV_*` env), read stdin, call the requested
 * part, emit its answer, and exit the process with the status from {@link EXIT}.
 *
 * - `--format ndjson` (what the companion uses): `hello`, gated logs/views, then `answer`.
 * - `--format plain` (manual runs): only the answer on stdout; logs on stderr at verbosity >= 1.
 * - A part may be `null` while unsolved, and may be `async`.
 * - `options` are passed to {@link runWith}; `sdk` defaults to `javascript/…` for a `.js` main.
 */
export function run(part1: Part | null | undefined, part2?: Part | null, options: RunOptions = {}): void {
  runWith({ ...options, sdk: options.sdk ?? defaultSdkName() }, part1, part2).then(
    (code) => process.exit(code),
    (e) => {
      try {
        writeFdSync(2, `adv-sdk: internal error: ${e instanceof Error ? e.stack : String(e)}\n`);
      } catch {
        /* ignore */
      }
      process.exit(EXIT.ERROR);
    },
  );
}

export type { Grid, Point };
