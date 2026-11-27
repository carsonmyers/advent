/**
 * A tiny example solution used by the e2e tests (same puzzle as the Go demo).
 * Invented puzzle: the input is any text containing integers.
 *  - Part 1: the sum of all integers. Also shows the input as a grid and stars out the digits
 *    of each line, one frame per line (exercises views at verbosity >= 2).
 *  - Part 2: the sum of the per-line maxima.
 *
 * Run by hand:  node sdk/typescript/examples/demo.ts < input.txt
 * As adv does:  node sdk/typescript/examples/demo.ts --year 2025 --day 1 --part 1 --format ndjson --verbosity 2 < input.txt
 */

import { run, type Ctx, type Input } from "../../../sdk/typescript/adv.ts";

function part1(input: Input, ctx: Ctx): number {
  const g = input.grid();
  g.show(ctx, "input", { title: "Input", palette: { "*": "good" } });
  ctx.layout("input");
  let total = 0;
  input.intRows().forEach((row, y) => {
    for (const n of row) total += n;
    for (let x = 0; x < g.width; x++) {
      const c = g.get(x, y)!;
      if (c >= "0" && c <= "9") g.set(x, y, "*");
    }
    ctx.value("total", total);
    ctx.frame(`line ${y + 1}`);
  });
  ctx.log(`summed ${input.ints().length} numbers`);
  return total;
}

function part2(input: Input): number {
  let total = 0;
  for (const row of input.intRows()) if (row.length > 0) total += Math.max(...row);
  return total;
}

run(part1, part2);
