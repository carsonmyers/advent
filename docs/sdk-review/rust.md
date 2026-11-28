# Rust SDK review
Toolchain: rustc/cargo 1.97.1 (edition 2024; `lang.toml` minimum 1.85). Reviewed: 2026-11-28.
Measurements: Apple M1 Pro (darwin/arm64), `--release`, a small harness (median of 15 samples,
`std::hint::black_box`) in `solutions/lang-dev/rust-review/src/bin/{bench,bfsvar}.rs`. The
prototypes marked *[proto]* are in `solutions/lang-dev/rust-review/src/lib.rs`. They are built on
the SDK's public API only, so the numbers show what the proposal costs before it is moved into the
SDK.

## Summary
- The Rust SDK is already the most idiomatic of the ports. It has `Option` everywhere, iterators for
  neighbours, positions and combinations, one `Key` trait for lookups by index or by name (so no
  parallel accessor families), `Index<Pos>` on `Grid`, operator overloading on `Point`/`Dir`,
  `FromIterator` on `Counter`/`IntervalSet`, and a `memoize` that costs nothing (measured).
- The biggest gap is **typed destructuring**. `Parsed` is a dynamic bag of `Val`, because the spec
  was written for languages that return lists and dicts. Rust can put a pattern's captures straight
  into `(usize, usize, char)` or `[i64; 3]` through traits, at no measured cost.
- Const generics (`ints_n::<2>`, `combinations_n::<2>`) give pattern-destructurable arrays, and they
  are 1.6–1.8x faster than today's `Vec` per line or per item, or up to 29x faster when the compiler
  doesn't remove the `Vec` allocation.
- Parts cannot return `Result`, so `?` is unusable in solutions. An `Answer` trait plus a 40-line
  `kit::Error` with `#[track_caller]` gives `?` that reports the `file:line` of the `?` (verified).
- Fixes: `{:d}` overflow in `parse` silently gives `None` (the GUIDE says it panics).
  `IntervalSet::add` re-sorts on every call (2000 adds take 10.6 ms, against 35 µs for one merge).
  Release builds wrap `i64` overflow silently, because the template doesn't turn on `overflow-checks`.

## First ten lines (SDK as it is today)
All four compile and were run on sample inputs (`src/bin/shapes.rs`).

```rust
// 1. numbers per line: `3 4`, `x=-1, y=7`
fn part1(inp: &Input, _: &mut Ctx) -> i64 {
    let mut total = 0;
    for r in inp.int_rows() {
        let [x, y] = r[..] else { panic!("expected 2 ints, got {r:?}") };   // std slice pattern
        total += x * y;
    }
    total
}

// 2. pattern per line, destructured into named locals
for p in inp.parse_lines("move {n:d} from {a:d} to {b:d}") {
    let p = p.expect("line does not match");                 // no line number, no text
    let (n, a, b) = (p.usize("n"), p.usize("a"), p.usize("b"));
    ...
}

// 3. grid, start cell, BFS to the goal
let g = inp.grid();
let (s, e) = (g.find(&'S').unwrap(), g.find(&'E').unwrap());
let r = bfs(s, |&p| g.neighbors4(p).filter(|&q| g[q] != '#'), |&p| p == e);
r.goal_dist().unwrap()

// 4. blocks, each parsed differently
let blocks = inp.blocks();
let [rules, updates] = &blocks[..] else { panic!("expected 2 blocks") };
let rules: Vec<(i64, i64)> = parse_lines("{:d}|{:d}", rules).into_iter()
    .map(|p| { let p = p.unwrap(); (p.int(0), p.int(1)) }).collect();
let updates = int_rows(updates);
```
The boilerplate that is left: `let [x, y] = r[..] else { panic!() }` (a std idiom, but not shown
anywhere in the docs), `p.expect(..)` on every line with no position information, a separate
accessor call per capture, the re-wrapping into a tuple in shape 4, and the switch in shape 4 from
methods (`inp.int_rows()`) to free functions (`int_rows(updates)`), because a block is a `String`
and not an `Input`. Shape 3 is already as short as it gets.

