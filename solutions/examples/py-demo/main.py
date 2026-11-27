"""A tiny example solution (the same invented puzzle as the Go demo, used by e2e tests).

The input is any text containing integers.

* Part 1: the sum of all integers. Also draws the input as a grid and stars out the digits of
  each line, one frame per line, to exercise views at verbosity >= 2.
* Part 2: the sum of the per-line maxima.

Run by hand (from the repo root):
    printf '1 2 3\\n10 -4\\n' | python sdk/python/examples/demo.py
As adv does:
    printf '1 2 3\\n10 -4\\n' | python sdk/python/examples/demo.py --part 1 --format ndjson --verbosity 2
"""

import os
import sys

try:
    import adv  # noqa: F401
except ImportError:  # not on PYTHONPATH: use the SDK next to this file
    sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", "sdk", "python"))

from adv import run


def part1(inp, ctx):
    g = inp.grid()
    g.show(ctx, "input", title="Input", palette={"*": "good"})
    ctx.layout("input")
    total = 0
    for y, row in enumerate(inp.int_rows()):
        total += sum(row)
        # Star out the digits of this line, then end the frame.
        for x in range(g.width):
            if g[x, y].isdigit():
                g[x, y] = "*"
        ctx.value("total", total)
        ctx.frame(f"line {y + 1}")
    ctx.log(f"summed {len(inp.ints())} numbers")
    return total


def part2(inp, ctx):
    return sum(max(row) for row in inp.int_rows() if row)


if __name__ == "__main__":
    run(part1, part2)
