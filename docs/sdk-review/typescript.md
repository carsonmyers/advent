# TypeScript SDK review (with the JavaScript guest)
Toolchain: Node 25.9.0 (type stripping, no tsc at run time); TypeScript 5.9.3 used only to type-check
the proposals. Reviewed: 2026-11-28.
Measurements: Apple M-series (darwin/arm64), Node 25.9.0, a `performance.now()` harness: 5 warm-up
runs, then at least 300 ms and 7 samples, median reported. The scripts are in
`solutions/lang-dev/typescript-review/` (gitignored): `bench.ts`, `bench2.ts`, `memo.ts`, `worker.ts`,
`answer.ts`. The prototypes are `proto.ts`, `proto_use.ts`, `tagged.ts` and `js/use.js`. Conformance (92/92 TS and JS) and the
28 protocol tests pass today.

## Summary
- **Silently wrong answers.** A part that returns a `number` above 2^53 prints a rounded value with
  exit 0 (`123456789*987654321*10` → `"1219326311126352600"`, the true value ends in `…690`). `1e21`
  prints `"1e+21"` and `NaN` prints `"NaN"`. `ints`/`parse` also round 20-digit inputs without
  saying so. These are the most important fixes, and both are cheap (findings 1 and 2).
- **The best TS-only win is free at run time.** Infer `parse`'s result type from the pattern
  literal. `parseAll("move {n:d} from {from:d} to {to:d}", text)` then types as
  `{n: number; from: number; to: number}[]`, and a typo in a name is a compile error, **in plain JS
  under `// @ts-check` too**. The patterns stay identical across SDKs. Prototyped and type-checked (finding 3).
- **The number/bigint split is half done.** `gcd` is typed by its argument (overloads), but
  `lcm`/`crt`/`modPow`/`modInv` return `number | bigint`. That union can't be used in arithmetic without a
  check, in TS and in checked JS (finding 5).
- Destructuring, generics, tuples and generators already work well. Node 25's Iterator helpers
  (`.map/.filter/.reduce/.toArray`) work on the kit's generators and on `arr.values()` for free, and
  they cost the same as array chaining (measured), so the TS SDK needs no lazy input API (unlike Go).
- Missing pieces: the TS template has no `tsconfig.json` (the editor flags the `.ts` import in every
  solution). The kit `bfs` is 1.9× slower than it needs to be because of `HashMap`'s per-entry arrays. Multi-argument
  `memoize` keys by JSON (9× slower than a numeric key). And memoized recursion overflows at about 5,000 levels.

## The first ten lines (today, TypeScript)
All four type-check under `strict` and run (`today.ts`).
```ts
// 1. numbers per line ("3 4", "x=-1, y=7")
let total = 0;
for (const [a, b] of input.intRows()) total += a * b;
return total;
```
```ts
// 2. pattern per line, destructured into named locals
for (const m of input.parseLines<{ n: number; from: number; to: number }>("move {n:d} from {from:d} to {to:d}")) {
  const { n, from, to } = m!;
  stacks[to].push(...stacks[from].splice(-n));
}
```
```ts
// 3. grid, start cell, BFS to goal
const g = input.grid();
const start = g.find("S")!, goal = g.find("E")!;
return bfs(start, (p) => g.neighbors4(p).filter((q) => g.get(q) !== "#"), (p) => p.equals(goal)).goalDist;
```
```ts
// 4. blank-line-separated blocks, each parsed differently
const [head, ...rest] = input.blocks();
const seeds = ints(head);                                   // free kit functions: Input only wraps the whole text
const maps = rest.map((b) => lines(b).slice(1).map(ints));
```
Remaining boilerplate:
- **Shape 2** carries the most. The type argument repeats the pattern, and nothing checks it:
  `parseLines<[string]>("{:d}")` compiles. The `!` is needed because a non-matching line is `null`, and
  a typo in the pattern shows up much later as `NaN` or `undefined`. Findings 3 and 4.
- **Shapes 1 and 4** are already short. With `noUncheckedIndexedAccess` (a common strict setting) `a`,
  `b`, `src` and `len` become `number | undefined` and the code needs `!`s (10 errors in `today.ts`).
  Finding 9 gives exact-arity tuples. Summing still needs `.reduce((s, v) => s + v, 0)` (finding 8).