The same shapes with the proposals below:
```rust
for [x, y] in inp.lines().into_iter().map(ints_n) { total += x * y; }            // F2
for (n, a, b) in inp.parse_as::<(usize, usize, usize)>("move {:d} from {:d} to {:d}") { .. } // F1
let rules: Vec<(i64, i64)> = parse_as("{:d}|{:d}", rules).collect();             // F1
let updates = updates.int_rows();                                               // F6
```

## Findings

### 1. Typed unpacking of `Parsed` (`FromCapture`, `Unpack`)  [idiom] · M
Today:
```rust
let p = p.unwrap();
let (n, a, b) = (p.usize("n"), p.usize("a"), p.usize("b"));
let d = Dir::from_char(p.char(0)).unwrap();
```
Proposed (prototype in `lib.rs`, about 90 lines):
```rust
pub trait FromCapture: Sized { fn from_capture(v: &Val) -> Option<Self>; }
// i8..i128, u8..u128, usize, isize (range-checked with TryFrom), f64, String, char (exactly 1), Dir
pub trait Unpack: Sized { fn unpack(vals: &[Val]) -> Option<Self>; }
// tuples of FromCapture up to arity 6 (placeholder order, exact length), [T; N]

impl Parsed {
    pub fn unpack<T: Unpack>(&self) -> T;                 // panics: "cannot unpack [..] as (u8, char)"
    pub fn at<T: FromCapture>(&self, k: impl Key) -> T;    // p.at::<u8>("n"), p.at::<Dir>(0)
}
pub fn parse_as<T: Unpack>(pattern: &str, text: &str) -> impl Iterator<Item = T>; // strict, see F3
impl Input { pub fn parse_as<T: Unpack>(&self, pattern: &str) -> impl Iterator<Item = T> + '_; }

let (n, a, b): (usize, usize, usize) = p.unpack();
let [x, y, z] = p.unpack::<[i64; 3]>();
let (d, n): (Dir, u32) = parse("{:w} {:d}", "U 3").unwrap().unpack();
for (n, a, b) in inp.parse_as::<(usize, usize, usize)>("move {n:d} from {a:d} to {b:d}") { .. }
```
Named patterns unpack in placeholder order, so naming stays useful as documentation. `p.int`,
`p.usize`, `p.str` and the rest stay as they are: they are the spec-shaped API, and `p.str` borrows
where `String: FromCapture` copies.
Why: it turns "one accessor call per capture" into one statement with types the compiler checks, and
it reaches every integer width (`u8`, `u32`, `i128` within the `i64` range) without casts.
Cost (measured, 1000 lines `move {n:d} from {a:d} to {b:d}`): `parse_lines` + 3× `p.usize(name)`
takes 188 µs, and 158 µs with index keys. `parse_as` with a precompiled pattern takes 152 µs, so the
typed unpack itself is free. (The prototype `parse_as` that recompiles the pattern on each call
takes 246 µs; `Pattern::new` costs 84 µs. In the SDK it would use the existing thread-local cache.)
Divergence: additive. The names `unpack`/`at`/`parse_as` are Rust-only, and the semantics are
exactly `parse` followed by a conversion.

### 2. Const-generic arrays: `ints_n`, `combinations_n`  [idiom] · S
Today: `let [x, y] = r[..] else { panic!() }` after `ints` has allocated a `Vec`, and
`combinations(&xs, 2)` yields a `Vec<T>` (a clone of each item) per pair.
Proposed:
```rust
pub fn ints_n<const N: usize>(text: &str) -> [i64; N];   // exactly N, else panics with the text
impl Input { pub fn int_rows_n<const N: usize>(&self) -> Vec<[i64; N]>; }
pub fn combinations_n<T, const K: usize>(items: &[T]) -> impl Iterator<Item = [&T; K]>;
// plus `pairs(items)` = combinations_n::<_, 2>

for [x, y] in inp.lines().into_iter().map(ints_n) { .. }   // N inferred from the pattern (verified)
for [a, b] in combinations_n(&xs) { .. }
```
Why: arrays destructure in `for` and `let` without `else`, and `N` is inferred from the pattern.
Cost (measured):

