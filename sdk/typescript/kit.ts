/**
 * adv kit for TypeScript: the utility library defined in sdk/spec/KIT.md.
 *
 * ```ts
 * import { grid, bfs, Point, HashMap, lcm } from "../../sdk/typescript/kit.ts";
 * ```
 *
 * Conventions:
 * - Coordinates are `(x, y)` = (column, row), origin top-left, `y` grows downward.
 * - Integers are JS `number`s (exact up to 2^53). `crt`, `lcm` (and `gcd`/`modPow` on bigint
 *   arguments) compute with `bigint` and return a `number` when the result is safe, else a
 *   `bigint`.
 * - **Hashing.** JS `Map`/`Set` compare objects by identity, so two equal `Point`s are different
 *   keys. The kit therefore keys every value-based collection with {@link keyOf}: primitives are
 *   their own key, `Point`s use `p.key()` (a number for |x|, |y| < 2^25, else the string `"x,y"`),
 *   objects with a `key()` method use it, and other objects/arrays use their JSON text. Use
 *   {@link HashMap} / {@link HashSet} (or `map.get(p.key())`) when you key by points or states.
 *   Searches, `Counter`, `DefaultMap`, `memoize`, `findCycle` and `topoSort` all use `keyOf`, and
 *   take an optional custom key function for speed.
 */

import type { Ctx, GridView, ViewOptions } from "./adv.ts";

// ==========================================================================================
// Hashing and comparison

/** A key function: maps a value to a primitive that identifies it in a `Map`. */
export type KeyFn<T> = (v: T) => unknown;

function bigintReplacer(_k: string, v: unknown): unknown {
  return typeof v === "bigint" ? `${v}n` : v;
}

/**
 * The value-based identity of `v` (see the module doc): primitives → themselves, `Point` →
 * `p.key()`, objects with a `key()` method → that, other objects and arrays → JSON text
 * (so object key order matters).
 */
export function keyOf(v: unknown): unknown {
  if (v instanceof Point) return v.key();
  if (typeof v !== "object" || v === null) return v;
  const k = (v as { key?: unknown }).key;
  if (typeof k === "function") return k.call(v);
  return "\u0001" + JSON.stringify(v, bigintReplacer);
}

/**
 * Natural order: numbers/bigints numerically, strings by code unit, booleans false < true,
 * `Point`s row-major, arrays lexicographically, objects with `compare(other)` by that, anything
 * else by its string form. Mixed types order by type name.
 */
export function compareNatural(a: unknown, b: unknown): number {
  const ta = typeof a;
  const tb = typeof b;
  const num = (t: string) => t === "number" || t === "bigint";
  if (num(ta) && num(tb)) return (a as number) < (b as number) ? -1 : (a as number) > (b as number) ? 1 : 0;
  if (ta === "string" && tb === "string") return a === b ? 0 : (a as string) < (b as string) ? -1 : 1;
  if (ta === "boolean" && tb === "boolean") return Number(a) - Number(b);
  if (a instanceof Point && b instanceof Point) return a.compare(b);
  if (Array.isArray(a) && Array.isArray(b)) {
    for (let i = 0; i < Math.min(a.length, b.length); i++) {
      const c = compareNatural(a[i], b[i]);
      if (c !== 0) return c;
    }
    return a.length - b.length;
  }
  if (ta !== tb) return ta < tb ? -1 : 1;
  if (a !== null && ta === "object" && typeof (a as any).compare === "function") return (a as any).compare(b);
  const sa = String(a);
  const sb = String(b);
  return sa === sb ? 0 : sa < sb ? -1 : 1;
}

/** A `Map` keyed by value (via {@link keyOf} or a custom key function). Iterates in insertion order. */
export class HashMap<K, V> implements Iterable<[K, V]> {
  private m = new Map<unknown, [K, V]>();
  readonly keyFn: KeyFn<K>;
  constructor(entries?: Iterable<readonly [K, V]> | null, keyFn: KeyFn<K> = keyOf) {
    this.keyFn = keyFn;
    if (entries) for (const [k, v] of entries) this.set(k, v);
  }
  get size(): number {
    return this.m.size;
  }
  get(k: K): V | undefined {
    return this.m.get(this.keyFn(k))?.[1];
  }
  has(k: K): boolean {
    return this.m.has(this.keyFn(k));
  }
  set(k: K, v: V): this {
    const key = this.keyFn(k);
    const e = this.m.get(key);
    if (e !== undefined) e[1] = v;
    else this.m.set(key, [k, v]);
    return this;
  }
  delete(k: K): boolean {
    return this.m.delete(this.keyFn(k));
  }
  clear(): void {
    this.m.clear();
  }
  *keys(): IterableIterator<K> {
    for (const e of this.m.values()) yield e[0];
  }
  *values(): IterableIterator<V> {
    for (const e of this.m.values()) yield e[1];
  }
  *entries(): IterableIterator<[K, V]> {
    for (const e of this.m.values()) yield [e[0], e[1]];
  }
  [Symbol.iterator](): IterableIterator<[K, V]> {
    return this.entries();
  }
  forEach(f: (v: V, k: K) => void): void {
    for (const [k, v] of this.m.values()) f(v, k);
  }
}

/** A `Set` keyed by value (via {@link keyOf} or a custom key function). */
export class HashSet<T> implements Iterable<T> {
  private m = new Map<unknown, T>();
  readonly keyFn: KeyFn<T>;
  constructor(items?: Iterable<T> | null, keyFn: KeyFn<T> = keyOf) {
    this.keyFn = keyFn;
    if (items) for (const x of items) this.add(x);
  }
  get size(): number {
    return this.m.size;
  }
  has(v: T): boolean {
    return this.m.has(this.keyFn(v));
  }
  add(v: T): this {
    const k = this.keyFn(v);
    if (!this.m.has(k)) this.m.set(k, v);
    return this;
  }
  delete(v: T): boolean {
    return this.m.delete(this.keyFn(v));
  }
  clear(): void {
    this.m.clear();
  }
  values(): IterableIterator<T> {
    return this.m.values();
  }
  [Symbol.iterator](): IterableIterator<T> {
    return this.m.values();
  }
}

// ==========================================================================================
// 1. Input shaping

/** Split on `\n`, strip one trailing `\r` per line, drop trailing empty lines. */
export function lines(text: string): string[] {
  const out = text.split("\n");
  for (let i = 0; i < out.length; i++) if (out[i].endsWith("\r")) out[i] = out[i].slice(0, -1);
  while (out.length > 0 && out[out.length - 1] === "") out.pop();
  return out;
}

/** Blocks separated by blank lines, each joined with `\n`; empty blocks dropped. */
export function blocks(text: string): string[] {
  const out: string[] = [];
  let cur: string[] = [];
  for (const l of lines(text)) {
    if (l === "") {
      if (cur.length > 0) out.push(cur.join("\n"));
      cur = [];
    } else cur.push(l);
  }
  if (cur.length > 0) out.push(cur.join("\n"));
  return out;
}

/** Alias of {@link blocks}. */
export const sections = blocks;

/** Split on any whitespace; empty strings dropped. */
export function words(text: string): string[] {
  return text.split(/\s+/).filter((w) => w !== "");
}

/** The Unicode scalar values of `s`. */
export function chars(s: string): string[] {
  return Array.from(s);
}

const ALNUM = /[\p{L}\p{N}]/u;