- **Shape 3** needs `!` on `find`. That is correct TS: `find` mirrors `Array.prototype.find`.
- **JS:** the same code without the type argument and the `!`s. A non-matching line in shape 2 fails
  with `TypeError: Cannot destructure property 'n' of 'm' as it is null`, with no line number. The
  captures are typed `any`, so `m.frm` is silently `undefined`.

## Findings

### 1. Reject answers that can't be right  [fix] · S
Today: `em.answer(String(result))` for anything that isn't null or undefined.

| part returns | printed | exit |
|---|---|---|
| `123456789 * 987654321 * 10` | `1219326311126352600` (true: `…690`) | 0 |
| `1e21` | `1e+21` | 0 |
| `NaN` | `NaN` | 0 |
| `0.1 + 0.2` | `0.30000000000000004` | 0 |

Proposed, in `runWith`:
```ts
if (typeof result === "number") {
  if (!Number.isFinite(result)) fail(`part ${part} returned ${result}`);
  if (Number.isInteger(result) && !Number.isSafeInteger(result))
    fail(`part ${part} returned ${result}, beyond 2^53, so it is probably rounded; compute with bigint (123n, BigInt(x))`);
  if (!Number.isInteger(result)) ctx.warn(`answer ${result} is not an integer`);
}
```
`fail` sends `error` and exits 1. `bigint` answers already print exactly.
Why: AoC answers are integers. A rounded answer that gets submitted costs a wrong-answer lockout,
while an error costs nothing.
Cost: one `typeof` per run.

### 2. `ints`/`parse` fail instead of rounding past 2^53  [fix] · S
Today: `ints("12345678901234567891")` → `[12345678901234567000]`, and `{:d}` does the same.
Proposed: throw `RangeError: ints: 12345678901234567891 exceeds 2^53; use bigInts()`. The check
runs only on digit runs of 16 or more characters (`s.length > 15 && !Number.isSafeInteger(v)`). KIT.md already says
integers are 64-bit, so no conformance case changes. (Should `{:d}` get a bigint variant? See open
question 2.)
Cost (measured, B: 200k numbers, 1.9 MB): scan without a check 13.3 ms. An unconditional
`isSafeInteger` check costs 15.0 ms (+12%). The length-gated check never runs on short numbers (guess:
less than 1%). `bigInts` takes 20.2 ms.

### 3. Infer `parse` result types from the pattern literal  [idiom] · M
Today:
```ts
input.parseLines<{ n: number; from: number; to: number }>("move {n:d} from {from:d} to {to:d}")
parse<[string, number]>("{:w} = {:d}", s)        // unchecked: any T compiles
parse("{x:d}", s)                                // → any
```
Proposed (`proto.ts`, about 15 lines of types, no run-time change):
```ts
type Holes<S extends string> = S extends `${string}{${infer H}}${infer R}` ? [H, ...Holes<R>] : [];
type HoleName<H extends string> = H extends `${infer N}:${string}` ? N : H;
type HoleType<H extends string> = H extends `${string}:${infer K}` ? (K extends "d" | "f" ? number : string) : string;
type Shape<Hs extends string[]> =
  Hs extends [] ? [] :
  HoleName<Hs[number]> extends "" ? { -readonly [I in keyof Hs]: HoleType<Hs[I]> } :     // all unnamed → tuple
  "" extends HoleName<Hs[number]> ? never :                                              // mixed → never
  { [H in Hs[number] as HoleName<H>]: HoleType<H> };                                     // all named → object
export type Parsed<P extends string> = string extends P ? any : Shape<Holes<Unescape<P>>>;

export function parse<const P extends string>(pattern: P, s: string): Parsed<P> | null;
```
```ts
const [name, x] = parse("{:w} = {:d}", line)!;            // [string, number]
for (const { n, from, to } of input.parseAll("move {n:d} from {from:d} to {to:d}")) …
input.parseAll("move {n:d} …")[0].frm;                     // error TS2551: did you mean 'from'?
```
Verified with tsc 5.9:
- tuples, objects, `{{`/`}}` escapes, and mixed patterns (`never`) all type correctly
- a dynamic pattern string gives `any`
- `noUncheckedIndexedAccess` stays clean, because tuple elements are not optional
- a 45-hole pattern checks fine, but around 60 holes hits TS2589. A tail-recursive `Holes` would
  lift that limit; AoC patterns have fewer than 15 holes.
