# Cross-language API design: synthesis
Sources: the seven reviews in this directory (go, rust, python, typescript (+js), csharp (+fsharp), dart,
erlang (+elixir)), 2026-11-28. Numbers are the reviewers' measurements (M1 Pro / M-series, toolchains
named in each doc). This doc proposes a policy and lists the decisions it needs. Nothing here is
implemented yet.

## 1. The policy: three layers
Every review independently drew the same line. Written down, it becomes the rule for KIT.md:

| layer | what it covers | rule |
|---|---|---|
| **Semantics** | what `ints` matches, what `lines` drops, neighbour order, `(x, y)` with y down, row-major point order, inclusive intervals, tie-breaks, bfs paths include both ends, which inputs a strict call rejects, exact integer answers, every protocol/view message | **Identical everywhere.** Pinned by conformance. A language-specific extra must be *defined in terms of* a spec function (`ints_n` = `ints` + a length check), never a second implementation. |
| **Vocabulary** | function and type names (modulo case), the pattern language `{name:d}`, capture field names and order, result field names (`dist`, `goal`, `path`), highlight style names | **Identical, modulo case.** Users carry these between languages. Language-only extras keep the spec word first (`parse_as`, `ints_n`, `parse_lines!`) so they are findable. |
| **Shape** | how values reach the user's variables (unpacking, records, typed tuples, patterns), null vs option vs throw *naming*, overloading vs twins, laziness, mutability, argument order, operators, getters vs methods | **The language's idiom wins.** Each SDK should use its strengths here, and must not copy another language's workaround. |

Corollary, from the reviews: **a shape that exists only because some other language needed it should be
removed** (section 4). Go's `Int2`/`Two` must not be ported to Python; Dart's `(x, y)`/`...At(Point)` twins
copy Go's lack of overloading for no gain (measured identical speed); C#'s "no extension members" rule existed
for an F# facade that no longer needs it.

## 2. Cross-cutting findings

### 2.1 Answers can be silently wrong  (5 of 7 SDKs)
| SDK | how |
|---|---|
| TypeScript | an answer above 2^53 prints rounded and exits 0 (`…352600` instead of `…352690`); `ints`/`parse` round 20-digit input; `1e21` prints as `1e+21`, `NaN` is accepted |
| Dart | `crt` returns int max when the result doesn't fit; `lcm` wraps to a negative number |
| Python | `shoelace` loses precision above 2^53 (off by 3 on a 1e9-sided rectangle) |
| Rust | a `{:d}` capture that overflows makes `parse` return `None` (looks like "no match"); the template's release build wraps `i64` overflow silently |
| Go | (fixed) `{:d}` now panics past int64 |

This is the most important finding: an AoC answer that is wrong without an error is the worst outcome the SDK
can produce. **Proposed spec rule:** *integers are 64-bit signed; overflow, precision loss or a non-finite
answer fails loudly, never rounds or wraps.* Conformance can pin it with overflow cases (needs the error-case
mechanism from 2.2).
Separate question (D2): a big-integer capture (`{:n}` was suggested) for the puzzles that need it. Python and the
BEAM have bignums natively; TS has `bigint`; Go `*big.Int`; Dart `BigInt`; Rust has none in std.