function scanSigned(text: string, re: RegExp): string[] {
  const out: string[] = [];
  re.lastIndex = 0;
  for (let m = re.exec(text); m !== null; m = re.exec(text)) {
    let s = m[0];
    if (s.charCodeAt(0) === 45 /* - */ && m.index > 0 && ALNUM.test(text[m.index - 1])) s = s.slice(1);
    out.push(s);
  }
  return out;
}

/** Every integer; a `-` is a sign only when not preceded by a letter or digit (`x=-3` → -3, `5-8` → 5, 8). */
export function ints(text: string): number[] {
  return scanSigned(text, /-?\d+/g).map(Number);
}

/** Like {@link ints} but as exact `bigint`s (for numbers beyond 2^53). */
export function bigInts(text: string): bigint[] {
  return scanSigned(text, /-?\d+/g).map((s) => BigInt(s));
}

/** Every run of digits (signs ignored). */
export function uints(text: string): number[] {
  return (text.match(/\d+/g) ?? []).map(Number);
}

/** Every decimal number (`\d+(\.\d+)?`), with the same sign rule as {@link ints}. */
export function floats(text: string): number[] {
  return scanSigned(text, /-?\d+(?:\.\d+)?/g).map(Number);
}

/** {@link ints} of every line (empty lines give `[]`). */
export function intRows(text: string): number[][] {
  return lines(text).map(ints);
}

/** A character grid of {@link lines}; shorter rows are padded with `" "`. */
export function grid(text: string): Grid<string> {
  return Grid.fromRows(lines(text).map(chars), " ");
}

/** A grid of digit values; non-digits (and padding) become -1. */
export function digitGrid(text: string): Grid<number> {
  return grid(text).map((c) => (c >= "0" && c <= "9" && c.length === 1 ? c.charCodeAt(0) - 48 : -1));
}

// ---- parse

interface Pattern {
  re: RegExp;
  types: string[];
  names: string[] | null;
}

const patternCache = new Map<string, Pattern>();

function escapeRe(s: string): string {
  return s.replace(/[.*+?^${}()|[\]\\/-]/g, "\\$&");
}

function compilePattern(pattern: string): Pattern {
  let re = "";
  let lit = "";
  const types: string[] = [];
  const names: string[] = [];
  let named = 0;
  for (let i = 0; i < pattern.length; i++) {
    const c = pattern[i];
    if (c === "{" && pattern[i + 1] === "{") {
      lit += "{";
      i++;
    } else if (c === "}" && pattern[i + 1] === "}") {
      lit += "}";
      i++;
    } else if (c === "{") {
      const end = pattern.indexOf("}", i);
      if (end < 0) throw new Error(`parse: unclosed placeholder in ${JSON.stringify(pattern)}`);
      const spec = pattern.slice(i + 1, end);
      const colon = spec.indexOf(":");
      const name = colon < 0 ? spec : spec.slice(0, colon);
      const type = colon < 0 ? "" : spec.slice(colon + 1);
      re += escapeRe(lit);
      lit = "";
      if (type === "") re += "(.*?)";
      else if (type === "d") re += "(-?\\d+)";
      else if (type === "f") re += "(-?\\d+(?:\\.\\d+)?)";
      else if (type === "w") re += "(\\S+)";
      else throw new Error(`parse: unknown placeholder type {${spec}} in ${JSON.stringify(pattern)}`);
      types.push(type);
      names.push(name);
      if (name !== "") named++;
      i = end;
    } else lit += c;
  }
  re += escapeRe(lit);
  if (named !== 0 && named !== names.length) throw new Error(`parse: pattern ${JSON.stringify(pattern)} mixes named and unnamed placeholders`);
  return { re: new RegExp(`^${re}$`, "s"), types, names: named > 0 ? names : null };
}

/**
 * Match the whole of `s` against a pattern with `{}` (lazy string), `{:d}` (int), `{:f}` (float)
 * and `{:w}` (non-space word) placeholders, optionally named (`{x:d}`); `{{`/`}}` are literal
 * braces. Unnamed placeholders give an array, named ones an object; no match gives `null`.
 * Type the result with the generic: `parse<[string, number]>("{:w} {:d}", line)`.
 */
export function parse<T = any>(pattern: string, s: string): T | null {
  let p = patternCache.get(pattern);
  if (p === undefined) {
    p = compilePattern(pattern);
    patternCache.set(pattern, p);
  }
  const m = p.re.exec(s);
  if (m === null) return null;
  const vals = p.types.map((t, i) => (t === "d" || t === "f" ? Number(m[i + 1]) : m[i + 1]));
  if (p.names === null) return vals as T;
  const o: Record<string, unknown> = {};
  p.names.forEach((n, i) => (o[n] = vals[i]));
  return o as T;
}

/** {@link parse} applied to every line. */
export function parseLines<T = any>(pattern: string, text: string): (T | null)[] {
  return lines(text).map((l) => parse<T>(pattern, l));
}

// ==========================================================================================
// 2. Geometry

/** A position accepted by kit functions: a `Point`, an `{x, y}` object or an `[x, y]` pair. */
export type Pos = { readonly x: number; readonly y: number } | readonly [number, number];

const X = (p: Pos): number => (Array.isArray(p) ? (p as readonly number[])[0] : (p as { x: number }).x);
const Y = (p: Pos): number => (Array.isArray(p) ? (p as readonly number[])[1] : (p as { y: number }).y);

const KEY_OFF = 2 ** 25;
const KEY_MUL = 2 ** 26;

/**
 * An immutable 2-D integer point. `key()` gives its hash key (see module doc); `compare` orders
 * row-major (by `y`, then `x`). JSON form is `[x, y]`.
 */
export class Point {
  readonly x: number;
  readonly y: number;
  constructor(x: number, y: number) {
    this.x = x;
    this.y = y;
  }
  /** `Point.of(p)` converts any {@link Pos}. */
  static of(p: Pos): Point {
    return p instanceof Point ? p : new Point(X(p), Y(p));
  }
  /** Hash key: `(y + 2^25) * 2^26 + (x + 2^25)` for |x|, |y| < 2^25 integers, else `"x,y"`. */
  key(): number | string {
    const { x, y } = this;
    if (Number.isInteger(x) && Number.isInteger(y) && x >= -KEY_OFF && x < KEY_OFF && y >= -KEY_OFF && y < KEY_OFF)
      return (y + KEY_OFF) * KEY_MUL + (x + KEY_OFF);
    return `${x},${y}`;
  }
  /** Inverse of {@link key}. */
  static fromKey(k: number | string): Point {
    if (typeof k === "string") {
      const [x, y] = k.split(",").map(Number);
      return new Point(x, y);
    }
    const y = Math.floor(k / KEY_MUL);
    return new Point(k - y * KEY_MUL - KEY_OFF, y - KEY_OFF);
  }
  add(o: Pos): Point {
    return new Point(this.x + X(o), this.y + Y(o));
  }
  sub(o: Pos): Point {
    return new Point(this.x - X(o), this.y - Y(o));
  }
  mul(k: number): Point {
    return new Point(this.x * k, this.y * k);
  }
  /** One step in direction `d`. */
  step(d: Dir): Point {
    return this.add(d.delta());
  }
  /** `n` steps in direction `d`. */
  move(d: Dir, n: number): Point {
    return this.add(d.delta().mul(n));
  }
  manhattan(o: Pos): number {
    return Math.abs(this.x - X(o)) + Math.abs(this.y - Y(o));
  }
  /** N, E, S, W. */
  neighbors4(): Point[] {
    const { x, y } = this;
    return [new Point(x, y - 1), new Point(x + 1, y), new Point(x, y + 1), new Point(x - 1, y)];
  }
  /** N, NE, E, SE, S, SW, W, NW. */
  neighbors8(): Point[] {
    return DIRS8.map(([dx, dy]) => new Point(this.x + dx, this.y + dy));
  }
  equals(o: Pos): boolean {
    return this.x === X(o) && this.y === Y(o);
  }
  /** Row-major order: by `y`, then `x`. */
  compare(o: Pos): number {
    return this.y - Y(o) || this.x - X(o);
  }
  /** Row-major comparator for `Array.prototype.sort`. */
  static compare(a: Pos, b: Pos): number {
    return Y(a) - Y(b) || X(a) - X(b);
  }
  toString(): string {
    return `(${this.x},${this.y})`;
  }
  toJSON(): [number, number] {
    return [this.x, this.y];
  }
}

