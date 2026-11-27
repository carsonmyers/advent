// Command go-demo is a copy of sdk/go/examples/demo laid out as a solution (used by apps/adv e2e tests).
//
// Invented puzzle: the input is any text containing integers.
//   - Part 1: the sum of all integers.
//   - Part 2: the sum of the per-line maxima.
//
// Part 1 also draws a grid of the input (one row per line) and marks each digit cell as it is
// consumed, over a few frames, to exercise views at verbosity ≥ 2.
//
// Run by hand:   go run . --year 2015 --day 1 < input.txt
// As adv does:   go run . --year 2015 --day 1 --part 1 --format ndjson --verbosity 2
package main

import (
	"adv.local/sdk/adv"
	"adv.local/sdk/kit"
)

func part1(in *adv.Input, ctx *adv.Ctx) any {
	g := in.Grid().ShowWith(ctx, "input", "Input", kit.Obj{"palette", map[string]string{"*": "good"}})
	ctx.Layout(adv.Leaf("input"))
	total := 0
	for y, row := range in.IntRows() {
		for _, n := range row {
			total += n
		}
		// Star out the digits of this line, then end the frame.
		for x := 0; x < g.Width(); x++ {
			if v, _ := g.Get(x, y); v >= '0' && v <= '9' {
				g.Set(x, y, '*')
			}
		}
		ctx.Value("total", total)
		ctx.Framef("line %d", y+1)
	}
	ctx.Logf("summed %d numbers", len(in.Ints()))
	return total
}

func part2(in *adv.Input, ctx *adv.Ctx) any {
	total := 0
	for _, row := range in.IntRows() {
		if len(row) == 0 {
			continue
		}
		best := row[0]
		for _, n := range row[1:] {
			best = max(best, n)
		}
		total += best
	}
	return total
}

func main() { adv.Run(part1, part2) }