- **JS:** with `// @ts-check`, `js/use.js` gets the same `frm` error. Today the result is `any`.

The explicit form `parse<T>(…)` can stay as a second overload, so existing code keeps compiling.
Why: the pattern *is* the type. This is the strongest feature TS has that the spec's common subset
ignores, and it changes nothing users carry between languages.
Divergence: none at run time and none in pattern syntax. Only the static types differ.

### 4. Strict `parseAll`  [spec] · S
Proposed: `parseAll(pattern, text)` and `input.parseAll(pattern)` return `Parsed<P>[]`. They throw
`parseAll: line 7 "mvoe 3 from 1 to 2" does not match "move {n:d} from {from:d} to {to:d}"`. This is the
same operation as Go's `MustParseLines` and the pending KIT.md `parse_all`. Use the spec name here, because TS
has no `Must` convention. In TS this matters more than in Go, because the `!` users write today hides
the failure until it surfaces later as `undefined`.

### 5. Type `lcm`/`crt`/`modPow`/`modInv` by their argument, like `gcd`  [fix] · S
Today: `lcm(xs): number | bigint`. Then `lcm([4, 6]) * 2` fails with *Operator '\*' cannot be applied to
types 'number | bigint' and 'number'* in TS, and in checked JS too (`js/use.js`). So every caller
narrows or casts, and at run time the type switches silently above 2^53.
Proposed (as `gcd` already does):
```ts
export function lcm(values: Iterable<number>): number;   // RangeError above 2^53: "pass bigints"
export function lcm(values: Iterable<bigint>): bigint;
export function crt(r: readonly number[], m: readonly number[]): [number, number] | null;
export function crt(r: readonly bigint[], m: readonly bigint[]): [bigint, bigint] | null;
```
The computation stays bigint internally. `toSafe` stays exported for users. The conformance
adapters already convert bigints to numbers.
Why: the type then follows the input, as it does for the operators. Mixing the two kinds is a TS error
instead of a run-time `TypeError: Cannot mix BigInt`. KIT.md's "returns number when safe" sentence
changes to "number in, number out (throws above 2^53); bigint in, bigint out".
Cost: none measurable. bigint arithmetic itself is 1.6× slower than number (F: 1e6 mod steps, 4.97 vs
8.15 ms), which is why number stays the default.

### 6. Add `tsconfig.json` to the TS template  [fix] · S
Today `templates/javascript` has `jsconfig.json` but `templates/typescript` has nothing, and the repo root
has no tsconfig either. A rendered `main.ts` checked without a config reports
`TS5097: An import path can only end with a '.ts' extension when 'allowImportingTsExtensions' is enabled`
on the SDK import, plus target errors (checked with tsc; editors use the same inferred project).
Proposed: `tsconfig.json.tmpl` with the SDK's editor settings (`target`/`lib: esnext`, `nodenext`,
`allowImportingTsExtensions`, `noEmit`, `erasableSyntaxOnly`, `strict`). `lib: esnext` is also what
types the Iterator helpers (finding 8).

### 7. Make `HashMap` and the default `memoize` key cheaper  [fix] · S
Today `HashMap` stores `Map<key, [K, V]>`: one array allocation per `set`. `bfs` keeps two of these maps
(`dist`, `parent`). `memoize` with more than one argument keys by `JSON.stringify(args)`.
Measured:

| case | today | variant | variant |
|---|---|---|---|
| D: bfs, 301×301 serpentine maze (45,600 steps) | 26.3 ms | plain `Map<key, V>` + `Map<key, K>`: 14.0 ms | number nodes: 6.0 ms; hand BFS with `Int32Array`: 0.76 ms |
| memo: 2-argument grid recursion, 90k entries | 76.9 ms (JSON key) | primitive-join key: 24.1 ms | numeric key `(x, y) => x*4096+y`: 8.2 ms; hand `Map`: 7.4 ms |

Proposed:
- `HashMap` keeps values in `Map<key, V>`, and keeps the original keys in a second map only for object keys
  (primitive keys are their own original). Search results keep their `HashMap` type, so the API is
  unchanged.
- `memoize`'s default key joins primitive arguments (`"n3\0n7\0"`) and falls back to JSON otherwise.
- The GUIDE states the numeric-key and numeric-node numbers so users know when to switch.