/** Shorthand for `new Point(x, y)`. */
export const pt = (x: number, y: number): Point => new Point(x, y);

const DIRS4: readonly [number, number][] = [
  [0, -1],
  [1, 0],
  [0, 1],
  [-1, 0],
];
const DIRS8: readonly [number, number][] = [
  [0, -1],
  [1, -1],
  [1, 0],
  [1, 1],
  [0, 1],
  [-1, 1],
  [-1, 0],
  [-1, -1],
];

/** Manhattan distance between two positions. */
export function manhattan(a: Pos, b: Pos): number {
  return Math.abs(X(a) - X(b)) + Math.abs(Y(a) - Y(b));
}

/** A compass direction: `Dir.N`, `Dir.E`, `Dir.S`, `Dir.W` (singletons, so `===` works). */
export class Dir {
  /** 0 = N, 1 = E, 2 = S, 3 = W. */
  readonly index: number;
  private constructor(index: number) {
    this.index = index;
  }
  static readonly N = new Dir(0);
  static readonly E = new Dir(1);
  static readonly S = new Dir(2);
  static readonly W = new Dir(3);
  /** N, E, S, W. */
  static readonly ALL: readonly Dir[] = [Dir.N, Dir.E, Dir.S, Dir.W];
  /** N=(0,-1), E=(1,0), S=(0,1), W=(-1,0). */
  delta(): Point {
    const [dx, dy] = DIRS4[this.index];
    return new Point(dx, dy);
  }
  get dx(): number {
    return DIRS4[this.index][0];
  }
  get dy(): number {
    return DIRS4[this.index][1];
  }
  turnLeft(): Dir {
    return Dir.ALL[(this.index + 3) & 3];
  }
  turnRight(): Dir {
    return Dir.ALL[(this.index + 1) & 3];
  }
  reverse(): Dir {
    return Dir.ALL[(this.index + 2) & 3];
  }
  /** `N`/`E`/`S`/`W`. */
  toChar(): string {
    return "NESW"[this.index];
  }
  /** `^`/`>`/`v`/`<`. */
  arrow(): string {
    return "^>v<"[this.index];
  }
  /** Parse `^>v<`, `URDL` or `NESW` (letters case-insensitive); throws on anything else. */
  static fromChar(c: string): Dir {
    const d = Dir.tryFromChar(c);
    if (d === undefined) throw new Error(`not a direction: ${JSON.stringify(c)}`);
    return d;
  }
  /** Like {@link fromChar} but returns `undefined` for an invalid character. */
  static tryFromChar(c: string): Dir | undefined {
    switch (c.length === 1 ? c.toUpperCase() : c) {
      case "^":
      case "U":
      case "N":
        return Dir.N;
      case ">":
      case "R":
      case "E":
        return Dir.E;
      case "V":
      case "D":
      case "S":
        return Dir.S;
      case "<":
      case "L":
      case "W":
        return Dir.W;
    }
    return undefined;
  }
  key(): number {
    return this.index;
  }
  toString(): string {
    return this.toChar();
  }
  toJSON(): string {
    return this.toChar();
  }
}

// ==========================================================================================
// Grid

function cellString(v: unknown): string {
  return v === undefined || v === null ? " " : typeof v === "string" ? v : String(v);
}

/**
 * A dense, rectangular, row-major grid. Methods taking a position accept `(x, y)` or a
 * {@link Pos}. Out-of-bounds `get` returns `undefined`; out-of-bounds `set` throws.
 */
export class Grid<T> {
  readonly width: number;
  readonly height: number;
  /** Row-major cells (`cells[y * width + x]`). Writing here bypasses instrumentation. */
  readonly cells: T[];
  /** The view this grid patches on `set` (after `show`, at verbosity >= 2). */
  view: GridView | undefined;

  /** A `width` × `height` grid filled with `fill`. */
  constructor(width: number, height: number, fill: T) {
    this.width = width;
    this.height = height;
    this.cells = new Array<T>(width * height).fill(fill);
  }
  /** Same as the constructor (KIT.md's `new(width, height, fill)`). */
  static new<T>(width: number, height: number, fill: T): Grid<T> {
    return new Grid(width, height, fill);
  }
  /** From rows; shorter rows are padded with `pad`. */
  static fromRows<T>(rows: readonly (readonly T[])[], pad: T): Grid<T> {
    const w = rows.reduce((m, r) => Math.max(m, r.length), 0);
    const g = new Grid<T>(w, rows.length, pad);
    rows.forEach((r, y) => {
      for (let x = 0; x < r.length; x++) g.cells[y * w + x] = r[x];
    });
    return g;
  }

  inBounds(x: number, y: number): boolean;
  inBounds(p: Pos): boolean;
  inBounds(a: number | Pos, b?: number): boolean {
    const x = typeof a === "number" ? a : X(a);
    const y = typeof a === "number" ? b! : Y(a);
    return x >= 0 && y >= 0 && x < this.width && y < this.height;
  }

  get(x: number, y: number): T | undefined;
  get(p: Pos): T | undefined;
  get(a: number | Pos, b?: number): T | undefined {
    const x = typeof a === "number" ? a : X(a);
    const y = typeof a === "number" ? b! : Y(a);
    return x >= 0 && y >= 0 && x < this.width && y < this.height ? this.cells[y * this.width + x] : undefined;
  }

  /** Both coordinates taken modulo the size (negatives wrap). */
  getWrap(x: number, y: number): T;
  getWrap(p: Pos): T;
  getWrap(a: number | Pos, b?: number): T {
    const x = typeof a === "number" ? a : X(a);
    const y = typeof a === "number" ? b! : Y(a);
    const w = this.width;
    const h = this.height;
    return this.cells[(((y % h) + h) % h) * w + (((x % w) + w) % w)];
  }

  /** Set a cell; also patches the shown view (see {@link show}). */
  set(x: number, y: number, v: T): void;
  set(p: Pos, v: T): void;
  set(a: number | Pos, b: unknown, c?: unknown): void {
    let x: number, y: number, v: T;
    if (typeof a === "number") {
      x = a;
      y = b as number;
      v = c as T;
    } else {
      x = X(a);
      y = Y(a);
      v = b as T;
    }
    if (!(x >= 0 && y >= 0 && x < this.width && y < this.height)) throw new RangeError(`grid set (${x},${y}) outside ${this.width}x${this.height}`);
    this.cells[y * this.width + x] = v;
    if (this.view !== undefined) this.view.set(x, y, cellString(v));
  }