| case | today | proposed | hand-written |
|---|---|---|---|
| 1000 lines `x=N, y=-M` → Σ x·y | `int_rows` 63.7 µs | `ints_n::<2>` 37.7 µs | `split_once`+`parse` 31.2 µs |
| 1000 `move` lines → 3 ints | `parse_lines` 158–188 µs | `ints_n::<3>` 46 µs | `split_whitespace` 108 µs |
| 499 500 pairs → Σ a·b | `combinations` 487 µs* | `combinations_n` 265 µs | nested loops 164 µs |

\* With `overflow-checks` on, `combinations` takes **7.6 ms** against 573 µs for `combinations_n`.
In the default release build, LLVM removed the per-item `Vec` allocation in this simple loop. It
can't count on that in a real loop body, so 7.6 ms is the more honest figure for the allocating
version.
Divergence: additive. The names carry the spec stem plus `_n`; the semantics are `ints` plus a
length check.

### 3. Strict parsing with the line number  [spec + idiom] · S
Today `parse_lines` returns `Vec<Option<Parsed>>`, so every loop needs `p.unwrap()`, and a typo in
the pattern fails with "called `Option::unwrap()` on a `None` value" and no line or text.
Proposed: the Go review's `parse_all` (KIT.md, spec). In Rust that is
`parse_all(pattern, text) -> Vec<Parsed>`, which panics with
`line 17: "move 3 from 1 tox 2" does not match "move {:d} from {:d} to {:d}"`. `parse_as` (F1) is
strict in the same way. Add `Input::parse_all` too.
Why: input that doesn't match is a bug. This matches the panicking style of the rest of the kit.

### 4. `{:d}` overflow returns `None` instead of panicking  [fix] · S
Today: `parse("{:d}", "99999999999999999999")` → `None` (verified). `Pattern::parse` does
`Val::Int(m.parse().ok()?)`, so an overflowing capture looks like a line that doesn't match.
`ints` panics with `kit: integer "…" does not fit in i64`, and the GUIDE says both panic.
Proposed: panic with the same message as `ints` (`kit: capture {name} = "…" does not fit in i64`).
The same applies to `{:f}`, which can't fail after the regex has matched.

### 5. Answers can be `Result`/`Option`, so `?` works in parts  [idiom] · M
Today `run` requires `FnOnce(&Input, &mut Ctx) -> A where A: Display`. A part can't use `?`, so
`s.parse::<i64>()?` and `g.find(&'S').context("no start")?` are impossible, and every fallible step
is `.unwrap()`.
Proposed (prototype in `lib.rs`, verified):
```rust
pub trait Answer { fn answer(self) -> Result<String, String>; }
// impl for every integer type, f64, String, &str, char  (concrete impls: a blanket
// `impl<T: Display>` would conflict with `impl Answer for Result<..>` under coherence)
impl<T: Answer, E: Display> Answer for Result<T, E> { .. }
impl<T: Answer> Answer for Option<T> { .. }        // None -> error "no answer (None)"

pub struct Error { msg: String, at: &'static Location<'static> }   // anyhow-lite, no std Error impl
impl<E: std::error::Error> From<E> for Error { #[track_caller] fn from(e: E) -> Self { .. } }
pub trait Context<T> { fn context(self, msg: &str) -> Result<T, Error>; }  // on Option
pub type Result<T, E = Error> = std::result::Result<T, E>;

fn part1(inp: &Input, _: &mut Ctx) -> kit::Result<i64> {
    let s = inp.grid().find(&'S').context("no start cell")?;
    Ok(inp.trim().parse::<i64>()? * s.x)
}
// error message: "invalid digit found in string (at src/main.rs:34:60)"  <- location of the `?`
```
Why: `?` is Rust's error idiom. With `#[track_caller]` on `From::from`, the reported location is the
`?` itself (verified on 1.97), which is as good as today's panic location.
Cost: a part that returns a user type implementing only `Display` no longer compiles. It needs
`.to_string()` or an `impl Answer`. No runtime cost. Honest value: medium. `unwrap()` already
reports a location through the panic hook, so the gain is idiom and nicer messages, not capability.
Divergence: Rust-only. No protocol change: the failure is the same `error` message.

