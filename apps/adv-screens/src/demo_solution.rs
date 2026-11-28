//! The solution of the invented demo puzzle "Lantern Maze" (screenshots only, not shipped).
//!
//! The input is a hedge maze: `#` hedges, `.` paths, `L` lanterns, `S` start, `E` exit.
//! * Part 1: the fewest steps from `S` to `E`.
//! * Part 2: how many lanterns can be reached from `S`.
//!
//! Both parts draw the maze and animate the search, like a real solution written with the kit.

use adv_sdk::prelude::*;

fn maze(inp: &Input, ctx: &Ctx, title: &str) -> Grid<char> {
    let mut g = inp.grid();
    g.show(ctx, "maze").title(title).palette([
        ("#", "#2f4f3a"),
        (".", "#1b1f24"),
        ("L", "#f2c14e"),
        ("S", "#7fd17f"),
        ("E", "#e5534b"),
    ]);
    g
}

fn part1(inp: &Input, ctx: &mut Ctx) -> usize {
    let g = maze(inp, ctx, "Lantern maze");
    let start = g.find(&'S').expect("a start");
    let goal = g.find(&'E').expect("an exit");
    adv_sdk::log!(ctx, "maze {}x{}, {} lanterns", g.width(), g.height(), g.count(&'L'));
    let r = bfs_viz(start, |&p| g.neighbors4(p).filter(|&q| g[q] != '#'), |&p| p == goal, (&*ctx, "maze"));
    let steps = r.goal_dist().expect("the exit is reachable");
    ctx.value("steps", steps);
    ctx.frame("shortest path");
    steps
}

fn part2(inp: &Input, ctx: &mut Ctx) -> usize {
    let g = maze(inp, ctx, "Lanterns in reach");
    let start = g.find(&'S').expect("a start");
    let r = bfs_viz(start, |&p| g.neighbors4(p).filter(|&q| g[q] != '#'), |_| false, (&*ctx, "maze"));
    let lit = r.dist.keys().filter(|p| g[**p] == 'L').count();
    ctx.value("lanterns", lit);
    lit
}

fn main() {
    run(part1, part2);
}