  /** Set every cell (patches the shown view with one `fill`). */
  fill(v: T): void {
    this.cells.fill(v);
    if (this.view !== undefined) this.view.fill(cellString(v));
  }

  /** The first position holding `v` in row-major order. */
  find(v: T): Point | undefined {
    const i = this.cells.indexOf(v);
    return i < 0 ? undefined : new Point(i % this.width, Math.floor(i / this.width));
  }
  /** Every position holding `v`, row-major. */
  findAll(v: T): Point[] {
    const out: Point[] = [];
    this.cells.forEach((c, i) => {
      if (c === v) out.push(new Point(i % this.width, Math.floor(i / this.width)));
    });
    return out;
  }
  /** The number of cells equal to `v` (or matching a predicate). */
  count(v: T | ((c: T) => boolean)): number {
    let n = 0;
    if (typeof v === "function") {
      const f = v as (c: T) => boolean;
      for (const c of this.cells) if (f(c)) n++;
    } else for (const c of this.cells) if (c === v) n++;
    return n;
  }

  /** In-bounds neighbors in the order N, E, S, W. */
  neighbors4(x: number, y: number): Point[];
  neighbors4(p: Pos): Point[];
  neighbors4(a: number | Pos, b?: number): Point[] {
    return this.nb(typeof a === "number" ? a : X(a), typeof a === "number" ? b! : Y(a), DIRS4);
  }
  /** In-bounds neighbors in the order N, NE, E, SE, S, SW, W, NW. */
  neighbors8(x: number, y: number): Point[];
  neighbors8(p: Pos): Point[];
  neighbors8(a: number | Pos, b?: number): Point[] {
    return this.nb(typeof a === "number" ? a : X(a), typeof a === "number" ? b! : Y(a), DIRS8);
  }
  private nb(x: number, y: number, ds: readonly [number, number][]): Point[] {
    const out: Point[] = [];
    for (const [dx, dy] of ds) {
      const nx = x + dx;
      const ny = y + dy;
      if (nx >= 0 && ny >= 0 && nx < this.width && ny < this.height) out.push(new Point(nx, ny));
    }
    return out;
  }

  rows(): T[][] {
    const out: T[][] = [];
    for (let y = 0; y < this.height; y++) out.push(this.cells.slice(y * this.width, (y + 1) * this.width));
    return out;
  }
  cols(): T[][] {
    const out: T[][] = [];
    for (let x = 0; x < this.width; x++) {
      const c: T[] = [];
      for (let y = 0; y < this.height; y++) c.push(this.cells[y * this.width + x]);
      out.push(c);
    }
    return out;
  }
  private remap(w: number, h: number, src: (x: number, y: number) => T): Grid<T> {
    const g = new Grid<T>(w, h, undefined as T);
    for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) g.cells[y * w + x] = src(x, y);
    return g;
  }
  transpose(): Grid<T> {
    return this.remap(this.height, this.width, (x, y) => this.cells[x * this.width + y]);
  }
  rotateCw(): Grid<T> {
    const h = this.height;
    return this.remap(h, this.width, (x, y) => this.cells[(h - 1 - x) * this.width + y]);
  }
  rotateCcw(): Grid<T> {
    const w = this.width;
    return this.remap(this.height, w, (x, y) => this.cells[x * w + (w - 1 - y)]);
  }
  /** A new grid of `f(cell, pos)`. */
  map<U>(f: (v: T, p: Point) => U): Grid<U> {
    const g = new Grid<U>(this.width, this.height, undefined as U);
    for (let i = 0; i < this.cells.length; i++) g.cells[i] = f(this.cells[i], new Point(i % this.width, Math.floor(i / this.width)));
    return g;
  }
  /** An unlinked copy. */
  clone(): Grid<T> {
    const g = new Grid<T>(this.width, this.height, undefined as T);
    for (let i = 0; i < this.cells.length; i++) g.cells[i] = this.cells[i];
    return g;
  }
  /** All positions, row-major. */
  positions(): Point[] {
    const out: Point[] = [];
    for (let y = 0; y < this.height; y++) for (let x = 0; x < this.width; x++) out.push(new Point(x, y));
    return out;
  }
  /** `[pos, cell]` pairs, row-major. */
  *entries(): IterableIterator<[Point, T]> {
    for (let i = 0; i < this.cells.length; i++) yield [new Point(i % this.width, Math.floor(i / this.width)), this.cells[i]];
  }
  /** Rows joined with `\n`, each row's cells concatenated as strings. */
  toString(): string {
    return this.rows()
      .map((r) => r.map(cellString).join(""))
      .join("\n");
  }

  /**
   * Visualize this grid as a `grid` view `id` (KIT.md §4). From then on `set` sends a `set`
   * patch (sent at verbosity 3; at 2 the view is re-snapshotted at the next frame). Does nothing
   * below verbosity 2. Returns the view handle (for highlights, markers, palette, ...).
   */
  show(ctx: Ctx, id: string, opts?: ViewOptions | string): GridView {
    const o = typeof opts === "string" ? { title: opts } : opts;
    const v = ctx.viz ? ctx.gridCells(id, this.rows().map((r) => r.map(cellString)), o) : ctx.gridCells(id, [], o);
    this.view = v.enabled ? v : undefined;
    return v;
  }
  /** Stop patching the shown view. */
  hide(): void {
    this.view = undefined;
  }
}

// ==========================================================================================
// Collections

/** Counts occurrences of (value-keyed) items. */
export class Counter<K> implements Iterable<[K, number]> {
  private m: HashMap<K, number>;
  constructor(items?: Iterable<K> | null, keyFn: KeyFn<K> = keyOf) {
    this.m = new HashMap<K, number>(null, keyFn);
    if (items) for (const x of items) this.add(x);
  }
  add(k: K, n = 1): void {
    this.m.set(k, (this.m.get(k) ?? 0) + n);
  }
  get(k: K): number {
    return this.m.get(k) ?? 0;
  }
  get size(): number {
    return this.m.size;
  }
  total(): number {
    let t = 0;
    for (const v of this.m.values()) t += v;
    return t;
  }
  keys(): K[] {
    return [...this.m.keys()];
  }
  /** `[key, count]` by count descending, then key ascending ({@link compareNatural}); the first `n` if given. */
  mostCommon(n?: number): [K, number][] {
    const all = [...this.m].sort((a, b) => b[1] - a[1] || compareNatural(a[0], b[0]));
    return n === undefined ? all : all.slice(0, n);
  }
  [Symbol.iterator](): IterableIterator<[K, number]> {
    return this.m.entries();
  }
}

/** A {@link HashMap} whose `get` inserts and returns `factory(key)` for missing keys. */
export class DefaultMap<K, V> extends HashMap<K, V> {
  private factory: (k: K) => V;
  constructor(factory: (k: K) => V, keyFn: KeyFn<K> = keyOf) {
    super(null, keyFn);
    this.factory = factory;
  }
  override get(k: K): V {
    if (!this.has(k)) super.set(k, this.factory(k));
    return super.get(k) as V;
  }
}