### 6. Input shaping on any `&str` (extension trait)  [idiom] · S
Today `Input` has `ints()`, `grid()`, `int_rows()` and the rest, but a block (`String`) or a line
(`&str`) needs the free functions, so solutions switch styles mid-function (shape 4).
Proposed: `pub trait Shape { fn ints(&self) -> Vec<i64>; fn ints_n<const N: usize>(&self) -> [i64; N];
fn int_rows(&self); fn grid(&self); fn digit_grid(&self); fn blocks(&self); fn words_vec(&self);
fn parse_all(&self, pat); fn parse_as<T>(&self, pat); }` for `str`, in the prelude. `Input`'s
inherent methods stay.
Std methods that already exist (`lines`, `chars`, `parse`, `split_whitespace`) can't be overridden
by a trait, because inherent methods win. So the trait must not reuse those names: `block.lines()`
remains std's iterator. On a block that is harmless, since a block has no trailing blank lines and
the two splitters agree there.
Divergence: Rust-only spelling of spec functions. The semantics are the free functions.

### 7. std trait impls the kit is missing  [idiom] · S
- `TryFrom<char>` and `FromStr` for `Dir`, so that `let d: Dir = c.try_into()?` works, and so that
  `Dir` is a `FromCapture` (F1). Prototype on a newtype in `lib.rs`.
- `From<[i64; 2]> for Point` (pairs with `ints_n::<2>`), and `FromStr for Point` (`"3,4"`).
- `IntoIterator for &Grid<T>` (= `iter()`), `iter_mut()` (not instrumented, like `get_mut`), and
  `count_by(f)`.
- `Index<&K> for Counter` and `FromIterator<(K, i64)>`.
- `From<&GridView> for Viz`, so that `let v = g.show(ctx, "map"); bfs_viz(s, n, goal, &v)`. Today the
  docs need `(&*ctx, "map")`, because `(ctx, "map")` moves the `&mut Ctx` into the tuple and `ctx`
  can't be used afterwards (verified: E0382). The `From<(&mut Ctx, &str)>` impl that exists can never
  be used without that problem.
Divergence: none. These add ways in, not names.

### 8. Typed grids from `TryFrom<char>`  [idiom] · S
Proposed: `inp.grid_of::<T: TryFrom<char>>()`. It panics with `(x, y)` and the char on a cell that
doesn't convert. Padding uses `T::try_from(' ')` and fails only if the rows are ragged and `' '`
doesn't convert.
```rust
#[derive(Clone, Copy, PartialEq)] enum Tile { Wall, Open, Start }
impl TryFrom<char> for Tile { .. }
let g: Grid<Tile> = inp.grid_of();
match g[p] { Tile::Wall => .., Tile::Open | Tile::Start => .. }
```
Why: exhaustive `match` on an enum is much safer than comparing `char`s. Today this is
`Grid::parse_with(&inp, |c| Tile::try_from(c).unwrap())`, which is documented nowhere and gives no
position on failure.
Divergence: a Rust generalisation of `grid`/`digit_grid`.

### 9. Turn on overflow checks in the template  [fix] · S
Today the template has no profile, and solutions are built and run with `--release`, so `i64`
overflow in solution code **wraps silently** (verified: `i64::MAX + 1` prints
`-9223372036854775808`). The GUIDE doesn't mention it.
Proposed, in `templates/rust/Cargo.toml.tmpl` (verified that cargo accepts it and that the solution
then panics with `attempt to add with overflow` at the source line):
```toml
[profile.release]
overflow-checks = true
[profile.release.package."*"]
overflow-checks = false      # keep the kit and its dependencies at full speed
```
Cost (measured with checks on for *all* crates, which is the worst case): input shaping and parsing
+0–8%; memoize +4%; BFS +28%; the tight nested-loop sum +77%. With the profile above, only the
solution's own arithmetic pays.

### 10. `IntervalSet::add` is O(n log n) per call  [fix] · S
Today `add` pushes the new interval and re-runs `Interval::merge` (a full sort) every time. 2000
random adds: **10.6 ms**. `collect::<IntervalSet>()` over the same intervals: 35 µs.
Proposed: find the overlap range with `partition_point`, splice in one merged interval (O(log n +
k)), and point the GUIDE at `collect()` for bulk building.

### 11. Search cost and a dense grid path  [spec candidate + GUIDE] · M
Measured on a 141×141 grid, corner to corner:

