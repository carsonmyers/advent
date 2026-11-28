# Go SDK review
Toolchain: Go 1.27.4 (bench), SDK pinned to 1.22 today. Reviewed: 2026-11-28.
Measurements: Apple M-series (darwin/arm64), `go test -bench -benchmem -count 3`, medians.

## Summary
- `Parsed` has two parallel accessor families (`Int(i)` / `IntOf(name)`) and no multi-value
  accessors, so pulling three captures out takes three lines. One `any`-keyed family plus
  `Int2`/`Int3` fixes both, at +0.3–0.5 ns per call.
- There is no lazy input shaping. Go 1.23+ iterators give allocation-free pipelines that run as fast
  as the slice helpers (not faster) and about 20% slower than a hand-written loop.
- Missing everyday shortcuts: a panicking `Atoi`, `Sum`/`Product`, destructuring a short slice,
  and a strict `ParseLines` that fails on a non-matching line instead of returning nil.
- Requires raising the minimum Go version to **1.24** (not 1.23): `strings.Lines`, `SplitSeq` and
  `FieldsSeq` are 1.24.

## Findings

### 1. One accessor family keyed by `any`  [idiom] · S
Today:
```go
n, from, to := p.IntOf("n"), p.IntOf("from"), p.IntOf("to")
x := p.Int(0)
```
Proposed: `Int`, `Int64`, `Float`, `Str` and `Any` take `k any`: an `int` is an index, a `string`
is a name, anything else panics with `kit.Parsed: key must be int or string, got float64`.
`IntOf`, `FloatOf`, `StrOf` stay as `// Deprecated:` wrappers for one release.
```go
x, n := p.Int(0), p.Int("n")
```
Why: the index and name forms are the same operation. Go has no method type parameters, so `any`
is the only way to have one name.
Cost (measured): index key 2.5 → 3.0 ns; name key 7.5 → 7.8 ns; 0 allocs either way (an `int` or
`string` constant boxed into `any` doesn't allocate here). The cost is losing compile-time checks:
`p.Int(1.5)` compiles and panics at run time.

### 2. Multi-value accessors  [idiom] · S
Proposed:
```go
n, from, to := p.Int3("n", "from", "to")
x, y := p.Int2(0, 1)
all := p.Ints()            // every capture as []int; panics on a non-numeric capture
```
Also `Str2`/`Str3`. `Int4` and up are left out: past three, `p.Ints()` with indexing reads better.
Why: Go can't destructure a slice, so fixed-arity returns are the idiomatic way (compare
`strings.Cut`, `iter.Seq2`). `Int2`/`Int3` is shorter than `Intx2` and matches Go's numbered names.

### 3. `Int64` (and what it does and doesn't buy)  [idiom] · S
Proposed: `p.Int64(k)`, `kit.Ints64(text) []int64`, `in.Ints64()`.
Why: it saves the `int64(...)` cast at call sites that need that type (`math/big`, `time`,
`MemoryView`). It adds **no range**: `int` is 64 bits on every platform Go supports for this tool.
Values that really overflow (large products, CRT) need `*big.Int`. Today only `CRTBig` has that,
and `{:d}` panics if a capture doesn't fit in an `int`. See open question 2.

### 4. Destructure a short slice  [idiom] · S
Proposed (generic helpers):
```go
a, b := kit.Two(kit.Ints(line))       // panics unless len == 2
w, h, d := kit.Three(in.Ints())
```
Why: "two numbers on a line" is the most common input shape. Today it is `ns := kit.Ints(l); a, b := ns[0], ns[1]`.

### 5. Everyday helpers  [idiom] · S
- `kit.Atoi(s) int`: trims space and panics with the text on error. Today every solution writes its
  own, or handles `strconv.Atoi`'s error.
- `kit.Sum[T Number](xs []T) T`, `kit.Product`, `kit.Abs`, `kit.Sign`.
- Point the GUIDE at the stdlib instead of duplicating it: `slices.Max/Min/Sort/Index`,
  `maps.Keys`, `strings.Cut`.

### 6. Strict `ParseLines`  [spec] · S
Today `ParseLines` returns `[]*Parsed` with `nil` for non-matching lines, so every loop needs a nil
check, and a typo in the pattern silently produces nils.
Proposed: KIT.md gains `parse_all(pattern, text)`, which fails on the first non-matching line with
the 1-based line number and its text. Go: `kit.MustParseLines(pattern, text) []Parsed` (values, not
pointers), following the `regexp.MustCompile` convention. Python `parse_all`, Rust `parse_all` →
`Result` or panic, and so on. Conformance cases: one success case and one failure case (the error
message is not compared, only that it fails).