/** An inclusive integer interval `[lo, hi]`. JSON form is `[lo, hi]`. */
export class Interval {
  readonly lo: number;
  readonly hi: number;
  constructor(lo: number, hi: number) {
    this.lo = lo;
    this.hi = hi;
  }
  /** `hi - lo + 1` (0 when empty). */
  len(): number {
    return Math.max(0, this.hi - this.lo + 1);
  }
  contains(x: number): boolean {
    return this.lo <= x && x <= this.hi;
  }
  intersect(o: Interval): Interval | null {
    const lo = Math.max(this.lo, o.lo);
    const hi = Math.min(this.hi, o.hi);
    return lo <= hi ? new Interval(lo, hi) : null;
  }
  /** Sorted, with overlapping **or adjacent** intervals coalesced. */
  static merge(list: Iterable<Interval | readonly [number, number]>): Interval[] {
    const ivs = Array.from(list, (i) => (i instanceof Interval ? i : new Interval(i[0], i[1])))
      .filter((i) => i.lo <= i.hi)
      .sort((a, b) => a.lo - b.lo || a.hi - b.hi);
    const out: Interval[] = [];
    for (const iv of ivs) {
      const last = out[out.length - 1];
      if (last !== undefined && iv.lo <= last.hi + 1) {
        if (iv.hi > last.hi) out[out.length - 1] = new Interval(last.lo, iv.hi);
      } else out.push(iv);
    }
    return out;
  }
  toString(): string {
    return `[${this.lo}, ${this.hi}]`;
  }
  toJSON(): [number, number] {
    return [this.lo, this.hi];
  }
}

/** A set of integers stored as disjoint, sorted, non-adjacent inclusive intervals. */
export class IntervalSet {
  private ivs: Interval[] = [];
  constructor(intervals?: Iterable<Interval | readonly [number, number]>) {
    if (intervals) this.ivs = Interval.merge(intervals);
  }
  add(lo: number, hi: number): void;
  add(iv: Interval): void;
  add(a: number | Interval, b?: number): void {
    const iv = a instanceof Interval ? a : new Interval(a, b!);
    this.ivs = Interval.merge([...this.ivs, iv]);
  }
  remove(lo: number, hi: number): void;
  remove(iv: Interval): void;
  remove(a: number | Interval, b?: number): void {
    const r = a instanceof Interval ? a : new Interval(a, b!);
    const out: Interval[] = [];
    for (const iv of this.ivs) {
      if (iv.hi < r.lo || iv.lo > r.hi) out.push(iv);
      else {
        if (iv.lo < r.lo) out.push(new Interval(iv.lo, r.lo - 1));
        if (iv.hi > r.hi) out.push(new Interval(r.hi + 1, iv.hi));
      }
    }
    this.ivs = out;
  }
  contains(x: number): boolean {
    let lo = 0;
    let hi = this.ivs.length - 1;
    while (lo <= hi) {
      const mid = (lo + hi) >> 1;
      const iv = this.ivs[mid];
      if (x < iv.lo) hi = mid - 1;
      else if (x > iv.hi) lo = mid + 1;
      else return true;
    }
    return false;
  }
  /** The number of integers in the set. */
  total(): number {
    return this.ivs.reduce((s, i) => s + i.len(), 0);
  }
  intervals(): Interval[] {
    return [...this.ivs];
  }
}

/** Disjoint-set union over `0..n-1` (path halving, union by size). */
export class UnionFind {
  private parent: Int32Array;
  private sz: Int32Array;
  private count: number;
  constructor(n: number) {
    this.parent = new Int32Array(n);
    this.sz = new Int32Array(n).fill(1);
    for (let i = 0; i < n; i++) this.parent[i] = i;
    this.count = n;
  }
  find(x: number): number {
    const p = this.parent;
    while (p[x] !== x) {
      p[x] = p[p[x]];
      x = p[x];
    }
    return x;
  }
  /** Merge the groups of `a` and `b`; true if they were separate. */
  union(a: number, b: number): boolean {
    let ra = this.find(a);
    let rb = this.find(b);
    if (ra === rb) return false;
    if (this.sz[ra] < this.sz[rb]) [ra, rb] = [rb, ra];
    this.parent[rb] = ra;
    this.sz[ra] += this.sz[rb];
    this.count--;
    return true;
  }
  same(a: number, b: number): boolean {
    return this.find(a) === this.find(b);
  }
  /** The size of `x`'s group. */
  size(x: number): number {
    return this.sz[this.find(x)];
  }
  /** The number of groups. */
  groups(): number {
    return this.count;
  }
  /** The size of every group, descending. */
  groupSizes(): number[] {
    const out: number[] = [];
    for (let i = 0; i < this.parent.length; i++) if (this.find(i) === i) out.push(this.sz[i]);
    return out.sort((a, b) => b - a);
  }
}

/** A binary heap ordered by `compare` (smallest first). */
export class Heap<T> {
  private a: T[] = [];
  private cmp: (a: T, b: T) => number;
  constructor(compare: (a: T, b: T) => number = compareNatural) {
    this.cmp = compare;
  }
  get size(): number {
    return this.a.length;
  }
  peek(): T | undefined {
    return this.a[0];
  }
  push(v: T): void {
    const a = this.a;
    let i = a.length;
    a.push(v);
    while (i > 0) {
      const p = (i - 1) >> 1;
      if (this.cmp(a[i], a[p]) >= 0) break;
      [a[i], a[p]] = [a[p], a[i]];
      i = p;
    }
  }
  pop(): T | undefined {
    const a = this.a;
    if (a.length === 0) return undefined;
    const top = a[0];
    const last = a.pop()!;
    if (a.length > 0) {
      a[0] = last;
      let i = 0;
      for (;;) {
        const l = 2 * i + 1;
        const r = l + 1;
        let m = i;
        if (l < a.length && this.cmp(a[l], a[m]) < 0) m = l;
        if (r < a.length && this.cmp(a[r], a[m]) < 0) m = r;
        if (m === i) break;
        [a[i], a[m]] = [a[m], a[i]];
        i = m;
      }
    }
    return top;
  }
}

/** Min-heap keyed by numbers (used by dijkstra/astar). Ties pop in insertion order. */
class NumHeap<T> {
  private pri: number[] = [];
  private seq: number[] = [];
  private val: T[] = [];
  private n = 0;
  get size(): number {
    return this.pri.length;
  }
  private less(i: number, j: number): boolean {
    return this.pri[i] < this.pri[j] || (this.pri[i] === this.pri[j] && this.seq[i] < this.seq[j]);
  }
  private swap(i: number, j: number): void {
    [this.pri[i], this.pri[j]] = [this.pri[j], this.pri[i]];
    [this.seq[i], this.seq[j]] = [this.seq[j], this.seq[i]];
    [this.val[i], this.val[j]] = [this.val[j], this.val[i]];
  }
  push(v: T, p: number): void {
    let i = this.pri.length;
    this.pri.push(p);
    this.seq.push(this.n++);
    this.val.push(v);
    while (i > 0) {
      const q = (i - 1) >> 1;
      if (!this.less(i, q)) break;
      this.swap(i, q);
      i = q;
    }
  }
  /** Pops the smallest; returns its value (read `lastPri` for its priority). */
  pop(): T {
    const top = this.val[0];
    this.lastPri = this.pri[0];
    const last = this.pri.length - 1;
    this.swap(0, last);
    this.pri.pop();
    this.seq.pop();
    this.val.pop();
    let i = 0;
    const n = this.pri.length;
    for (;;) {
      const l = 2 * i + 1;
      const r = l + 1;
      let m = i;
      if (l < n && this.less(l, m)) m = l;
      if (r < n && this.less(r, m)) m = r;
      if (m === i) break;
      this.swap(i, m);
      i = m;
    }
    return top;
  }
  lastPri = 0;
}

// ==========================================================================================
// Search visualization (KIT.md §4)