| version | time |
|---|---|
| kit `bfs` (two `FastMap`s: dist and parent) | 0.99 ms |
| one `FastMap<N, (dist, parent)>` | 0.75 ms |
| dense `Grid<u32>` dist + `Grid<Option<Point>>` parent | 0.39 ms |
| hand-written: `VecDeque` + `Vec<u32>`, no parents | 0.19 ms |

Proposed: (a) [fix, S] merge `dist` and `parent` into one map internally. `SearchResult` keeps its
fields by building `dist` at the end, or exposes accessors (−24%). (b) [spec, M] a grid BFS,
`grid_bfs(grid, start, passable, goal?)`, with dense storage returning distances as a `Grid`. It
would be about 2.5x faster in Rust and probably helps every language (guess). (c) The GUIDE
states the 5x gap to a hand-written loop.

### 12. Discoverability  [idiom] · S
- The template's cheat sheet doesn't show slice patterns, `parse_lines(..)` with `unwrap`, `bfs`,
  `Point`/`Dir`, `Counter`, or `memoize`. It uses `sections` while the GUIDE uses `blocks`. Pick one
  (`blocks`) in the docs.
- The template returns `i64` and casts (`lines.len() as i64`). `-> impl std::fmt::Display` (or
  `impl Answer` after F5) removes the cast.
- No test scaffold. `Ctx::silent()` exists, so add to the template:
  `#[cfg(test)] mod tests { const SAMPLE: &str = "..."; #[test] fn p1() { assert_eq!(part1(&SAMPLE.into(), &mut Ctx::silent()).to_string(), "..."); } }`.
- The GUIDE's "Using it" example is about instrumentation. Add one 3–5 line example per shape (the
  four above).
- The `memoize` doc example annotates `rec: &mut dyn FnMut(u64) -> u64`, which isn't needed:
  `memoize(|rec, n: u64| ..)` infers it (verified). The real gotcha is undocumented: a literal
  base case (`1`) makes `V = i32`, so write `1u64`.
- `inp.parse::<i64>()` fails with "method takes 0 generic arguments", because `Input::parse(pattern)`
  shadows `str::parse` through `Deref`. Document `inp.trim().parse::<T>()`.

### 13. Performance claims in the GUIDE  [fix] · S
The GUIDE says SipHash is "slow" for puzzle keys. Measured, the memoized 300×300 recursion takes
2.02 ms with `FastMap` and 5.05 ms with std `HashMap` (2.5x). `memoize` has no overhead over a
hand-written `fn` + `&mut FastMap` (2.02 vs 2.02 ms). `parse` costs ~130 ns per line (compiled) and
~165 ns through the cache. `Pattern::new` costs 84 µs, so a pattern must not be compiled per line.
`blocks()` allocates (23 µs for 300 blocks, against 3 µs for a borrowed `split`); that doesn't
matter at puzzle sizes. Add these numbers with the benchmark name and machine.

Not proposed: borrowed `blocks` (CRLF input forces a copy, and 23 µs is irrelevant). A lazy
`lines`/`ints` in place of the `Vec` versions: the lazy versions are about 40% faster, but that is
20–30 µs per 1000 lines, and changing the return type breaks `.len()`/indexing. `ints_n` gets most
of the gain. `IndexMut` on `Grid`: `g[p] = v` is the Rust idiom, but it can't patch a shown view, so
it would make the uninstrumented path the natural one and silently break visualisation (see 9 below).

## Cross-language notes