A `key: (p) => p.key()` option buys nothing for Points (23.6 vs 26.4 ms), because `keyOf` already
special-cases `Point`.

### 8. `range`, `sum`/`product`, and pointing at the stdlib  [idiom] · S
JS has no `range`: `Array.from({length: n}, (_, i) => i)` is the idiom, and it's ugly. Node 25 has Iterator
helpers but no `sum`.
Proposed (prototype in `proto.ts`), returning `IteratorObject` so the helpers chain:
```ts
range(10).filter((i) => i % 2 === 0).toArray();       // range(n) | range(lo, hi, step?)
sum(input.ints().values().map((v) => v * v));         // sum/product over Iterable<number> | Iterable<bigint>
combinations(xs, 2).filter(([a, b]) => a + b === 2020).toArray();   // works today; kit generators inherit the helpers
```
The GUIDE should point at what Node 25 already provides instead of the kit duplicating it:
- Iterator helpers: `.map/.filter/.take/.drop/.flatMap/.reduce/.some/.every/.find/.toArray`, and `Iterator.from`
- Set algebra: `a.union(b)`, `intersection`, `difference`, `isSubsetOf`
- `Map.groupBy` / `Object.groupBy`, `arr.toSorted()`, `arr.at(-1)`, `RegExp.escape`

There is no `zip`, `chunks`, `windows` or `enumerate` in Node 25 (`Iterator.zip` and `chunks` are not shipped). Add
`zip`, `windows(n)` and `chunks(n)` as kit free functions on `Iterable`. Never patch `Iterator.prototype`.
Cost (measured, A: first int per line → keep evens → sum):

| | 1,000 lines | 100,000 lines |
|---|---|---|
| hand loop | 77.6 µs | 9.2 ms |
| array chain (`lines().map(ints)…`) | 296 µs | 35.3 ms |
| Iterator helpers on `lines().values()` | 325 µs | 36.0 ms |
| generator `linesIter` + helpers | 329 µs | 33.9 ms |