/**
 * Where a search draws itself: `[ctx, "viewId"]`, `{ ctx, view, every? }` or a {@link Viz}.
 * The view must be a grid view declared earlier (usually with `grid.show(ctx, id)`).
 */
export type VizTarget = Viz | readonly [Ctx, string] | { ctx: Ctx; view: string; every?: number };

/** Options for the searches: visualization and a custom node key function. */
export interface SearchOptions<N> {
  viz?: VizTarget;
  /** Node identity (default {@link keyOf}). Return a primitive, e.g. `(s) => s.p.key() * 4 + s.d.index`. */
  key?: KeyFn<N>;
}

/**
 * Draws a search on a grid view: popped/expanded nodes `visited`, the open set `frontier`, the
 * final path `path`, with one `ctx.frame()` per BFS layer or per `every` pops. Inert below
 * verbosity 2 (one branch per node). Nodes are drawn when they are a `Point`, an `{x, y}` object,
 * an `[x, y]` pair, an object with a `pos` Point (or `pos()` method), or an array whose first item
 * is a Point (e.g. `[Point, Dir]`).
 */
export class Viz {
  private view: GridView | undefined;
  private ctx: Ctx | undefined;
  private every: number;
  private ticks = 0;
  constructor(ctx: Ctx, viewId: string, every = 1) {
    this.every = Math.max(1, Math.trunc(every));
    if (!ctx.viz) return;
    this.view = ctx.findGrid(viewId);
    this.ctx = ctx;
    if (this.view === undefined) ctx.warn(`viz: no grid view ${JSON.stringify(viewId)}; call grid.show(ctx, ${JSON.stringify(viewId)}) first`);
  }
  /** Normalize a {@link VizTarget}; `null` when inert. */
  static of(t: VizTarget | undefined): Viz | null {
    if (t === undefined) return null;
    const v = t instanceof Viz ? t : Array.isArray(t) ? new Viz(t[0], t[1]) : new Viz((t as any).ctx, (t as any).view, (t as any).every);
    return v.enabled ? v : null;
  }
  get enabled(): boolean {
    return this.view !== undefined;
  }
  /** @internal */
  highlight(nodes: Iterable<unknown>, style: string): void {
    const pts: Point[] = [];
    for (const n of nodes) {
      const p = vizPos(n);
      if (p !== undefined) pts.push(p);
    }
    if (pts.length > 0) this.view!.highlight(pts, style);
  }
  /** @internal */
  clear(style: string): void {
    this.view!.clearHighlight(style);
  }
  /** @internal count a step; frame every `every` steps */
  tick(label: () => string): void {
    if (++this.ticks % this.every === 0) this.ctx!.frame(label());
  }
  /** @internal final frame: drop the frontier, mark the path (if any) */
  finish(path: readonly unknown[] | undefined): void {
    this.clear("frontier");
    if (path !== undefined) {
      this.highlight(path, "path");
      this.ctx!.frame("path");
    } else this.ctx!.frame("done");
  }
}

function vizPos(n: unknown): Point | undefined {
  if (n instanceof Point) return n;
  if (typeof n !== "object" || n === null) return undefined;
  if (Array.isArray(n)) {
    if (n[0] instanceof Point) return n[0];
    if (n.length === 2 && typeof n[0] === "number" && typeof n[1] === "number") return new Point(n[0], n[1]);
    return undefined;
  }
  const o = n as { x?: unknown; y?: unknown; pos?: unknown };
  if (typeof o.x === "number" && typeof o.y === "number") return new Point(o.x, o.y);
  const p = typeof o.pos === "function" ? (o.pos as () => unknown).call(n) : o.pos;
  if (p instanceof Point) return p;
  return undefined;
}

// ==========================================================================================
// 3. Algorithms

/** Result of {@link bfs} / {@link dijkstra}. */
export interface SearchResult<N> {
  /** Distance (or cost) of every reached node. */
  dist: HashMap<N, number>;
  /** The first goal reached. */
  goal: N | undefined;
  /** Start → goal, both included (`undefined` without a goal). */
  path: N[] | undefined;
  /** Predecessor of every reached node except the start. */
  parent: HashMap<N, N>;
  /** Distance to the goal. */
  goalDist: number | undefined;
  /** Path from the start to any reached node. */
  pathTo(n: N): N[] | undefined;
}

function walkBack<N>(parent: HashMap<N, N>, goal: N): N[] {
  const path = [goal];
  for (let cur = parent.get(goal); cur !== undefined; cur = parent.get(cur)) path.push(cur);
  return path.reverse();
}

function result<N>(dist: HashMap<N, number>, parent: HashMap<N, N>, goal: N | undefined, found: boolean): SearchResult<N> {
  return {
    dist,
    parent,
    goal: found ? goal : undefined,
    path: found ? walkBack(parent, goal as N) : undefined,
    goalDist: found ? dist.get(goal as N) : undefined,
    pathTo: (n: N) => (dist.has(n) ? walkBack(parent, n) : undefined),
  };
}

type GoalOrOpts<N> = ((n: N) => boolean) | SearchOptions<N> | null | undefined;
function split<N>(g: GoalOrOpts<N>, o: SearchOptions<N> | undefined): [((n: N) => boolean) | undefined, SearchOptions<N>] {
  if (typeof g === "function") return [g, o ?? {}];
  return [undefined, (g as SearchOptions<N> | null | undefined) ?? o ?? {}];
}

/**
 * Unweighted breadth-first search. The goal test runs when a node is first reached (including
 * the start); omit `isGoal` to explore everything. `isGoal` may be skipped:
 * `bfs(start, nbrs, { viz: [ctx, "map"] })`.
 */
export function bfs<N>(start: N, neighbors: (n: N) => Iterable<N>, isGoal?: GoalOrOpts<N>, opts?: SearchOptions<N>): SearchResult<N> {
  const [goalFn, o] = split(isGoal, opts);
  const key = o.key ?? keyOf;
  const viz = Viz.of(o.viz);
  const dist = new HashMap<N, number>(null, key);
  const parent = new HashMap<N, N>(null, key);
  dist.set(start, 0);
  let found = goalFn !== undefined && goalFn(start);
  let goal: N | undefined = found ? start : undefined;
  let layer: N[] = [start];
  if (viz) {
    viz.highlight(layer, "frontier");
    viz.tick(() => "bfs depth 0");
  }
  let d = 0;
  while (!found && layer.length > 0) {
    const next: N[] = [];
    outer: for (const n of layer) {
      for (const m of neighbors(n)) {
        if (dist.has(m)) continue;
        dist.set(m, d + 1);
        parent.set(m, n);
        next.push(m);
        if (goalFn !== undefined && goalFn(m)) {
          found = true;
          goal = m;
          break outer;
        }
      }
    }
    d++;
    if (viz) {
      viz.clear("frontier");
      viz.highlight(layer, "visited");
      viz.highlight(next, "frontier");
      const dd = d;
      viz.tick(() => `bfs depth ${dd}`);
    }
    layer = next;
  }
  const r = result(dist, parent, goal, found);
  if (viz) viz.finish(r.path);
  return r;
}

/** Depth-first preorder from `start`, visiting neighbors in the order given (iterative). */
export function dfs<N>(start: N, neighbors: (n: N) => Iterable<N>, opts?: { key?: KeyFn<N> }): N[] {
  const seen = new HashSet<N>(null, opts?.key ?? keyOf);
  const order: N[] = [];
  const stack: N[] = [start];
  while (stack.length > 0) {
    const n = stack.pop()!;
    if (seen.has(n)) continue;
    seen.add(n);
    order.push(n);
    const ns = [...neighbors(n)].filter((m) => !seen.has(m));
    for (let i = ns.length - 1; i >= 0; i--) stack.push(ns[i]);
  }
  return order;
}