### Convention vs. consistency (9)
| place | KIT.md shape | Rust practice | which wins here |
|---|---|---|---|
| `Input::lines`/`chars` | list | `str::lines`/`chars` return iterators | **spec name (surface), spec semantics.** `kit::lines` drops *all* trailing empty lines and `str::lines` only the final terminator (`"a\n\nb\n\n\n"` → kit `[a, "", b]`, std `[a, "", b, "", ""]`). Keep the `Vec` and the name, and document the difference. |
| `Input::parse(pattern)` | `parse` | `parse::<T>()` is FromStr | Surface conflict, but it only causes a compile error, never wrong behaviour. Keep the spec name and document `trim().parse()` (F12). |
| null | `null` | `Option` | Already `Option` (spec explicitly allows it). |
| errors | null or "fails" | `Result` in libraries, `panic` in puzzle code | Panics stay for kit misuse and malformed input (puzzle code wants to fail loudly). `Result` belongs at the *part* boundary (F5), not in kit signatures. |
| mutation | `set(x, y, v)` | `g[p] = v` (`IndexMut`) | **Consistency wins.** `set` is what patches views (KIT §4). `IndexMut` would bypass instrumentation silently. |
| coordinates | `(x, y)`, Point ordered `(y, x)` | `Vec<Vec<T>>` is `g[y][x]`; `#[derive(Ord)]` on `{x, y}` orders by `x` | **Consistency wins** (conformance pins `point_sort`, neighbour order, `find` order). The hand-written `Ord` is the one surprise for Rust users and is documented. `g.row(y)[x]` covers the row-slice habit. |
| integer types | int = 64-bit | `usize` for indices/lengths | Values stay `i64`; dims/indices are `usize` (already). `uints` returning `i64` is odd in Rust. Leave the type (the spec value set is the same) and give width choice through `FromCapture`/`at::<usize>` (F1). |
| argument order | `parse(pattern, s)` | `Regex::new(p).captures(s)`: pattern first too | Already consistent with both. |
| equality / lookup | `find(v)` | slice API takes `&T` (`contains(&x)`) | Rust idiom (`find(&'S')`), already. |
| optional params | `bfs(start, nbrs, is_goal?)`, `viz=` | no optional args | Twins (`bfs`/`bfs_all`, `bfs`/`bfs_viz`) are the right Rust answer. A builder would be heavier for the common call. |
| results | `{dist, goal, path}` | struct with pub fields | Already (`SearchResult`, `AstarResult`). |
| `Counter.add(k, n=1)` | default arg | no defaults | `add(k, n)` + `inc(k)`. Fine. |
| part signature | (protocol) | `&Ctx` would do: every `Ctx` method takes `&self` | `&mut Ctx` costs the `(&*ctx, "map")` reborrow. Not worth breaking every solution; fix with `From<&GridView> for Viz` (F7). |

Rule I'd apply: surface (names, how optionality is spelled, panics vs `Result` at the edges) follows
Rust. Anything conformance observes (what is matched, dropped, ordered, padded) follows KIT.md.

### Strengths left unused (10)
Ordered by value, with how far each diverges. Scale: **0** = std trait impls, no new names;
**1** = additive Rust-only names built on a spec stem, semantics defined by spec functions;
**2** = changes the shape of an existing entry point in Rust; **3** = different semantics (never).

| # | strength | proposal | divergence |
|---|---|---|---|
| F1 | traits as type-directed conversion (`FromStr`-like) | `FromCapture`/`Unpack`, `p.unpack::<(usize, usize, char)>()`, `p.at::<u8>(k)`, `parse_as::<T>` | 1 |
| F2 | const generics + array patterns | `ints_n::<N>`, `int_rows_n`, `combinations_n::<K>`/`pairs` | 1 |
| F5 | `?` / `Result` / `#[track_caller]` | `Answer` for `Result`/`Option`, `kit::Error`, `Context` | 2 (part return type) |
| F6 | extension traits | `Shape` for `str`: `block.ints()`, `line.ints_n()`, `block.grid()` | 1 |
| F8 | enums + exhaustive `match`, `TryFrom` | `grid_of::<Tile>()` | 1 |
| F7 | std conversion traits | `TryFrom<char>`/`FromStr` for `Dir`, `From<[i64; 2]>` for `Point`, `IntoIterator for &Grid` | 0 |
| — | slice patterns | `let [a, b] = r[..] else {..}`, `let [x, y] = &blocks[..] else {..}`: works today and needs only the GUIDE | 0 |
| — | iterator adaptors | already used for `neighbors4/8`, `positions`, `iter`, `rows`, `combinations`. `find_all` could be lazy, but the gain is small. Left as is. | — |

Not proposed: a `#[derive(Parse)] #[pattern("move {n:d} from {a:d} to {b:d}")] struct Move {..}`
proc-macro. It is the most "Rust" answer for named captures, but it needs a proc-macro crate (`syn`,
`quote`) and adds several seconds to a cold build (guess). Positional `unpack` gets 90% of the
value. Also not proposed: replacing the regex engine in `Pattern` with a hand-written matcher. The
placeholder set is simple enough, and it would drop the `regex` dependency and probably beat the
~130 ns/line (guess), but it's a rewrite with conformance risk and not an ergonomics change.

