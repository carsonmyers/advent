//! A tiny solution to an invented puzzle, used by end-to-end tests of the companion.
//!
//! * Part 1: the sum of every integer in the input.
//! * Part 2: lay the integers out on a 5-wide grid (row-major) and count the cells reachable from
//!   the top-left without stepping on a negative number. Shows a grid view with a few frames.
//!
//! ```text
//! echo "1 2 -3 4 5" | cargo run -p adv-sdk --example demo -- --part 1
//! echo "1 2 -3 4 5 6 -7 8 9 10" | cargo run -p adv-sdk --example demo -- --part 2 --format ndjson --verbosity 2
//! ```

use adv_sdk::prelude::*;

fn part1(inp: &Input, ctx: &mut Ctx) -> i64 {
    let nums = inp.ints();
    ctx.log(format_args!("{} numbers", nums.len()));
    ctx.value("count", nums.len());
    nums.iter().sum()
}

fn part2(inp: &Input, ctx: &mut Ctx) -> usize {
    let nums = inp.ints();
    let w = 5;
    let h = nums.len().div_ceil(w).max(1);
    let mut g = Grid::new(w, h, '.');
    g.show(ctx, "board").title("Board").palette([("#", "bad"), ("o", "good")]);
    for (i, &n) in nums.iter().enumerate() {
        g.set((i % w, i / w), if n < 0 { '#' } else { 'o' });
        if (i + 1) % w == 0 {
            ctx.frame(format!("row {}", i / w));
        }
        ctx.progress(i as u64 + 1, nums.len() as u64);
    }
    ctx.frame("filled");
    let r = bfs_viz(Point::new(0, 0), |&p| g.neighbors4(p).filter(|&q| g[q] == 'o'), |_| false, (&*ctx, "board"));
    r.dist.len()
}

fn main() {
    run(part1, part2);
}