/** A weighted edge: `[node, cost]`. */
export type Edge<N> = readonly [N, number];

function bestFirst<N>(
  start: N,
  neighbors: (n: N) => Iterable<Edge<N>>,
  goalFn: ((n: N) => boolean) | undefined,
  h: (n: N) => number,
  o: SearchOptions<N>,
): SearchResult<N> {
  const key = o.key ?? keyOf;
  const viz = Viz.of(o.viz);
  const dist = new HashMap<N, number>(null, key);
  const parent = new HashMap<N, N>(null, key);
  const heap = new NumHeap<[N, number]>();
  dist.set(start, 0);
  heap.push([start, 0], h(start));
  let goal: N | undefined;
  let found = false;
  let pops = 0;
  while (heap.size > 0) {
    const [n, g] = heap.pop();
    if (g > dist.get(n)!) continue; // stale entry
    if (viz) {
      pops++;
      viz.highlight([n], "visited");
      viz.tick(() => `pop ${pops}`);
    }
    if (goalFn !== undefined && goalFn(n)) {
      goal = n;
      found = true;
      break;
    }
    for (const [m, w] of neighbors(n)) {
      const ng = g + w;
      const old = dist.get(m);
      if (old === undefined || ng < old) {
        dist.set(m, ng);
        parent.set(m, n);
        if (viz) viz.highlight([m], "frontier");
        heap.push([m, ng], ng + h(m));
      }
    }
  }
  const r = result(dist, parent, goal, found);
  if (viz) viz.finish(r.path);
  return r;
}

/**
 * Dijkstra with non-negative costs; `neighbors` yields `[node, cost]`. The goal test runs when a
 * node is settled. Options: `viz` (frame every `every` pops), `key`.
 */
export function dijkstra<N>(start: N, neighbors: (n: N) => Iterable<Edge<N>>, isGoal?: GoalOrOpts<N>, opts?: SearchOptions<N>): SearchResult<N> {
  const [goalFn, o] = split(isGoal, opts);
  return bestFirst(start, neighbors, goalFn, () => 0, o);
}

/** A* with an admissible heuristic; `null` if no goal is reachable. */
export function astar<N>(
  start: N,
  neighbors: (n: N) => Iterable<Edge<N>>,
  heuristic: (n: N) => number,
  isGoal: (n: N) => boolean,
  opts?: SearchOptions<N>,
): { cost: number; path: N[] } | null {
  const r = bestFirst(start, neighbors, isGoal, heuristic, opts ?? {});
  return r.path === undefined ? null : { cost: r.goalDist!, path: r.path };
}

/**
 * 4-connected fill from `start` over cells where `same(startCell, cell)` (default: equal).
 * Returns cells in BFS order (empty if `start` is outside the grid).
 */
export function floodFill<T>(g: Grid<T>, start: Pos, same?: ((a: T, b: T) => boolean) | null, opts?: { viz?: VizTarget }): Point[] {
  const s = Point.of(start);
  if (!g.inBounds(s)) return [];
  const eq = same ?? ((a: T, b: T) => a === b);
  const viz = Viz.of(opts?.viz);
  const w = g.width;
  const s0 = g.cells[s.y * w + s.x];
  const seen = new Uint8Array(w * g.height);
  seen[s.y * w + s.x] = 1;
  const out = [s];
  let layerStart = 0;
  while (layerStart < out.length) {
    const layerEnd = out.length;
    for (let i = layerStart; i < layerEnd; i++) {
      for (const q of g.neighbors4(out[i])) {
        const qi = q.y * w + q.x;
        if (!seen[qi] && eq(s0, g.cells[qi])) {
          seen[qi] = 1;
          out.push(q);
        }
      }
    }
    if (viz) {
      viz.clear("frontier");
      viz.highlight(out.slice(layerStart, layerEnd), "visited");
      viz.highlight(out.slice(layerEnd), "frontier");
      const n = out.length;
      viz.tick(() => `fill ${n}`);
    }
    layerStart = layerEnd;
  }
  if (viz) viz.finish(undefined);
  return out;
}

/** All 4-connected groups of equal cells, each in BFS order, ordered by first cell (row-major). */
export function regions<T>(g: Grid<T>): Point[][] {
  const seen = new Uint8Array(g.width * g.height);
  const out: Point[][] = [];
  for (const p of g.positions()) {
    if (seen[p.y * g.width + p.x]) continue;
    const r = floodFill(g, p);
    for (const q of r) seen[q.y * g.width + q.x] = 1;
    out.push(r);
  }
  return out;
}

/**
 * Kahn's topological sort, ties broken by the smallest node ({@link compareNatural} or `compare`).
 * Nodes that only appear in `edges` are included. `null` if there is a cycle.
 */
export function topoSort<N>(nodes: Iterable<N>, edges: Iterable<readonly [N, N]>, compare: (a: N, b: N) => number = compareNatural): N[] | null {
  const indeg = new HashMap<N, number>();
  const adj = new HashMap<N, N[]>();
  for (const n of nodes) if (!indeg.has(n)) indeg.set(n, 0);
  for (const [a, b] of edges) {
    if (!indeg.has(a)) indeg.set(a, 0);
    indeg.set(b, (indeg.get(b) ?? 0) + 1);
    const l = adj.get(a);
    if (l) l.push(b);
    else adj.set(a, [b]);
  }
  const ready = new Heap<N>(compare);
  for (const [n, d] of indeg) if (d === 0) ready.push(n);
  const out: N[] = [];
  while (ready.size > 0) {
    const n = ready.pop()!;
    out.push(n);
    for (const m of adj.get(n) ?? []) {
      const d = indeg.get(m)! - 1;
      indeg.set(m, d);
      if (d === 0) ready.push(m);
    }
  }
  return out.length === indeg.size ? out : null;
}

function runCycle<S>(start: S, step: (s: S) => S, limit: number, key: KeyFn<S>): { hist: S[]; mu: number; lambda: number } {
  const seen = new Map<unknown, number>();
  const hist: S[] = [];
  let s = start;
  for (let i = 0; ; i++) {
    const k = key(s);
    const j = seen.get(k);
    if (j !== undefined) return { hist, mu: j, lambda: i - j };
    if (i >= limit) return { hist: [...hist, s], mu: -1, lambda: 0 };
    seen.set(k, i);
    hist.push(s);
    s = step(s);
  }
}

/**
 * Iterate `step` from `start` until a state repeats: `mu` = index of the first repeated state,
 * `lambda` = cycle length. States are identified with {@link keyOf} (or `key`).
 */
export function findCycle<S>(start: S, step: (s: S) => S, key: KeyFn<S> = keyOf): { mu: number; lambda: number } {
  const { mu, lambda } = runCycle(start, step, Infinity, key);
  return { mu, lambda };
}

/** The state after `n` steps, skipping ahead with {@link findCycle}. */
export function nthState<S>(start: S, step: (s: S) => S, n: number, key: KeyFn<S> = keyOf): S {
  const { hist, mu, lambda } = runCycle(start, step, n, key);
  if (mu < 0 || n < hist.length) return hist[n];
  return hist[mu + ((n - mu) % lambda)];
}