### Weaknesses accommodated (11)
- **`Parsed` as a dynamic `Val` bag with per-type getters** exists because Python/TS/Go return
  lists and maps. Keep it: it backs `to_json` for conformance, and name lookup is useful. But make
  typed `unpack`/`parse_as` the documented primary path (F1). The index/name split that Go had to
  deal with is already solved in Rust by the `Key` trait. Don't add parallel families.
- **`(ctx, "id")` tuple as the `viz` argument** mirrors Python's `viz=(ctx, id)` keyword. In Rust it
  collides with `&mut Ctx` (E0382). Keep it for familiarity, and add `&GridView` (F7) as the
  idiomatic form.
- **`memoize(|rec, k| ..)`** mirrors Python's decorator. It costs nothing (measured), so keep it,
  but show the plain `fn f(cache: &mut FastMap<K, V>, ..)` form next to it in the GUIDE. It is just
  as fast and is what Rust users write.
- **`sections` as an alias of `blocks`**: the spec carries two names. Keep the alias for
  cross-language memory, and use one name in Rust docs/templates.
- **Everything returns owned collections** (`[T]` in the spec): fine in Rust where it borrows
  (`Vec<&str>` from `lines`/`words`). `blocks` owns because of CRLF. Not worth changing.
- **`uints` as `i64`** follows "int is 64-bit signed". Harmless; F1 covers other widths.
- Correctly *not* accommodated already: `DefaultMap` is omitted in favour of
  `entry().or_default()`, and searches take `impl IntoIterator` rather than lists.

### Must stay uniform (12)
- **Conformance semantics, exactly:** the `ints` sign rule; what `lines` strips and drops; `blocks`
  splitting; grid padding with `' '` and `digit_grid` `-1`; neighbour order (N, E, S, W / N, NE, …);
  row-major `find`/`find_all`/`positions`; Point ordering `(y, x)`; `(x, y)` coordinates with `y`
  down; `Dir` chars and deltas; `most_common` tie-break; inclusive intervals with adjacent merging;
  `topo_sort` smallest-first; itertools order; half-open `binary_search`; smallest non-negative
  `crt`. Every Rust specialisation must be *defined in terms of* these (`ints_n` = `ints` + length
  check, `parse_as` = `parse` + conversion), never re-implement a different matcher.
- **The pattern language** (`{}`, `{name}`, `{:d}`, `{:f}`, `{:w}`, `{{`/`}}`, whole-string match,
  no mixing of named and unnamed), so a pattern copied between languages matches the same lines.
- **Strictness as behaviour, not text:** strict variants fail on the same inputs everywhere and give
  the 1-based line number. The message wording is free.
- **Protocol and views:** view ids, highlight style names (`frontier`/`visited`/`path`), frame
  cadence of the `*_viz` searches, gating by verbosity, and `error`/exit-code mapping (a `Result`
  error from F5 must become the same `error` message and exit code as a panic).
- **Spec names as the stem of every extra:** `parse_as`/`parse_all`/`ints_n`/`grid_of`/
  `combinations_n` keep the spec word first, so someone who knows `ints` in Python finds `ints_n` in
  Rust. KIT.md's name table should link each SDK's GUIDE section of language-specific extras.

## Open questions
1. F5 (`Result` answers): accept the loss of "any `Display` type" as an answer type? The
   alternative, a second `run_result`, avoids the break but doubles the entry point.
2. `ints_n`/`unpack` length: exact (panic on extra values, as proposed and as in the prototype) or
   "first N"? The Go answer was "the number of return values, ignore the rest". If uniformity of
   *feel* matters, Rust should match it, but Rust's array patterns make "exact" the natural reading.
3. Should `grid_bfs` (F11b) go into KIT.md as a spec operation, or should Rust only merge its two
   maps (F11a) and document the hand-written dense loop?
4. Overflow checks (F9): the solution crate only (as proposed), or also the kit (+28% on BFS)?
