# SDK ergonomics review: rubric

A pass over every SDK that asks whether it is pleasant and idiomatic to solve puzzles with, not only
whether it passes conformance. Each SDK gets a findings doc `docs/sdk-review/<id>.md` written against
this rubric. Nothing is changed until the user has triaged the findings.

## Where a finding goes
Every proposed addition is tagged with one of these:

- **spec**: useful in any language (a new kit operation or a stricter variant of one). It goes into
  `sdk/spec/KIT.md` with conformance cases first, then into every SDK (KIT.md is spec-first).
- **idiom**: convenience or naming that only makes sense in this language (for example Go's
  `p.Int(any)` and `p.Int2`, Python's tuple unpacking, Rust's `FromStr`). It goes into that SDK's
  GUIDE only. No conformance case.
- **fix**: behaviour that is wrong, surprising or inconsistent with KIT.md or the language's norms.

## Checklist

1. **The first ten lines of a solution.** Write (in the findings doc) the shortest idiomatic
   solution for four common shapes, using only the SDK:
   - a list of numbers per line (`3 4`, `x=-1, y=7`)
   - a pattern per line (`move {n:d} from {a:d} to {b:d}`), destructured into named locals
   - a character grid with a start cell and BFS to a goal
   - blank-line-separated blocks, each parsed differently

   Every boilerplate line that remains (casts, error checks, index juggling, re-splitting) is a
   candidate finding.
2. **Destructuring.** Can parsed captures, pairs and triples land in local variables in one
   statement? Is there an accessor by name *and* by index, without two parallel method families?
3. **Number widths.** Are the 64-bit and big-number paths reachable without casts? What happens on
   overflow (panic, wrap, silent float)? Is that documented?
4. **Laziness and composition.** If the language has an idiomatic lazy sequence (Go `iter.Seq`,
   Rust iterators, Python generators, C# `IEnumerable`, Elixir `Stream`, Dart `Iterable`), can input
   shaping be composed with it without building intermediate collections? Do the kit's own types
   (grid cells, counters, interval sets) expose it?
5. **Idioms and naming.** Do names, argument order, error handling (error vs. panic vs. option),
   mutability and equality follow the language's conventions and its standard library? Does it
   duplicate something the stdlib already provides well (Go `slices.Max`, Python `itertools`)? If it
   does, the GUIDE should point at the stdlib instead.
6. **Strictness.** Where the kit returns null or skips silently (a non-matching line, an
   out-of-bounds read), is there a strict variant that fails with a useful message (the line number,
   the text)? Puzzle input that doesn't match is almost always a bug.
7. **Discoverability.** Does the template's cheat-sheet show the shortcut? Does the GUIDE have one
   short example per common shape?
8. **Performance honesty.** Every claim about cost is backed by a measurement (benchmark name,
   machine, toolchain version) or labelled as a guess. Where a convenience costs something (a
   type switch, boxing, a closure per element), the GUIDE says so with the measured number.

## Cross-language design (the main question of this pass)
The kit is one API in ten languages. This pass decides where it should be the *same* everywhere and
where each SDK should *specialise* to use its language's strengths, instead of being held back to the
common subset. Answer these per SDK; they feed `docs/sdk-review/CROSS-LANGUAGE.md`.

9. **Convention vs. consistency.** List every place where following KIT.md's shape (names, argument
   order, null vs. option/result, exceptions vs. return values, mutability, 0/1-based, coordinate
   order, how results are returned) is at odds with this language's accepted practice. For each,
   say which should win here and why. Distinguish *surface* (naming, argument order: idiom should
   usually win) from *semantics* (what `ints` matches, what `lines` drops: consistency must win,
   because conformance pins it).
10. **Strengths left unused.** Which language features would make the kit markedly better and are
    not used because the spec was written for the common subset? Examples to check: Rust traits
    (`FromStr`, `TryFrom`, iterator adaptors, `?`), Python unpacking/generators/dataclasses/
    `match`, TypeScript literal and tuple types, C# LINQ/pattern matching/`Span`/tuples,
    F# active patterns/computation expressions/pipelines, Dart records/patterns/extensions,
    Erlang binary pattern matching, Elixir `Stream`/pipes/sigils/protocols. Propose concrete
    specialisations (code), with how much they would diverge from other SDKs.
11. **Weaknesses accommodated.** Where does this SDK carry a shape that exists only because another
    language needed it (e.g. separate index/name accessors for languages without overloading,
    callback-style iteration, `bigint`/`number` splits)? Should it drop it?
12. **What must stay uniform.** What would break or confuse if this SDK diverged: conformance
    semantics, view/protocol messages, names users carry between languages, the docs. Name the
    things you think must be identical everywhere.

## Findings doc format
```
# <Language> SDK review
Toolchain: <version>. Reviewed: <date>.

## Summary
<3–5 lines: the biggest wins, the biggest gaps>

## Findings
### <n>. <title>  [spec | idiom | fix] · effort S/M/L
Today: <code>
Proposed: <code>
Why: <1–3 lines>
Cost: <measured or "guess: ...">

## Cross-language notes
### Convention vs. consistency (9)
### Strengths left unused (10)
### Weaknesses accommodated (11)
### Must stay uniform (12)

## Open questions
```