/**
 * Cache a function by its arguments. The cache key is `key(...args)`, by default
 * {@link keyOf} of the single argument (or of the argument array). Recursion works through the
 * returned wrapper: `const f = memoize((n: number): number => n < 2 ? n : f(n - 1) + f(n - 2));`.
 */
export function memoize<A extends unknown[], R>(fn: (...args: A) => R, key?: (...args: A) => unknown): ((...args: A) => R) & { cache: Map<unknown, R> } {
  const cache = new Map<unknown, R>();
  const k = key ?? ((...a: A) => (a.length === 1 ? keyOf(a[0]) : keyOf(a)));
  const wrapped = (...args: A): R => {
    const ck = k(...args);
    if (cache.has(ck)) return cache.get(ck)!;
    const v = fn(...args);
    cache.set(ck, v);
    return v;
  };
  return Object.assign(wrapped, { cache });
}

// ---- number theory

/** A bigint as a number when it is safe, else the bigint. */
export function toSafe(v: bigint): number | bigint {
  return v >= BigInt(Number.MIN_SAFE_INTEGER) && v <= BigInt(Number.MAX_SAFE_INTEGER) ? Number(v) : v;
}

const babs = (a: bigint) => (a < 0n ? -a : a);
function bgcd(a: bigint, b: bigint): bigint {
  a = babs(a);
  b = babs(b);
  while (b !== 0n) [a, b] = [b, a % b];
  return a;
}

/** Greatest common divisor (non-negative). */
export function gcd(a: number, b: number): number;
export function gcd(a: bigint, b: bigint): bigint;
export function gcd(a: number | bigint, b: number | bigint): number | bigint {
  if (typeof a === "bigint" || typeof b === "bigint") return bgcd(BigInt(a), BigInt(b));
  a = Math.abs(a);
  b = Math.abs(b);
  while (b !== 0) [a, b] = [b, a % b];
  return a;
}

/** Least common multiple of all values (non-negative; 1 for none). Computed with bigint. */
export function lcm(values: Iterable<number | bigint>): number | bigint {
  let l = 1n;
  for (const v of values) {
    const b = babs(BigInt(v));
    if (b === 0n) return 0;
    l = (l / bgcd(l, b)) * b;
  }
  return toSafe(l);
}

/** Extended Euclid: `[g, x, y]` with `a*x + b*y = g`. */
export function egcd(a: bigint, b: bigint): [bigint, bigint, bigint] {
  let [or, r] = [a, b];
  let [os, s] = [1n, 0n];
  let [ot, t] = [0n, 1n];
  while (r !== 0n) {
    const q = or / r;
    [or, r] = [r, or - q * r];
    [os, s] = [s, os - q * s];
    [ot, t] = [t, ot - q * t];
  }
  return or < 0n ? [-or, -os, -ot] : [or, os, ot];
}

const bmod = (a: bigint, m: bigint) => ((a % m) + m) % m;

/** Modular inverse of `a` mod `m`, or `null` if none. */
export function modInv(a: number | bigint, m: number | bigint): number | bigint | null {
  const M = BigInt(m);
  const [g, x] = egcd(bmod(BigInt(a), M), M);
  return g === 1n ? toSafe(bmod(x, M)) : null;
}

/** `base^exp mod m` (exact, bigint internally). */
export function modPow(base: number | bigint, exp: number | bigint, m: number | bigint): number | bigint {
  const M = BigInt(m);
  let b = bmod(BigInt(base), M);
  let e = BigInt(exp);
  let r = 1n % M;
  while (e > 0n) {
    if (e & 1n) r = (r * b) % M;
    b = (b * b) % M;
    e >>= 1n;
  }
  return toSafe(r);
}

/**
 * Generalized Chinese remainder theorem (moduli need not be coprime): `[x, M]` with `x` the
 * smallest non-negative solution and `M` the combined modulus, or `null` if there is none.
 */
export function crt(residues: readonly (number | bigint)[], moduli: readonly (number | bigint)[]): [number | bigint, number | bigint] | null {
  let x = 0n;
  let m = 1n;
  for (let i = 0; i < residues.length; i++) {
    const mi = babs(BigInt(moduli[i]));
    const ai = bmod(BigInt(residues[i]), mi);
    const [g, p] = egcd(m, mi);
    const diff = ai - x;
    if (diff % g !== 0n) return null;
    const l = (m / g) * mi;
    x = bmod(x + m * bmod((diff / g) * p, mi / g), l);
    m = l;
  }
  return [toSafe(x), toSafe(m)];
}

function twiceArea(points: readonly Pos[]): number {
  let s = 0;
  for (let i = 0; i < points.length; i++) {
    const a = points[i];
    const b = points[(i + 1) % points.length];
    s += X(a) * Y(b) - X(b) * Y(a);
  }
  return Math.abs(s);
}

/** Absolute polygon area (vertices in order). */
export function shoelace(points: readonly Pos[]): number {
  return twiceArea(points) / 2;
}

/** Pick's theorem for a lattice polygon: interior and boundary lattice point counts. */
export function latticePoints(points: readonly Pos[]): { interior: number; boundary: number } {
  let boundary = 0;
  for (let i = 0; i < points.length; i++) {
    const a = points[i];
    const b = points[(i + 1) % points.length];
    boundary += gcd(Math.abs(X(b) - X(a)), Math.abs(Y(b) - Y(a)));
  }
  return { interior: (twiceArea(points) - boundary + 2) / 2, boundary };
}

// ---- combinatorics

/** `k`-combinations of `items` in itertools order (each yielded array is fresh). */
export function* combinations<T>(items: Iterable<T>, k: number): Generator<T[]> {
  const pool = [...items];
  const n = pool.length;
  if (k < 0 || k > n) return;
  const idx = Array.from({ length: k }, (_, i) => i);
  yield idx.map((i) => pool[i]);
  for (;;) {
    let i = k - 1;
    while (i >= 0 && idx[i] === i + n - k) i--;
    if (i < 0) return;
    idx[i]++;
    for (let j = i + 1; j < k; j++) idx[j] = idx[j - 1] + 1;
    yield idx.map((x) => pool[x]);
  }
}

/** `r`-permutations (default: all items) in itertools order. */
export function* permutations<T>(items: Iterable<T>, r?: number): Generator<T[]> {
  const pool = [...items];
  const n = pool.length;
  const k = r ?? n;
  if (k < 0 || k > n) return;
  const idx = Array.from({ length: n }, (_, i) => i);
  const cycles = Array.from({ length: k }, (_, i) => n - i);
  yield idx.slice(0, k).map((i) => pool[i]);
  outer: for (;;) {
    for (let i = k - 1; i >= 0; i--) {
      cycles[i]--;
      if (cycles[i] === 0) {
        const [x] = idx.splice(i, 1);
        idx.push(x);
        cycles[i] = n - i;
      } else {
        const j = n - cycles[i];
        [idx[i], idx[j]] = [idx[j], idx[i]];
        yield idx.slice(0, k).map((x) => pool[x]);
        continue outer;
      }
    }
    return;
  }
}

/** The first `x` in `[lo, hi)` with `pred(x)` true (`pred` monotone), or `hi` if none. */
export function binarySearch(lo: number, hi: number, pred: (x: number) => boolean): number {
  while (lo < hi) {
    const mid = lo + Math.floor((hi - lo) / 2);
    if (pred(mid)) hi = mid;
    else lo = mid + 1;
  }
  return lo;
}
