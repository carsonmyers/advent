# Writing Rust solutions with adv: a tutorial

This tutorial starts from an empty solution and ends with an animated one. On the way it covers
reading input, the kit of puzzle helpers, logging, and every kind of visualization. It assumes
you know some Rust and have adv installed and logged in (see the [README](../../README.md)).

For a full list of what the SDK contains, see the [SDK guide](GUIDE.md). For the exact behavior
of every kit function, see [`sdk/spec/KIT.md`](../../sdk/spec/KIT.md).

**Contents**
1. [Create a solution](#1-create-a-solution)
2. [Run it](#2-run-it)
3. [Read the input](#3-read-the-input)
4. [Use the kit](#4-use-the-kit)
5. [Log what is happening](#5-log-what-is-happening)
6. [Visualize: your first view](#6-visualize-your-first-view)
7. [Animate a search](#7-animate-a-search)
8. [Highlights, markers and colors](#8-highlights-markers-and-colors)
9. [The other views](#9-the-other-views)
10. [Arrange views with a layout](#10-arrange-views-with-a-layout)
11. [Keep it fast](#11-keep-it-fast)
12. [Test your parts](#12-test-your-parts)
13. [Troubleshooting](#13-troubleshooting)

---

## 1. Create a solution

Go to a puzzle (adv picks up where you left off, or pass `-y YEAR -d DAY`) and create a Rust
solution:

```sh
adv new rust --name first
```

This creates a folder `first/` with three files:

| file | what it is |
|---|---|
| `src/main.rs` | your code: `part1`, `part2` and a `main` that hands them to the SDK |
| `Cargo.toml` | a normal cargo project that depends on `adv-sdk` (and on `adv-user`, your own helper library in `lib/rust`) |
| `adv.toml` | tells adv how to build and run the solution and which puzzle it solves |

`src/main.rs` looks like this, minus some comments:

```rust
use adv_sdk::prelude::*;
use std::fmt::Display;

fn part1(inp: &Input, ctx: &mut Ctx) -> impl Display + use<> {
    let lines = inp.lines();
    ctx.log(format_args!("{} lines", lines.len()));
    lines.len()
}

fn part2(inp: &Input, ctx: &mut Ctx) -> impl Display + use<> {
    let _ = (inp, ctx);
    todo!()
}

fn main() {
    run(part1, part2);
}
```

- **`inp: &Input`** is the puzzle input. It dereferences to `&str` and has helpers to split and
  parse it (section 3).
- **`ctx: &mut Ctx`** is your connection to adv: logs, progress, watched values and
  visualizations all go through it.
- **The return value** is the answer. Anything that implements `Display` works: `i64`, `usize`,
  `String`, `char`… adv compares its printed text with the expected answer. The `use<>` in the
  signature means the answer can't borrow from `inp`, so return owned values
  (`s.to_string()`, not a `&str` slice of the input). You can also write a concrete type such as
  `-> i64`. That's simpler, and easier to compare in unit tests.
- **`todo!()`** marks a part you haven't written yet. adv reports it as "not implemented yet"
  instead of as a crash.

`use adv_sdk::prelude::*` brings in `run`, `Ctx`, `Input`, `layout` and the whole kit (`Grid`,
`Point`, `bfs`, …).

## 2. Run it

```sh
adv check            # run part 1 on the samples from the puzzle text and compare the answers
adv check --watch    # the same, again on every save
adv solve            # run your real input; offers to submit an answer adv hasn't seen before
adv                  # the terminal UI; the desktop app is `advent`
```

adv builds the solution with `cargo build --release` before running it, so the first run takes a
little longer. `adv check -p 2` switches to part 2. Once part 1 is accepted, adv moves on to
part 2 by itself.

You can also run the program by hand, like any other Rust program:

```sh
cargo run --release -- --part 1 < input.txt
```

That prints only the answer. Section 11 shows how to see the visualization output this way too.

## 3. Read the input

`Input` has a method for most input shapes. Each one returns owned or borrowed data you can use
right away:

```rust
let lines = inp.lines();          // Vec<&str>, trailing empty lines dropped, \r stripped
let nums  = inp.ints();           // Vec<i64>: every integer in the text, signs included
let rows  = inp.int_rows();       // Vec<Vec<i64>>: the integers of each line
let blocks = inp.blocks();        // Vec<String>: groups separated by blank lines
let g     = inp.grid();           // Grid<char>
let d     = inp.digit_grid();     // Grid<i64>, non-digits become -1
let words = inp.words();          // Vec<&str>, split on whitespace
```

`ints` is forgiving: in `x=-3, y=5..8` it finds `-3`, `5` and `8`. Often that's all the parsing a
puzzle needs.

For structured lines, use a **pattern**. Placeholders are `{}` (any text), `{:d}` (an integer),
`{:f}` (a decimal) and `{:w}` (one word), and everything else must match literally:

```rust
// "move 3 from 1 to 2"
for p in inp.parse_lines("move {:d} from {:d} to {:d}") {
    let p = p.expect("line doesn't match");
    let (n, from, to) = (p.usize(0), p.usize(1), p.usize(2));
    // ...
}

// Named placeholders: "Sensor at x=2, y=18"
let p = inp.parse("Sensor at x={x:d}, y={y:d}").unwrap();
let (x, y) = (p.int("x"), p.int("y"));
```

`parse_lines` returns one `Option<Parsed>` per line: `None` means that line didn't match the
pattern. Read the values with `int`, `usize`, `float`, `str` or `char`, by position or by name.
A pattern must match the **whole** line.

## 4. Use the kit

The kit has the data structures and algorithms that come up again and again in puzzles. Here are
the ones you'll use most. The [SDK guide](GUIDE.md#module-map) lists all of them.

**Grids and points.** Coordinates are `(x, y)`: the column, then the row, with `y` growing
downward. A position can be a `Point`, an `(i64, i64)`, an `(i32, i32)` or a `(usize, usize)`.

```rust
let g = inp.grid();
let start = g.find(&'S').unwrap();         // Point { x, y }, first match in reading order
let c = g[start];                           // index with any position
let ok = g.get((10, -1)).is_some();        // None outside the grid
for q in g.neighbors4(start) { /* N, E, S, W, only inside the grid */ }
let right = start.step(Dir::E);             // also Dir::N / S / W, turn_left, turn_right
let dist = manhattan(start, (0, 0));
```

To change a cell, use `g.set(p, v)`. It also updates the grid's visualization, if it has one
(section 6).

**Searches.** You give each search a start, a `neighbors` function and, usually, a goal test:

```rust
let r = bfs(start, |&p| g.neighbors4(p).filter(|&q| g[q] != '#'), |&p| p == goal);
let steps = r.goal_dist().unwrap();        // also r.dist (every reached node), r.path

let r = dijkstra(start, |&p| g.neighbors4(p).map(|q| (q, cost(q))).collect::<Vec<_>>(), |&p| p == goal);
let everything = bfs_all(start, |&p| g.neighbors4(p));   // no goal: explore all
```

Nodes can be any `Clone + Eq + Hash` type, not only points, so you can search over states such
as `(Point, Dir)`. The kit also has `astar`, `flood_fill`, `regions` and `topo_sort`.

**Other helpers you will meet:**

| need | kit |
|---|---|
| count things | `Counter`: `c.inc(k)`, `c.get(&k)`, `c.most_common()` |
| ranges | `Interval::new(lo, hi)` (inclusive), `IntervalSet` |
| connected groups | `UnionFind::new(n)` |
| simulate a billion steps | `find_cycle(start, step)`, `nth_state(start, step, n)` |
| recursion with a cache | `memoize(\|rec, k\| …)`, then `m.get(k)` |
| number theory | `gcd`, `lcm`, `crt`, `mod_pow`, `mod_inv` |
| geometry | `shoelace`, `lattice_points` |
| choose items | `combinations(&items, k)`, `permutations(&items)` |
| fast hash maps | `FastMap`, `FastSet` |

The closure given to `memoize` receives a function for its recursive calls:

```rust
let mut ways = memoize(|rec: &mut dyn FnMut(usize) -> u64, n: usize| {
    if n <= 1 { 1 } else { rec(n - 1) + rec(n - 2) }
});
let answer = ways.get(80);
```

## 5. Log what is happening

```rust
ctx.log(format_args!("{} robots", robots.len()));   // info
adv_sdk::log!(ctx, "robot {i} at {p:?}");            // the same, shorter
ctx.debug("details");                                 // also ctx.warn(...)
ctx.value("best", best);                              // a watched value: the latest one is shown
ctx.progress(done, total);                            // a progress bar; total may be None
```

Logs appear under each run in `adv check`, and in the TUI's **Log** tab (key `3`). Prefer
`format_args!` or the `log!` macro to `format!`: they skip the formatting work entirely when
logging is turned off. Your real input runs with logs on by default.

`println!` and `eprintln!` also show up in the run's output, but as plain text with no log level.
When you run the program by hand (section 2), `println!` output gets mixed into the answer.
`ctx.log` avoids both problems.

## 6. Visualize: your first view

A visualization is a set of **views** (a grid, a table, a chart…) plus a sequence of
**frames**. Each `ctx.frame("label")` call records a step, and the TUI and the desktop app give
you a timeline to play the frames back or scrub through them.

Here is a puzzle to work with. Find the shortest path from `S` to `E` through this maze (part 1),
and count the open cells within 6 steps of `S` (part 2):

```text
#########
#S..#...#
#.#.#.#.#
#.#...#E#
#########
```

Start by showing the maze:

```rust
fn part1(inp: &Input, ctx: &mut Ctx) -> usize {
    let mut g = inp.grid();
    g.show(ctx, "maze").title("Maze");
    ctx.frame("start");
    // ...
}
```

`g.show(ctx, "maze")` creates a grid view with the id `"maze"` and links the grid to it. From
then on, every `g.set(p, v)` also updates the view. The `mut` is needed because `show` stores
that link in the grid.

**Where to see it:**

- **TUI:** run `adv`, open the puzzle, press `r` to run the samples, then `2` for the **Output**
  tab. Use ←/→ to step through frames, space to play or pause, and `+`/`-` to change the speed.
- **Desktop app (`advent`):** the output area of the puzzle tab, with the timeline below it. You
  can zoom and pan.
- **Command line:** `adv check -vv` prints the final state of grid, array and map views as text.

**When views are on.** Samples run with visualization on, so `adv check` and `r` in the TUI show
it straight away. Real inputs don't, because they can be huge: views would slow the run down and
produce a lot of output. To visualize a real input, raise its verbosity:

```sh
adv config set real_verbosity 2
```

This is controlled by the **verbosity**, a level from 0 to 3 that adv passes to your solution:

| verbosity | what your solution sends | default for |
|---|---|---|
| 0 | only the answer | running by hand |
| 1 | + logs, progress, values | real input |
| 2 | + views, a snapshot of each changed view at every frame | samples |
| 3 | + every individual change (`set`, `highlight`, …) as it happens | |

You don't need to check the level yourself. Below 2, every view call returns immediately and
costs about one branch. You can leave all of the visualization code in place for real runs.

## 7. Animate a search

Every search in the kit has a `_viz` twin that draws itself on a grid view: `bfs_viz`,
`dijkstra_viz`, `astar_viz` and `flood_fill_viz`. It takes one extra argument, which says which
view to draw on:

```rust
use adv_sdk::prelude::*;

fn open(g: &Grid<char>, p: Point) -> impl Iterator<Item = Point> + use<'_> {
    g.neighbors4(p).filter(|&q| g[q] != '#')
}

fn part1(inp: &Input, ctx: &mut Ctx) -> usize {
    let mut g = inp.grid();
    g.show(ctx, "maze").title("Maze").palette([("#", "dim"), ("o", "path")]);
    let start = g.find(&'S').expect("no S in the maze");
    let goal = g.find(&'E').expect("no E in the maze");
    ctx.frame("start");

    let r = bfs_viz(start, |&p| open(&g, p), |&p| p == goal, Viz::new(ctx, "maze"));

    let path = r.path.expect("E is unreachable");
    for &p in &path[1..path.len() - 1] {
        g.set(p, 'o');                       // updates the view too
    }
    ctx.frame("path drawn");
    adv_sdk::log!(ctx, "path has {} cells", path.len());
    r.dist[&goal]
}
```

While it runs, the search highlights the cells it has already **visited** and the current
**frontier**. It records one frame per BFS layer (labelled `bfs depth 0`, `bfs depth 1`, …), and
at the end it highlights the **path** in a frame labelled `path`. Then the code above writes the
path into the grid and adds one more frame.

**Passing the view.** `Viz::new(ctx, "maze")` is the clearest way to name the view, and `ctx`
stays usable afterwards. You'll also see the short form `(&*ctx, "map")` in examples. Note the
`&*`: writing `(ctx, "map")` moves your `&mut Ctx` into the tuple, and any later use of `ctx`
fails to compile with error E0382 ("borrow of moved value").

**Fewer frames.** Dijkstra and A* record a frame every time they take a node off the queue, which
is too many for a big grid. Use `.every(n)` to record one frame every `n` steps:

```rust
let r = dijkstra_viz(start, neighbors, |&p| p == goal, Viz::new(ctx, "maze").every(50));
```

**Searching over states.** Search nodes don't have to be points. To draw a search whose nodes
carry more than a position, implement `VizPos` to say where each node is on the grid. Tuples
that start with a `Point`, such as `(Point, Dir)`, already implement it.

```rust
#[derive(Clone, PartialEq, Eq, Hash)]
struct State { pos: Point, keys: u32 }

impl VizPos for State {
    fn viz_pos(&self) -> Option<Point> { Some(self.pos) }   // None: don't draw this node
}
```

**Mistyped ids.** If no grid view exists with that id, the search still runs. It logs a warning
like `viz: no grid view "mze"; call grid.show(ctx, "mze") first` and doesn't draw anything.

## 8. Highlights, markers and colors

`show` returns a `GridView` handle. Keep it to decorate the grid yourself. This is part 2 of the
maze:

```rust
fn part2(inp: &Input, ctx: &mut Ctx) -> usize {
    let mut g = inp.grid();
    let view = g.show(ctx, "maze").title("Within 6 steps").palette([("#", "dim")]);
    let start = g.find(&'S').expect("no S in the maze");
    let r = bfs_all(start, |&p| open(&g, p));
    let near: Vec<Point> = r.dist.iter().filter(|&(_, &d)| d <= 6).map(|(&p, _)| p).collect();
    view.highlight(&near, "good");
    view.marker(start, "start", None);
    ctx.frame("reachable");
    ctx.value("reachable", near.len());
    near.len()
}
```

- **`palette([(cell, color)])`** colors cells by their content. Set it when you create the view.
- **`highlight(cells, style)`** colors positions whatever their content. A cell shows one
  highlight at a time, and the latest one wins. `clear_highlight(style)` removes one style and
  `clear_highlights()` removes them all.
- **`marker(p, label, style)`** puts a small label on a cell. `clear_markers()` removes them.
- **`set(p, v)`**, `set_many`, `fill` and `resize` change the cells of a view that isn't linked
  to a `Grid`. A linked `Grid` does this for you.

A **color** (in both `palette` and `highlight`) is either a style name or a hex color such as
`"#ff8800"`. The style names are `current`, `frontier`, `visited`, `path`, `good`, `bad` and
`dim`, and both the terminal UI and the desktop app support them. Any other name also works: it
gets a fixed color derived from the name.

Builder methods such as `.title()` and `.palette()` are free to chain. adv only sends a view
just before the next piece of output, so they all arrive together.

**Showing a grid without a `Grid`.** `ctx.grid("id", rows)` takes any list of strings (for
example `inp.lines()`). `ctx.grid_cells("id", cells)` takes rows of displayable values, for cells
wider than one character (numbers, say). Both return a `GridView` that you update yourself with
`set`.

**Don't use `get_mut` on a shown grid.** `g.get_mut(p)` changes the cell without telling the
view. Use `g.set(p, v)`, or call `g.unlink()` when you deliberately want to stop updating the
view.

## 9. The other views

Not every puzzle is a grid. `Ctx` has one constructor per kind of view, and each returns a handle
whose methods change the view. Unlike a `Grid`, these views aren't linked to your data: you keep
your own `Vec` or `HashMap`, and you also call the view's method whenever you change it.

| view | create | change it with | good for |
|---|---|---|---|
| grid | `ctx.grid(id, rows)` · `grid.show(ctx, id)` | `set`, `highlight`, `marker` | maps, mazes, cellular automata |
| array | `ctx.array(id, items)` | `set`, `push`, `pop`, `insert`, `remove`, `swap`, `pointer`, `highlight` | lists, stacks, sorting |
| map | `ctx.map(id)`, `.sorted(true)` | `set(key, value)`, `del`, `clear`, `highlight` | registers, counters, any key → value table |
| tree | `ctx.tree(id)` | `add_node(id, label, parent)`, `set_label`, `remove`, `highlight` | parse trees, file systems |
| graph | `ctx.graph(id)`, `.directed(true)` | `add_node`, `add_node_at`, `add_edge`, `remove_node`, `remove_edge`, `highlight_nodes`, `highlight_edges` | networks, dependencies, state machines |
| code | `ctx.code(id, lines)` | `pc(Some(line))`, `edit_line`, `insert_line`, `delete_line`, `annotate`, `highlight` | interpreters and assembly puzzles |
| memory | `ctx.memory(id, cells)`, `.radix(16)`, `.width(n)` | `set(addr, v)`, `pointer(name, Some(addr))`, `highlight` | VMs with addressable memory |
| series | `ctx.series(id)` | `push(name, v)`, `clear` | numbers over time, as a line chart |
| text | `ctx.text(id, text)` | `set`, `append` | anything else, as plain text |

Every handle also has `.title("…")`. All indices, lines and addresses start at 0.

**An interpreter: code, map and series views.** This runs a tiny program of `add N` and `mul N`
instructions, moving the program counter in a code listing, showing the accumulator in a table,
and charting its value:

```rust
fn run_program(inp: &Input, ctx: &Ctx) -> i64 {
    let code = ctx.code("prog", inp.lines()).title("Program");
    let regs = ctx.map("regs").title("Registers").sorted(true);
    let chart = ctx.series("acc").title("acc over time");

    let mut acc = 0;
    for (pc, p) in inp.parse_lines("{op:w} {arg:d}").iter().enumerate() {
        let p = p.as_ref().unwrap_or_else(|| panic!("line {}: not `op number`", pc + 1));
        code.pc(Some(pc));
        match p.str("op") {
            "add" => acc += p.int("arg"),
            "mul" => acc *= p.int("arg"),
            op => panic!("line {}: unknown op {op}", pc + 1),
        }
        regs.set("acc", acc);
        regs.set("pc", pc);
        chart.push("acc", acc as f64);
        ctx.frame_with(|| format!("pc {pc}"));
    }
    acc
}

fn part1(inp: &Input, ctx: &mut Ctx) -> i64 {
    run_program(inp, ctx)
}
```

Helpers can take `&Ctx`: every `Ctx` method takes `&self`, and passing your `&mut Ctx` to a
function that wants `&Ctx` just works. `frame_with` is `frame` with a label that is only built
when frames are on, so the `format!` costs nothing on real runs.

**An array: insertion sort.** An array view can have named pointers, each drawn as `^name`
under its index:

```rust
let mut v = inp.ints();
let arr = ctx.array("nums", v.iter().copied()).title("Insertion sort");
for i in 1..v.len() {
    let mut j = i;
    while j > 0 && v[j - 1] > v[j] {
        v.swap(j - 1, j);
        arr.swap(j - 1, j);                 // keep the view in step with `v`
        arr.pointer("j", Some(j - 1));
        ctx.frame_with(|| format!("swap {} and {}", j - 1, j));
        j -= 1;
    }
}
arr.pointer("j", None);                     // remove the pointer
arr.highlight(0..v.len(), "good");
ctx.frame("sorted");
```

**A graph.** Add the nodes, then the edges between them:

```rust
let gv = ctx.graph("deps").title("Dependencies").directed(true);
for n in &nodes {
    gv.add_node(n, None);                   // None: the label is the id
}
for (a, b) in &edges {
    gv.add_edge(a, b, None);
}
gv.highlight_nodes(["start"], "current");
```

The viewer lays the graph out by itself. Use `add_node_at(id, label, x, y)` when you want to place
nodes yourself.

**Something none of these fit.** A custom view sends any JSON you like, which a matching renderer
in adv draws. `examples/vm-toggle` is a complete example: a self-modifying assembly program shown
with the custom `asm` view. Custom views take more work. Try the built-in ones first.

## 10. Arrange views with a layout

Without a layout, views are stacked top to bottom in the order you created them. To arrange
them differently, call `ctx.layout` with their ids:

```rust
ctx.layout(layout::row(&["prog", "regs"]));        // side by side
ctx.layout(layout::column(&["maze", "stats"]));    // one above the other

// "prog" on the left, with "regs" above "acc" on the right:
ctx.layout(layout::hsplit([layout::view("prog"), layout::column(&["regs", "acc"])]));

// the same as row(), with the first view three times as wide:
ctx.layout(layout::weighted(layout::row(&["maze", "notes"]), &[3.0, 1.0]));
```

Call `layout` once, after creating the views.

## 11. Keep it fast

Visualization is meant for samples, but it's easy to make sample runs slow, or to give yourself
ten thousand frames to scrub through.

- **Record fewer frames.** Call `ctx.frame` once per round or per layer, not once per cell. For
  searches, use `Viz::new(ctx, id).every(n)`.
- **Guard expensive preparation with `ctx.viz()`.** View calls are free when views are off, but
  building their arguments isn't. If you compute something only to show it, check `ctx.viz()`
  first:
  ```rust
  if ctx.viz() {
      let heat: Vec<Vec<i64>> = expensive_heatmap(&state);
      ctx.grid_cells("heat", heat);
  }
  ```
- **Build labels lazily:** `ctx.frame_with(|| format!(...))`, `log!`, `format_args!`.
- **Verbosity 2 is usually what you want.** At 2, adv receives a snapshot of each changed view at
  every frame. At 3, it receives every single change. That's useful for watching a view change
  between frames, but far more output.

**Checking the output by hand.** To see exactly what your solution sends, run it the way adv
does:

```sh
cargo run --release -- --part 1 --format ndjson --verbosity 2 < sample.txt
```

Each line is one JSON message: `view` declares a view, `snapshot` sends its contents, `patch`
sends changes, `frame` ends a step, and `answer` is the answer.

## 12. Test your parts

Parts are ordinary functions, so you can test them with `cargo test`. `Ctx::silent()` is a
context that sends nothing, and `Input::new` wraps a string:

```rust
#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
#########
#S..#...#
#.#.#.#.#
#.#...#E#
#########
";

    #[test]
    fn part1_sample() {
        assert_eq!(part1(&Input::new(SAMPLE), &mut Ctx::silent()), 12);
    }
}
```

If a part returns `impl Display`, compare `part1(...).to_string()` with `"12"`, or change the
return type to a concrete one.

`adv check` already compares your answers with the samples from the puzzle text. Unit tests pay
off for the helper functions inside a part, and for extra examples the text gives without an
answer to check.

## 13. Troubleshooting

| symptom | cause and fix |
|---|---|
| The Output tab says the run declared no views | The run's verbosity was below 2. For real input, run `adv config set real_verbosity 2`. For samples, check `adv config get sample_verbosity`. |
| A search runs but draws nothing, with a `viz: no grid view` warning | The id passed to `Viz::new` (or in the tuple) doesn't match any `show`/`ctx.grid` id. |
| `borrow of moved value: ctx` (E0382) after a `*_viz` call | You passed `(ctx, "id")`. Use `Viz::new(ctx, "id")` or `(&*ctx, "id")`. |
| The grid view stopped updating | You changed the grid with `get_mut`, or replaced it (`g = g.rotate_cw()` gives a new, unlinked grid). Use `set`, or call `show` again on the new grid. |
| The timeline has thousands of frames, and runs are slow | Record fewer frames (section 11). |
| `part 1 is not implemented yet` | The part still calls `todo!()`. |
| `hidden type for impl Display captures lifetime that does not appear in bounds` (E0700) | The answer borrows from the input. Return an owned value (`.to_string()`, `.to_owned()`). |
| A deep recursion crashes on Windows | It shouldn't: parts run on a thread with a 256 MiB stack. If yours needs more, use an explicit stack (`Vec`) instead of recursion. |

**More examples:**
- `examples/rust-demo/src/main.rs`: a grid view filled row by row, then a BFS.
- `examples/vm-toggle/`: a custom view.
- The example in the [SDK guide](GUIDE.md#using-it): a shown grid, `bfs_viz`, and a code view
  next to a map view.