### 2.2 Every SDK wants strict parsing  (7 of 7)
Today a non-matching line becomes null and the failure shows up later as "cannot unpack None", a nil-pointer
panic, or (Erlang/Elixir generators) a silently dropped line. All seven reviews ask for `parse_all`: parse every
line, fail on the first that doesn't match, report the 1-based line number and its text. Several also want the
same split for `find` (C# `Find` throws by default, Python `g.index(v)`, Elixir `fetch!`).
**Proposed:** KIT.md gets `parse_all` and the rule *a strict variant fails on exactly the inputs where its lenient
twin returns null*. The name of the strict form follows the language (`parse_all`, `parseAll`,
`MustParseLines`, `parse_lines!`, `adv_kit:parse_all`). Conformance needs one new case type,
`"expect_error": true`, in all ten runners (the message is not compared). Go already has it as an idiom.

### 2.3 How parse results reach variables  (the central shape question)
Every SDK wants a parsed line to land in typed local variables in one statement. The answers differ entirely,
which is the policy working as intended:

| SDK | proposal | divergence |
|---|---|---|
| Go | `p.Int3("n","a","b")`, keys `any` (done) | shape |
| Rust | `let (n, a, b): (usize, usize, usize) = p.unpack()`, `parse_as::<(Dir, u32)>(pat)`; 0 cost | shape (extra names `unpack`, `parse_as`) |
| Python | one NamedTuple-like record per pattern: `n, a, b = p`, `p.n`, `p["n"]`; faster to build (758 → 614 ns), `p["n"]` slower (13 → 74 ns), dict `match` patterns stop working | representation |
| TypeScript/JS | infer the result type from the pattern string (template-literal types, ~15 lines, no runtime change); typo in a name = compile error; JS gets it under `// @ts-check` | static only |
| C# | `var (a, b) = Ints(line)` (array deconstruct, C# 14), `r.As<string, long>()` | shape |
| F# | printf-typed `sscanf "move %d from %d to %d"` | **a second pattern syntax** |
| Dart | return `List<dynamic>`/`Map` so `for (final [int n, int a, int b] in inp.parseAll(...))` compiles | return type |
| Erlang/Elixir | nothing: list and map patterns already destructure. Elixir `~P"..."` sigil checks patterns at compile time | sigil is surface |

Two proposals were rejected by their own reviewers for creating a second pattern language: TS tagged templates
(`` pat`move ${int} from ${int}` ``) and an Elixir-only syntax. F#'s `sscanf` is the one that does introduce one.
**Proposed rule:** *the pattern language is one language*; a typed layer may sit on top of `{name:d}` patterns but not
replace them, so a pattern copied between languages matches the same lines. That makes F# `sscanf` a decision (D4).

### 2.4 Laziness: only where the language lacks it
| SDK | finding |
|---|---|
| Go | iterators needed and added: alloc-free, as fast as slice chains, ~20% slower than a hand loop |
| TypeScript | Node 25 iterator helpers already chain on the kit's generators at array speed: no lazy API |
| C# | LINQ over the kit's arrays is +7% over a loop: no `Seq` family |
| Dart | `map`/`where` on a List are already lazy (within 9% of a loop); a `sync*` producer is slower |
| Python | a generator splitter is 25% slower than `lines()`: laziness belongs in the user's genexps |
| Elixir | `Stream` = `Enum` speed for input shaping |

**Proposed:** no lazy *input* API in KIT.md. SDKs add one only where the language has no built-in lazy chaining
over collections (Go). But one lazy operation is a clear spec win: **`bfs_iter`**, a BFS that yields `(node, dist)`
as the consumer pulls. Erlang measured 19× (0.64 ms vs 11.9 ms) on "cells within N steps"; every language with
generators/iterators/streams can do it.

### 2.5 Grid search is the slow path everywhere
| SDK | kit `bfs` vs hand-written on a grid |
|---|---|
| Rust | 5× (0.99 vs 0.19 ms); a dense grid BFS ~2.5× faster than kit |
| C# | 6–8× (2.2 vs 0.29 ms), mostly dictionaries; 2.1× more from fixing the Debug build |
| Python | 2.9×, half of it building Points |
| TypeScript | 1.9× from `HashMap` allocating per entry |

And every grid search re-writes the same "neighbours that aren't walls" lambda. Three overlapping proposals:
Python `g.moves4(wall="#")`, Rust `grid_bfs`, C# `Grid.bfs(start, passable)`. **Proposed:** one spec addition,
`grid.bfs(start, passable, goal?)` with a dense distance array (same result shape as `bfs`), plus `bfs_iter` above.
`moves4` becomes unnecessary if `grid.bfs` exists; it can stay a Python idiom.

### 2.6 Immutability: KIT.md is mostly not imperative
The Erlang/Elixir review tested this directly. Search callbacks, `find_cycle`, `binary_search` are ordinary
higher-order functions; returning new values costs little (union-find 2.3–7× vs mutable `atomics`, fine at puzzle
sizes); `Counter` as a plain map and `IntervalSet` as a sorted list are *more* idiomatic than the class shapes.
Two real assumptions:
- **KIT §4 assumes a grid has one identity:** "the grid's own `set` emits a patch". With values, every grid derived
  from a shown grid keeps the link, so code that branches over grid states sends interleaved patches to one view.
  KIT.md needs wording for immutable SDKs (D7).
- **Tie order for non-scalar keys:** "natural order" for points is `(y, x)` in KIT.md, but BEAM term order compares
  `{X, Y}` x-first, so `most_common`/`topo_sort` ties on point keys differ from Rust. No case covers it (D8).

### 2.7 Divergent conventions for "no value"
null (Python/TS/Dart/Go `ok`), `Option` (Rust/F#), `undefined`/`nil` (BEAM), `TryGet`/fallback (C#, which can't
express `T?` for unconstrained `T`), throwing by default (.NET `First`, Dart `int.parse`). Every review says the
*name* follows the language and the *set of inputs* stays uniform. This is already what 2.2's rule pins; nothing
more is needed in KIT.md beyond saying so.

## 3. Uniformity the reviews added to the list
Beyond what conformance already pins:
- **Exact integer answers** as decimal digits (2.1).
- **Strict variants reject exactly the lenient twin's null inputs**, with 1-based line numbers (2.2).
- **One pattern language** (2.3).
- **`(node, cost)` order in dijkstra neighbours** (Python: with int nodes a swapped tuple runs and is wrong).
- **Docs structure:** each GUIDE has the same sections and one example per common shape, and KIT.md's name table
  links each SDK's "language-specific extras" section.

## 4. Shapes to remove (exist only for another language)
| SDK | shape | why it exists | reviewer's measured cost of removing |
|---|---|---|---|
| Dart | `(x, y)` / `...At(Point)` twins on `Grid` | Go-style no-overloading workaround | none: `getAt(Point)` = `get(x, y)` (276 vs 278 µs) |
| Dart | `Interval.len()` beside `length` | spec method name | — |
| C# | "no extension-only APIs" rule | old F# reach; F# now has a facade, and C# 14 extension methods are visible from F# | — |
| C# | `Dir` as struct, `Parsed.Deconstruct(out object…)`, null-returning `Find` | pre-C# 14 / dynamic-language imitation | — |
| TS | `number \| bigint` unions from `lcm`/`crt`/`modPow`/`modInv` | "returns an int" for all inputs | type follows the argument instead, like `gcd` |
| Erlang | `[X, Y]` lists accepted as points/intervals in the kit | only the JSON conformance adapters need it | 316 → 285 µs per 19,881 `get`s; adapters convert |
| Elixir | `Adv.Input` | tiering leftover; disagrees with `Adv.Kit.ints` on "é-1" | — |
| F# | F# lists for small results (neighbours) | copying the spec's "list" shape | BFS 3.22 → 1.82 ms with arrays |
| Python | `DefaultMap` | KIT.md: "where the language lacks one" | keep as an alias; GUIDE shows `defaultdict` |

## 5. Fixes that need no decision
Bugs and measured performance problems. Grouped by SDK; details and numbers in each doc.
- **C#/F#:** every solution builds unoptimized (SDK and lib projects in Debug): kit BFS 2.1×, `Ints` 3.1×
  faster with `Optimize=true` per project. Check that the "(at main.cs:12)" locator survives.
- **Rust:** `{:d}` overflow → `None` (GUIDE says panic); release template without overflow checks
  (profile for the solution crate only, verified); `IntervalSet::add` re-sorts per call (10.6 ms vs 35 µs);
  documented `bfs_viz(..., (ctx, "map"))` doesn't compile (E0382).
- **Python:** `g.get(p, "#")` positional default raises; `DefaultMap([])` shares one list; `IntervalSet.contains`
  linear (11.6 → 0.35 µs with bisect); `shoelace` precision; GUIDE's `memoize` cost (1.5×, measured 2.7×).
- **TypeScript/JS:** answer rounding above 2^53 (2.1); `bfs` `HashMap` 1.9×; multi-arg `memoize` keys by JSON
  (77 vs 24 ms); memoized recursion overflows at ~5k (stack-size flag or Worker); TS template lacks `tsconfig.json`;
  JS template should have `// @ts-check`.
- **Dart:** `ints`/`uints`/`floats` 45× slower than a scanner; `g[p]` 2× slower than `get`; `Grid.entries`
  (`sync*`) 6× slower; `crt`/`lcm` overflow (2.1); template claims AOT "runs faster" (starts 0.3 s faster, runs kit
  code up to 1.3× slower).
- **Erlang:** `ints` via `re` 8.4× slower than binary matching; `adv_interval_set:add` re-sorts (37×).
- **Elixir:** `Adv.Input.ints` ≠ `Adv.Kit.ints`; host errors leak as raw `ErlangError` (`Grid2D.at` →
  `fetch!`/`fetch`); `use Adv.Kit` imports every name, so a user `grid/1` fails to compile.
- **Recurring:** `IntervalSet.add`/`contains` is quadratic or linear in four SDKs (Rust, Python, Erlang, Dart's
  `length` naming). Worth one look across all SDKs.

## 6. Decisions
Each with a recommendation. The per-SDK open questions are folded in where they belong.

| # | decision | recommendation |
|---|---|---|
| D1 | Adopt the three-layer policy (section 1) as a section of KIT.md, including "remove shapes that exist only for another language" | yes |
| D2 | Exactness rule (2.1) in KIT.md + conformance overflow cases. And: add a big-integer capture `{:n}`? | rule: yes. `{:n}`: not now; the rule makes overflow loud, which is enough until a puzzle needs it |
| D3 | `parse_all` + strict-twin rule (2.2), with an `expect_error` case type in all runners. Extend to `find` (throwing twin)? | yes to both; strict-`find` naming per language (C# `Find` throws + `TryFind`, Python `index`, Elixir `fetch!`) |
| D4 | One pattern language (2.3): no SDK gets a second pattern syntax as its main parser. F# `sscanf`? | adopt the rule; F# gets `As`-style typed tuples instead of `sscanf` (typed, keeps patterns copyable; sscanf's `%d` is also 32-bit by default) |
| D5 | Python named results: records instead of dicts? | yes: unpacking, hashable, faster to build; mapping `match` on named results is the loss |
| D6 | `grid.bfs(start, passable, goal?)` (dense) and `bfs_iter` as spec additions (2.4, 2.5) | yes for `grid.bfs`; `bfs_iter` yes, yielding `(node, dist)` only, no viz in v1 |
| D7 | KIT §4 wording for immutable SDKs: "the patch comes from the `set` that produced the shown value"; document the branching hazard | yes |
| D8 | Tie order for non-scalar keys (points) in `most_common`/`topo_sort` | spec says "unspecified for non-scalar keys" rather than adding comparators to every SDK |
| D9 | Fixed-size helpers (Rust `ints_n`, TS `ints(text, n)`, C# deconstruct): exact length or first N? Go chose "first N / named indices" | **first N, uniformly**, so the feel matches Go's answer; exact length is available through each language's own destructuring (`let [a, b] = ..[..] else`, Python `a, b = ...`) |
| D10 | Rust: accept `Result`/`Option` as answers (enables `?`), at the cost of arbitrary `Display` types as answers | yes; wrap other types with `.to_string()` |
| D11 | Minimum versions: Python 3.12 (PEP 695 generics, `batched`); OTP 28 (strict generators `<:-`) | Python 3.12 yes; OTP 28 yes (strict generators are the BEAM's own answer to 2.2) |
| D12 | Dart `Dir`/C# `Dir` as enums with extension members; Python `Dir` as a Point-valued enum (`p + Dir.E`, breaks `Dir((d+1) % 4)`) | C# and Dart yes; Python no (the break isn't worth `p + Dir.E` over `p.step(d)`) |
| D13 | Elixir grid as a struct with `Enumerable`/`Access`/`Inspect` (host names `'Elixir.Adv.Grid2D'`, +8% per `get`); `use Adv.Kit` imports only aliases | yes; aliases only |
| D14 | Dart `String` extension (`line.ints()`) exported by default; Rust `Shape` on `&str` | yes for both: one calling style for nested input |
| D15 | C# build: `Optimize=true` per project, or `-c Release` in manifests | per project (keeps one artifact dir) |

## 7. Suggested order of work
1. **Fixes (section 5)**, per SDK, no spec change. The C# Debug build, the silent-wrong-answer cases and the Elixir
   bugs first.
2. **Spec change in one go:** the policy section, the exactness rule, `parse_all` + `expect_error`, `grid.bfs`,
   `bfs_iter`, the §4 and tie-order wording. Then every SDK implements them (conformance enforces it).
3. **Shape work per SDK (sections 2.3, 4 and the D-items):** removing accommodated shapes and adding the idiomatic
   layers. These are independent per language and can run in parallel.
