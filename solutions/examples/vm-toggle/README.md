# vm-toggle (example solution)

The worked example for the custom **`asm`** view kind
([`crates/adv-viz-custom/GUIDE.md`](../../../crates/adv-viz-custom/GUIDE.md)). It runs an
**invented** tiny assembly language and emits its execution as an `asm` view: the program
listing with the pc, registers, a hotness heatmap, jump arrows and the self-modified lines.

**Puzzle id:** `aoc/2015/25`, parts 1 and 2, is a placeholder that keeps `adv.toml` valid. This
is *not* a solution to the real 2015 day 25 puzzle, and the real input will fail to parse. Run
it on [`sample.txt`](sample.txt).

## The language
Four registers `a`–`d` start at 0. The pc starts at line 0, and the program halts when the pc
leaves it.

| instr | effect |
|---|---|
| `cpy x r` | `r = x` (`x` is an integer or a register) |
| `inc r` / `dec r` | `r += 1` / `r -= 1` |
| `jnz x y` | if `x != 0`, jump by `y` lines (relative; `y` may be a register) |
| `tgl x` | toggle the instruction at `pc + x`: `inc`↔`dec`, other 1-arg ops become `inc`, `jnz`↔`cpy`, other 2-arg ops become `jnz` |
| `out x` | print `x` |

An instruction that toggling has made invalid, such as `cpy 1 3`, is skipped. The viz marks it
`bad`.

- **Part 1** is register `a` at the halt.
- **Part 2** is the number of instructions executed.

## Sample
[`sample.txt`](sample.txt) sums 3+2+1 into `b`, printing the partial sums. Then `tgl 2` turns the
early-exit `jnz 1 3` into a skipped `cpy 1 3`, so the program falls through to `inc b; cpy b a`.

| part | expected answer |
|---|---|
| 1 | `7` |
| 2 | `37` |

The output values are `3, 5, 6`.

## Run
```sh
cargo run --release --quiet -- --year 2015 --day 25 --part 1 < sample.txt          # 7
cargo run --release --quiet -- --year 2015 --day 25 --part 2 < sample.txt          # 37
cargo run --release --quiet -- --year 2015 --day 25 --part 1 --format ndjson --verbosity 3 < sample.txt
```
At verbosity 3, every step is a `patch` on view `vm` (`step`, then `mark`/`edit`/`out` as they
happen), followed by a `frame`. At verbosity 2 the SDK queues the opaque ops and sends them as
one patch per frame, which gives the same timeline. Recordings of both are in
`crates/adv-viz-custom/tests/fixtures/`; `tests/example_fixture.rs` replays them through
`adv_viz::Timeline` and renders the result.