### 7. Iterators for input shaping  [idiom] · M
Proposed, in `kit` (producers) and a new `kit/seq` package (combinators):
```go
for n := range seq.Filter(seq.Map(kit.LinesSeq(in.Text), firstInt), isEven) { ... }

kit.LinesSeq, BlocksSeq, WordsSeq, IntsSeq(text) iter.Seq[...]
kit.ParseSeq(pattern, text) iter.Seq2[int, Parsed]  // line index; panics on non-match (strict)
in.LinesSeq() ... // Input mirrors
g.All() iter.Seq2[Point, T]   // like maps.All / slices.All; replaces the Each(f) callback style
g.Points() iter.Seq[Point]
seq.Map, Filter, Take, Skip, Enumerate, Chunk(n), Window(n), Zip, Sum, Count
```
`slices.Collect`, `maps.Collect` and `slices.Sorted` already exist, so `seq` doesn't redefine them.
Why `kit/seq` and not methods: Go methods can't add type parameters, so `Map` can't be a method on a
`Seq[T]` type, and a mix of methods and functions reads worse than plain functions.
Cost (measured, 1000 lines → first int → keep evens):

| version | time | allocs |
|---|---|---|
| hand-written loop | 19.6 µs | 1 (16 KB) |
| slice helpers chained | 24.2 µs | 12 (32 KB) |
| iterator chain | 23.5 µs | 0 |

So iterators are about as fast as the slice helpers, allocate nothing, and are about 20% slower than
writing the loop by hand. A sequence built from text can be ranged over again, but each pass redoes
the work. Nested calls read inside-out. GUIDE will say all of this.

Not proposed: iterator versions of `Neighbors4/8`. The slice versions are inlined and don't allocate
(9.2 ns vs 8.2 ns for an iterator, 0 allocs each), and the search functions take `func(N) []N`.

### 8. Version bump  [fix] · S
`lang.toml`: `language_version = "1.27"`, `min_version = "1.24"`. `go.mod`: `go 1.24`.
`mise.base.toml`: `go = "1.27.4"`. README requirements line: Go 1.24+.

## Open questions
1. `kit.Two`/`Three`: exact length (panic on extra values) or at least N (ignore the rest)? Exact
   catches mistakes; "at least" is handier for `x=1, y=2, extra junk`.
2. Big numbers: should `{:d}` captures that don't fit in an `int` panic (today) or keep the string so
   that `p.Big(k) *big.Int` can read it? The latter changes behaviour that KIT.md pins as 64-bit.
3. Remove the deprecated `IntOf`/`FloatOf`/`StrOf` now (the repo has no outside users) or keep them
   for a release?

## Answers to open questions:
1. the functions are about the number of return values, not the number of available values. It `Two()` should
   take two arguments (indices or names) and return two values (in go, the existence and/or implementation of this
   kind of function depends on the idioms of the language). If there are more values in the line, the user is
   either deliberately ignoring them or must be more explicitly in getting the other values available
2. for go, return int64 for :d from the int function, there's really no reason to use a smaller int size in this
   context, I think. Many standard libraries already use int64 for this kind of thing and the caller would have
   to cast them to smaller sizes; if they need that, they can find a way to do it themselves.
3. remove IntOf etc. If it turns out that extra performance is needed by avoiding the reflection, users should
   do that themselves -- for languages other than go which support e.g. overloading or generics without
   sacrificing performance, the sdk should work with the expected idioms - but go does not emphasize performance
   in this area so that kind of extra-idiomatic programming should be left to the user
## Implemented (2026-11-28)
Per the answers above:
- Findings 1, 2, 4, 5, 7, 8 as proposed, with these changes:
  - `{:d}` captures are `int64`, and `p.Int(k)` returns `int64` (answer 2), so there is no separate
    `p.Int64`. `kit.Ints` still returns `[]int` (indices and lengths); see the GUIDE limitation.
  - `IntOf`/`FloatOf`/`StrOf` are removed (answer 3).
  - `kit.Two(xs)` / `kit.Two(xs, i, j)` and `kit.Three` return the first N or the named indices
    and ignore the rest (answer 1). `p.Int2`/`Int3`/`Str2`/`Str3` take indices or names.
  - `ForEachCombination`/`ForEachPermutation` became `CombinationsSeq`/`PermutationsSeq`
    (one family, iterator style); `Grid.Each` became `Grid.All` (+ `Grid.Points`).
- Finding 6: Go got `MustParse`, `MustParseLines`, `ParseSeq` (strict) as idiom for now. The
  spec version (`parse_all` in KIT.md) waits for the cross-SDK change: conformance has no
  "expect an error" case type yet, and adding the case would fail `sdk-test` for every SDK that
  doesn't implement it.
- Go 1.24 minimum (`go.mod`, template, lib/go, examples/go-demo), 1.27.4 pinned in
  `mise.base.toml`. Existing solution dirs whose `go.mod` says `go 1.22` need `go 1.24`
  (`go: updates to go.mod needed`).