So lazy input shaping buys nothing in V8: the cost is the per-line `ints` regex, not the intermediate
arrays. **Not proposed:** `linesIter`/`parseSeq` (Go needed them, TS doesn't). Generators do have a
cost when used for combinatorics (G: 499,500 pairs): nested loops 1.2 ms,
`for…of combinations(xs, 2)` 11.6 ms, `.map().reduce()` on it 20.6 ms. Iterating `g.entries()` is
10× slower than an indexed loop over `g.cells` (757 vs 78 µs for 40k cells). The GUIDE should say both.

### 9. Exact-arity `ints`  [idiom] · S
Proposed: `ints(text, n)` returns `Tuple<number, n>` and throws unless there are exactly `n` values:
```ts
const [x, y] = ints(line, 2);         // [number, number], even under noUncheckedIndexedAccess
```
Prototyped as `intsN` and type-checked. It follows the Go answer to open question 1 (the function is about
how many values you take) except that it is strict about extra values. See open question 1. The
conformance adapter calls `ints(i)` unchanged.

### 10. Recursion depth  [fix] · M
Measured: plain recursion overflows at a depth of 9,374, and memoized recursion at 4,980 (the wrapper adds a frame).
AoC DFS and memo recursion over a 141×141 grid can go deeper.
Options, measured:
- `node --stack-size=4000 main.ts` in `templates/typescript/adv.toml` (and the JS template) reaches
  39,160 levels. That stays below the 8 MB main-thread stack on macOS and Linux. `--stack-size=20000` segfaults.
  Windows main-thread limits: guess, needs checking.
- Run the part in a `Worker` with `resourceLimits.stackSizeMb: 256`: 1,250,074 memoized levels. A bare
  worker costs 20.6 ms to start. It needs the input, console capture and the exit code plumbed through,
  which is effort M (Rust uses the same model, with a 256 MiB thread).

Recommend the flag now and the Worker later.

### 11. Literal types on `Dir`  [idiom] · S
Proposed: `toChar(): "N" | "E" | "S" | "W"`, `arrow(): "^" | ">" | "v" | "<"`, and `Dir.fromChar(c: string)`
unchanged. `switch (d.toChar())` then gets exhaustiveness checking. The singletons stay a class, so
`d.turnLeft()` keeps working across languages. Cost: none, types only.

### 12. Document the null vs undefined rule  [idiom] · S
The kit uses both, and it is consistent once stated: **`undefined` for lookups** (`get`, `find`,
`goal`, `tryFromChar`, like `Map.get`/`Array.find`) and **`null` for failed computations** (`parse`,
`astar`, `topoSort`, `crt`, `modInv`, `Interval.intersect`, like `RegExp.exec`/`String.match`). The GUIDE
should state the rule. Changing it would gain nothing.

### 13. JavaScript: let the types help without asking for them  [idiom] · S
- `jsconfig.json` sets `checkJs: false`, so JS users get completions but never errors. Add a
  commented `// @ts-check` line at the top of `main.js.tmpl`, with a cheat-sheet note that with it, the parse
  captures, Points and the number/bigint mix are checked, and no annotations are needed (findings 3 and 5 are
  inferred from the `.ts` SDK).
- The JS template imports about 30 kit names eagerly, while the TS template imports none (the import is commented out).
  Both choices are fine, but host and guest should make the same one. Recommend the JS form for both: unused
  imports cost about nothing (a guess) and they show the user what exists.
- The JSDoc `@param {import("…/adv.ts").Input}` lines are the right choice. Add one example of
  `/** @type {Grid<string>} */` and of `@typedef` for a state object to the JS GUIDE. That is the only
  JSDoc a puzzle solution ever needs.

### 14. Smaller items  [fix] · S
- With `noUncheckedIndexedAccess`, the SDK has 84 errors (78 in kit.ts, 6 in adv.ts). These show up in the user's
  editor if they enable it in their own config. Either fix them (mostly `!` after indexing) or document the limitation.
- `Pos` is declared twice (adv.ts and kit.ts). Export it once.
- `Grid.new` exists only to mirror KIT.md's `new(...)`, and duplicates the constructor. Keep it if
  KIT.md requires it, but drop it from the cheat-sheet.
- `Grid.get(p)` with a `Point` costs the same as `get(x, y)` once the point is in cache. The dispatch is not the
  cost: stored Points are slower because of memory, fresh ones because of allocation (E: 40k `get(x, y)` 170 µs, `get(new Point)` 390 µs,
  `get(storedPoint)` 938 µs, `get(stored.x, stored.y)` 864 µs). So the overloads stay. The GUIDE can say that a
  `Point[]` of the whole grid is the slow part.

## Cross-language notes

### Convention vs. consistency (9)
| KIT.md shape | TS practice | which wins | kind |
|---|---|---|---|
| `snake_case` names | camelCase | idiom (done) | surface |
| "null if absent" | `undefined` for lookups, `null` for `exec`-like failures | idiom, documented (finding 12) | surface |
| errors as null | exceptions for bugs (`Dir.fromChar` throws; `tryFromChar` is the lenient variant) | idiom; `parseAll` throws (finding 4) | surface |
| `Grid.new(w, h, fill)` | `new Grid(w, h, fill)` | idiom; `Grid.new` is redundant | surface |
| `(x, y)` arguments | overloads `(x, y)` / `(p)` / `[x, y]` | idiom (no measurable cost) | surface |
| "integers are 64-bit" | `number` is exact to 2^53; `bigint` is a separate type | **consistency of values** must win: fail loudly instead of rounding (findings 1, 2); the *type* follows the argument (finding 5) | semantics |
| `lcm(values)` | TS takes an `Iterable` (Python: variadic) | idiom | surface |
| results as maps | `SearchResult` adds `goalDist`, `pathTo`, `parent` | fine as additions | surface |
| `(x, y)`, N E S W order, inclusive intervals, row-major sort | — | consistency | semantics |

### Strengths left unused (10)
| feature | proposal | divergence from other SDKs |
|---|---|---|
| **literal and template-literal types** | `Parsed<P>`: result types inferred from the pattern (finding 3) | none at run time or in syntax; static only. **Recommended.** |
| **tuple types** | `ints(text, n)` → `Tuple<number, n>` (finding 9); `crt` → `[number, number] \| null` | small: an optional argument |
| **overloads by argument type** | number/bigint follows the input (finding 5) | none in semantics; replaces the union return |
| **generics** | already used (`Grid<T>`, `bfs<N>`, `HashMap<K, V>`) | none |
| **destructuring** | already works for everything the kit returns; tuples and objects need no accessors | none (Go needed `Two`/`Int3`; TS needs nothing) |
| **iterator helpers** | lean on Node 25's built-ins plus `range`/`sum`/`zip`/`windows`/`chunks` (finding 8); no lazy kit API | low: `range`/`sum` are common idioms elsewhere (Go `Sum`, Python builtins) |
| **tagged templates** | prototyped `` pat`move ${int} from ${int} to ${int}` `` (typed by the holes, `tagged.ts`). **Rejected:** it invents a second pattern language, and the literal-type version already gets the typing with the shared syntax | large |
| **`using`** | **not proposed.** Nothing in a solution owns a resource: the emitter flushes at exit, and views live for the whole run. A `using frame = ctx.scope("label")` would invent protocol semantics that other SDKs lack | — |
| **bigint** | already used for `bigInts` and the number theory; finding 5 makes it typed | none |
| **`Set` methods, `Map.groupBy`** | point the GUIDE at them; don't wrap | none |

### Weaknesses accommodated (11)
- **`number | bigint` return unions** exist to honour "returns an int" for all inputs. TS can express "the
  same kind of number as the input", so the unions should go (finding 5).
- **`Grid.new` and the `sections` alias** exist only for spec parity. They are harmless, but the
  cheat-sheet shouldn't show them.
- **`toSafe`** exists only to implement the union. Keep it as a utility.
- **Not accommodations:** `HashMap`/`HashSet`/`keyOf` and `Point.key()` make up for a real JS weakness
  (no value equality), not for another language. Keep them. TS has no parallel index/name accessor
  families and no callback iteration (`HashMap.forEach` is the JS `Map` convention), so there is nothing to drop there.

### Must stay uniform (12)
- **Kit semantics pinned by conformance:**
  - the `ints` sign rule, and what `lines`/`blocks` drop
  - `parse` pattern syntax and match rules (this is why finding 3 types the *same* strings instead of using tagged templates)
  - Grid padding, neighbour order, `(x, y)` with y down, row-major Point order
  - inclusive intervals and adjacency merging, `mostCommon` and `topoSort` tie-breaks
  - `bfs` paths that include both ends
- **Answer text:** an integer answer prints as exact decimal digits in every SDK. Finding 1 enforces
  this in TS.
- **Protocol and view messages, and verbosity gating:** byte-for-byte the same across SDKs. The JS guest
  shares the host's emitter, so this is automatic for JS.
- **Names users carry between languages:** the KIT.md names, modulo case conventions (`parseAll` ↔
  `parse_all` ↔ `MustParseLines`, which is Go's convention-driven exception). New TS-only helpers
  (`range`, `sum`, `windows`) should use the names Python and Go already use.
- **Strictness behaviour:** if `parse_all` enters KIT.md, every SDK must fail on the same inputs. The
  message text can differ, but should include the 1-based line number and the line.

### Host and guest (TS ↔ JS)
- **One run-time API, with no JS facade** (confirmed by the 92/92 JS conformance run). Every
  specialisation proposed here either:
  - is run-time behaviour JS shares (findings 1, 2, 4, 7, 8, 10), or
  - is static typing that JS gets through inference when it opts into `// @ts-check` (findings 3, 5, 11).
- **Rule for the host:** never make behaviour depend on a type argument (erased in both), and never make
  an explicit type argument the *only* way to get good types, because JS can't write `parse<T>()`.
  Inferring from values (literal patterns, argument types) is the form that serves both.
- **What belongs to the guest:** only docs and template, namely the `// @ts-check` line, JSDoc examples and the
  `.js` sdk name in `hello`. No guest-specific API.

## Open questions
1. `ints(text, n)`: exactly `n` values (strict, catches `x=1, y=2, z=3` read as two) or the first `n`
   (Go's answer)? TS can type either. I lean towards strict, because `.slice(0, n)` is explicit
   when you mean it.
2. A typed big-number capture: should `{:d}` throw beyond 2^53 (finding 2), or should KIT.md gain
   `{:n}` / a bigint capture that TS types as `bigint`? It would be a spec change, useful for Go (`*big.Int`)
   and Python (no-op) too.
3. Finding 10: should the `--stack-size=4000` flag go into the template (a 4× gain, still with a limit),
   or should the 256 MB Worker be built now to match Rust?
4. Should the TS template import the kit eagerly, like JS does (finding 13)?
