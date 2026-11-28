namespace Adv

// The kit (sdk/spec/KIT.md) for F#: an idiomatic facade over the C# host's kit (sdk/csharp/src/
// Kit.cs, Grid.cs, Geom.cs, Collections.cs, Search.cs, MathKit.cs, Viz.cs). Curried functions with
// the data argument last (pipeline-friendly), F# functions instead of Func, `option` instead of
// null / Nullable / TryGet, F# tuples instead of value tuples, F# lists for small results.
//
// - `[<AutoOpen>] module FSharpKit`: input shaping (`lines`, `ints`, `grid`, `parse`, ... on an
//   `Input` or a `string`), searches (`bfs`, `dijkstra`, `astar`, ...), math, `memoize`.
// - Modules named after the host types: `Grid`, `Point`, `Dir`, `Counter`, `DefaultMap`,
//   `Interval`, `IntervalSet`, `UnionFind`, `Search`, `Viz` (instrumented searches). The host
//   types themselves (`Grid<'T>`, `Point`, `Dir`, ...) keep their members: `g[p]`, `p + Dir.E`.
//
// Everything is in namespace Adv, so `open Adv` brings it all in.

open System
open System.Collections.Generic
open System.ComponentModel

/// Witness type for the input functions, which accept an `Input` or a `string` (resolved at
/// compile time). Not meant to be used directly.
[<AbstractClass; Sealed; EditorBrowsable(EditorBrowsableState.Never)>]
type TextOf =
    static member Get(x: string) : string = x
    static member Get(x: Input) : string = x.Text

/// The result of `bfs` / `dijkstra` (KIT.md §3): every reached node's distance, the goal (when one
/// was asked for and reached) with its distance, and the path from `Start` to it (both included).
type Search<'T, 'D> =
    { Start: 'T
      /// Distance of every reached node (the start is 0).
      Dist: IReadOnlyDictionary<'T, 'D>
      /// The predecessor of every reached node but the start.
      Prev: IReadOnlyDictionary<'T, 'T>
      Goal: 'T option
      GoalDist: 'D option
      /// Start to goal, both included; `None` without a reached goal.
      Path: 'T list option }

/// Lookups on a `Search` result.
[<RequireQualifiedAccess; CompilationRepresentation(CompilationRepresentationFlags.ModuleSuffix)>]
module Search =
    /// The distance to `node`, if it was reached.
    let distTo (node: 'T) (r: Search<'T, 'D>) : 'D option =
        match r.Dist.TryGetValue node with
        | true, d -> Some d
        | _ -> None

    /// The path from the start to `node` (both included), if it was reached.
    let pathTo (node: 'T) (r: Search<'T, 'D>) : 'T list option =
        if not (r.Dist.ContainsKey node) then
            None
        else
            let eq = EqualityComparer<'T>.Default
            let rec back n acc =
                if eq.Equals(n, r.Start) then
                    acc
                else
                    match r.Prev.TryGetValue n with
                    | true, p -> back p (p :: acc)
                    | _ -> acc
            Some(back node [ node ])

/// Conversions between the facade's F# shapes and the host's delegates and results.
module internal Host =
    let nbrs (f: 'T -> #seq<'T>) = Func<'T, IEnumerable<'T>>(fun n -> f n :> seq<'T>)

    let weighted (f: 'T -> #seq<'T * 'C>) =
        Func<'T, IEnumerable<struct ('T * 'C)>>(fun n -> f n |> Seq.map (fun (m, c) -> struct (m, c)))

    let pred (f: ('T -> bool) option) : Func<'T, bool> =
        match f with
        | Some g -> Func<'T, bool>(g)
        | None -> null

    let isNode (goal: 'T) =
        let eq = EqualityComparer<'T>.Default
        fun n -> eq.Equals(n, goal)

    let ofHost (r: SearchResult<'T, 'D>) : Search<'T, 'D> =
        { Start = r.Start
          Dist = r.Dist
          Prev = r.Prev
          Goal = if r.Found then Some r.Goal else None
          GoalDist = if r.Found then Some r.Dist[r.Goal] else None
          Path =
            match r.Path with
            | null -> None
            | p -> Some(List.ofSeq p) }

    let bfs (viz: Viz) (isGoal: ('T -> bool) option) (neighbors: 'T -> #seq<'T>) (start: 'T) =
        ofHost (Kit.Bfs(start, nbrs neighbors, isGoal = pred isGoal, viz = viz))

    let dijkstra (viz: Viz) (isGoal: ('T -> bool) option) (neighbors: 'T -> #seq<'T * 'C>) (start: 'T) =
        ofHost (Kit.Dijkstra(start, weighted neighbors, isGoal = pred isGoal, viz = viz))

    let astar (viz: Viz) (heuristic: 'T -> 'C) (isGoal: 'T -> bool) (neighbors: 'T -> #seq<'T * 'C>) (start: 'T) =
        match Kit.AStar(start, weighted neighbors, Func<'T, 'C>(heuristic), Func<'T, bool>(isGoal), viz) with
        | null -> None
        | r -> Some(r.Cost, List.ofSeq r.Path)

    let floodFill (viz: Viz) (same: Func<'T, 'T, bool>) (start: Point) (grid: Grid<'T>) : Point list =
        Kit.FloodFill(grid, start, same, viz) |> List.ofSeq

/// Points (KIT.md §2): the host's `Point` struct (`Point(x, y)`, `p + q`, `p - q`, `p * k`,
/// `p + Dir.E`, row-major comparison; it converts implicitly to the view API's `struct (x, y)`).
[<RequireQualifiedAccess; CompilationRepresentation(CompilationRepresentationFlags.ModuleSuffix)>]
module Point =
    /// `(0, 0)`.
    let zero : Point = Point(0, 0)
    /// `Point(x, y)` as a curried function.
    let create (x: int) (y: int) : Point = Point(x, y)
    let ofTuple (x: int, y: int) : Point = Point(x, y)
    let toTuple (p: Point) : int * int = p.X, p.Y
    let x (p: Point) : int = p.X
    let y (p: Point) : int = p.Y
    /// `|dx| + |dy|`.
    let manhattan (a: Point) (b: Point) : int = a.Manhattan b
    /// The 4 neighbors in the order N, E, S, W (unbounded).
    let neighbors4 (p: Point) : Point list = p.Neighbors4() |> List.ofArray
    /// The 8 neighbors in the order N, NE, E, SE, S, SW, W, NW (unbounded).
    let neighbors8 (p: Point) : Point list = p.Neighbors8() |> List.ofArray
    /// One step in direction `d`.
    let step (d: Dir) (p: Point) : Point = p.Step(d)
    /// `n` steps in direction `d`.
    let stepN (n: int) (d: Dir) (p: Point) : Point = p.Step(d, n)

/// Directions N, E, S, W (KIT.md §2): the host's `Dir` struct (`Dir.N`, `Dir.E`, `Dir.S`, `Dir.W`).
[<RequireQualifiedAccess; CompilationRepresentation(CompilationRepresentationFlags.ModuleSuffix)>]
module Dir =
    /// `[ N; E; S; W ]`.
    let all : Dir list = [ Dir.N; Dir.E; Dir.S; Dir.W ]
    /// Accepts `^>v<`, `URDL` and `NESW` (letters case-insensitive); throws otherwise.
    let ofChar (c: char) : Dir = Dir.FromChar c
    /// `ofChar` without the exception.
    let tryOfChar (c: char) : Dir option = Dir.TryFromChar c |> Option.ofNullable
    /// N = (0, -1), E = (1, 0), S = (0, 1), W = (-1, 0).
    let delta (d: Dir) : Point = d.Delta
    let turnLeft (d: Dir) : Dir = d.TurnLeft()
    let turnRight (d: Dir) : Dir = d.TurnRight()
    let reverse (d: Dir) : Dir = d.Reverse()
    /// `N`, `E`, `S` or `W`.
    let toChar (d: Dir) : char = d.ToChar()
    /// `^`, `>`, `v` or `<`.
    let arrow (d: Dir) : char = d.Arrow()

/// Grids (KIT.md §2) over the host's `Grid<'T>` (row-major cells; `g[p]`, `g[x, y]` and
/// `g[p] <- v` work as they are). Positions are `Point`s.
[<RequireQualifiedAccess; CompilationRepresentation(CompilationRepresentationFlags.ModuleSuffix)>]
module Grid =
    /// One char per cell; width = the longest line, shorter rows padded with `' '`.
    let ofText (text: string) : Grid<char> = Kit.Grid text
    /// Digit values; non-digits are -1.
    let digits (text: string) : Grid<int> = Kit.DigitGrid text
    /// Each cell is `f c` (padding cells are `f ' '`).
    let parse (f: char -> 'T) (text: string) : Grid<'T> = Kit.ParseGrid(text, Func<char, 'T>(f))
    /// A `width` x `height` grid filled with `fill`.
    let create (width: int) (height: int) (fill: 'T) : Grid<'T> = Grid<'T>(width, height, fill)
    /// A `width` x `height` grid with `f p` at each position.
    let init (width: int) (height: int) (f: Point -> 'T) : Grid<'T> =
        Grid<'T>(width, height, Array.init (width * height) (fun i -> f (Point(i % width, i / width))))

    let width (g: Grid<'T>) : int = g.Width
    let height (g: Grid<'T>) : int = g.Height
    let inBounds (p: Point) (g: Grid<'T>) : bool = g.InBounds p
    /// The cell at `p`; throws outside the grid.
    let get (p: Point) (g: Grid<'T>) : 'T = g[p]
    /// The cell at `p`, or `None` outside the grid.
    let tryGet (p: Point) (g: Grid<'T>) : 'T option =
        match g.TryGet(p) with
        | true, v -> Some v
        | _ -> None
    /// The cell at `p`, or `fallback` outside the grid.
    let getOr (fallback: 'T) (p: Point) (g: Grid<'T>) : 'T = g.Get(p, fallback)
    /// The cell at `p` with both coordinates taken modulo the size (negatives wrap).
    let getWrap (p: Point) (g: Grid<'T>) : 'T = g.GetWrap p
    /// Sets the cell at `p` (patches the view when the grid is shown).
    let set (p: Point) (v: 'T) (g: Grid<'T>) : unit = g.Set(p, v)
    let fill (v: 'T) (g: Grid<'T>) : unit = g.Fill v

    /// The first position (row-major) holding `v`.
    let tryFind (v: 'T) (g: Grid<'T>) : Point option = g.Find(v) |> Option.ofNullable
    /// The first position (row-major) whose cell satisfies `pred`.
    let tryFindBy (pred: 'T -> bool) (g: Grid<'T>) : Point option =
        g.Find(Func<'T, bool>(pred)) |> Option.ofNullable
    /// `tryFind`, throwing `KeyNotFoundException` when `v` is absent.
    let find (v: 'T) (g: Grid<'T>) : Point =
        match tryFind v g with
        | Some p -> p
        | None -> raise (KeyNotFoundException(sprintf "%A is not in the grid" v))
    /// Every position holding `v`, row-major.
    let findAll (v: 'T) (g: Grid<'T>) : Point list = g.FindAll(v) |> List.ofSeq
    let findAllBy (pred: 'T -> bool) (g: Grid<'T>) : Point list = g.FindAll(Func<'T, bool>(pred)) |> List.ofSeq
    let count (v: 'T) (g: Grid<'T>) : int = g.Count(v)
    let countBy (pred: 'T -> bool) (g: Grid<'T>) : int = g.Count(Func<'T, bool>(pred))

    /// In-bounds neighbors in the order N, E, S, W.
    let neighbors4 (p: Point) (g: Grid<'T>) : Point list = g.Neighbors4(p) |> List.ofSeq
    /// In-bounds neighbors in the order N, NE, E, SE, S, SW, W, NW.
    let neighbors8 (p: Point) (g: Grid<'T>) : Point list = g.Neighbors8(p) |> List.ofSeq
    /// Every position, row-major.
    let positions (g: Grid<'T>) : Point list = g.Positions() |> List.ofSeq
    /// `(position, cell)` pairs, row-major (lazy).
    let items (g: Grid<'T>) : seq<Point * 'T> = g.Items() |> Seq.map (fun struct (p, v) -> p, v)
    let row (y: int) (g: Grid<'T>) : 'T[] = g.Row y
    let col (x: int) (g: Grid<'T>) : 'T[] = g.Col x
    let rows (g: Grid<'T>) : 'T[][] = g.Rows()
    let cols (g: Grid<'T>) : 'T[][] = g.Cols()

    let map (f: 'T -> 'U) (g: Grid<'T>) : Grid<'U> = g.Map(Func<'T, 'U>(f))
    let mapi (f: Point -> 'T -> 'U) (g: Grid<'T>) : Grid<'U> = g.Map(Func<Point, 'T, 'U>(fun p v -> f p v))
    let transpose (g: Grid<'T>) : Grid<'T> = g.Transpose()
    let rotateCw (g: Grid<'T>) : Grid<'T> = g.RotateCw()
    let rotateCcw (g: Grid<'T>) : Grid<'T> = g.RotateCcw()
    let flipH (g: Grid<'T>) : Grid<'T> = g.FlipH()
    let flipV (g: Grid<'T>) : Grid<'T> = g.FlipV()
    let copy (g: Grid<'T>) : Grid<'T> = g.Copy()
    /// Rows joined with `\n`, each row's cells concatenated.
    let toString (g: Grid<'T>) : string = g.ToString()

    /// Declares grid view `id` and links the grid to it (KIT.md §4): from then on `set` / `g[p] <- v`
    /// patch it (verbosity 3) or re-send it at the next frame (verbosity 2). Returns the grid, so it
    /// pipes: `let g = grid input |> Grid.show ctx "map"`. Free below verbosity 2. For the view
    /// handle (title, palette, highlights) use the host method: `g.Show(ctx, "map", "Title")`.
    let show (ctx: Ctx) (id: string) (g: Grid<'T>) : Grid<'T> =
        g.Show(ctx, id) |> ignore
        g

/// Counting multiset (KIT.md §2) over the host's `Counter<'K>` (`c[k]` reads 0 for a missing key).
[<RequireQualifiedAccess; CompilationRepresentation(CompilationRepresentationFlags.ModuleSuffix)>]
module Counter =
    let empty () : Counter<'K> = Counter<'K>()
    /// Counts the items.
    let ofSeq (items: seq<'K>) : Counter<'K> = Counter<'K>(items)
    /// Adds 1 to `key`.
    let add (key: 'K) (c: Counter<'K>) : unit = c.Add(key)
    /// Adds `n` to `key`.
    let addN (key: 'K) (n: int64) (c: Counter<'K>) : unit = c.Add(key, n)
    /// The count of `key` (0 when absent).
    let get (key: 'K) (c: Counter<'K>) : int64 = c.Get key
    let total (c: Counter<'K>) : int64 = c.Total()
    /// `(key, count)` sorted by count descending, then key ascending (ordinal for strings).
    let mostCommon (c: Counter<'K>) : ('K * int64) list =
        c.MostCommon() |> Seq.map (fun struct (k, n) -> k, n) |> List.ofSeq

/// A dictionary that creates missing values on read (`m[k]`), over the host's `DefaultMap`.
[<RequireQualifiedAccess; CompilationRepresentation(CompilationRepresentationFlags.ModuleSuffix)>]
module DefaultMap =
    /// `DefaultMap.create (fun () -> ResizeArray<int>())`.
    let create (factory: unit -> 'V) : DefaultMap<'K, 'V> = DefaultMap<'K, 'V>(Func<'V>(factory))
    /// The missing value is built from its key.
    let createBy (factory: 'K -> 'V) : DefaultMap<'K, 'V> = DefaultMap<'K, 'V>(Func<'K, 'V>(factory))

/// Inclusive integer intervals (KIT.md §2) over the host's `Interval` struct (`Interval(lo, hi)`,
/// `.Lo`, `.Hi`).
[<RequireQualifiedAccess; CompilationRepresentation(CompilationRepresentationFlags.ModuleSuffix)>]
module Interval =
    let create (lo: int64) (hi: int64) : Interval = Interval(lo, hi)
    let ofTuple (lo: int64, hi: int64) : Interval = Interval(lo, hi)
    let toTuple (iv: Interval) : int64 * int64 = iv.Lo, iv.Hi
    /// `hi - lo + 1`.
    let len (iv: Interval) : int64 = iv.Len
    let contains (x: int64) (iv: Interval) : bool = iv.Contains x
    let intersect (a: Interval) (b: Interval) : Interval option = a.Intersect b |> Option.ofNullable
    /// Sorted, with overlapping or adjacent intervals coalesced.
    let merge (intervals: seq<Interval>) : Interval list = Interval.Merge intervals |> List.ofSeq

/// A set of integers stored as disjoint inclusive intervals (mutable), over the host's `IntervalSet`.
[<RequireQualifiedAccess; CompilationRepresentation(CompilationRepresentationFlags.ModuleSuffix)>]
module IntervalSet =
    let empty () : IntervalSet = IntervalSet()
    let ofSeq (intervals: seq<Interval>) : IntervalSet = IntervalSet(intervals)
    let add (lo: int64) (hi: int64) (s: IntervalSet) : unit = s.Add(lo, hi)
    let remove (lo: int64) (hi: int64) (s: IntervalSet) : unit = s.Remove(lo, hi)
    let contains (x: int64) (s: IntervalSet) : bool = s.Contains x
    /// The number of integers in the set.
    let total (s: IntervalSet) : int64 = s.Total()
    let intervals (s: IntervalSet) : Interval list = List.ofSeq s.Intervals

/// Disjoint-set union over `0 .. n-1` (mutable), over the host's `UnionFind`.
[<RequireQualifiedAccess; CompilationRepresentation(CompilationRepresentationFlags.ModuleSuffix)>]
module UnionFind =
    let create (n: int) : UnionFind = UnionFind(n)
    let find (x: int) (uf: UnionFind) : int = uf.Find x
    /// True when `a` and `b` were in separate groups.
    let union (a: int) (b: int) (uf: UnionFind) : bool = uf.Union(a, b)
    let same (a: int) (b: int) (uf: UnionFind) : bool = uf.Same(a, b)
    /// The size of `x`'s group.
    let size (x: int) (uf: UnionFind) : int = uf.Size x
    /// The number of groups.
    let groups (uf: UnionFind) : int = uf.Groups
    /// Group sizes, descending.
    let groupSizes (uf: UnionFind) : int list = List.ofSeq (uf.GroupSizes())
    /// The members of each group.
    let members (uf: UnionFind) : int list list = uf.Members() |> Seq.map List.ofSeq |> List.ofSeq

/// The kit's free functions. `[<AutoOpen>]`: `open Adv` brings them in.
[<AutoOpen>]
module FSharpKit =

    // ---------------------------------------------------------------- input shaping (KIT.md §1)

    [<EditorBrowsable(EditorBrowsableState.Never)>]
    let inline textOfWith (_: ^w) (x: ^a) : string = ((^w or ^a): (static member Get: ^a -> string) x)

    /// The text of an `Input` or a `string`.
    let inline textOf (x: ^a) : string = textOfWith Unchecked.defaultof<TextOf> x

    // Every input function takes an `Input` or a `string` (a line, a block): `ints input`,
    // `lines input |> Array.map ints`.

    /// Split on `\n`, one trailing `\r` stripped per line, trailing empty lines dropped.
    let inline lines x : string[] = Kit.Lines(textOf x)
    /// Blank-line separated blocks, each its lines joined with `\n`.
    let inline blocks x : string[] = Kit.Blocks(textOf x)
    /// `blocks`.
    let inline sections x : string[] = Kit.Blocks(textOf x)
    /// Split on whitespace.
    let inline words x : string[] = Kit.Words(textOf x)
    /// Unicode scalar values as strings.
    let inline chars x : string[] = Kit.Chars(textOf x)
    /// Every integer; a `-` is a sign unless it follows a letter or digit (`5-8` is 5, 8).
    let inline ints x : int64[] = Kit.Ints(textOf x)
    /// Every run of digits (no signs).
    let inline uints x : int64[] = Kit.Uints(textOf x)
    /// Every decimal number, signs as for `ints`.
    let inline floats x : float[] = Kit.Floats(textOf x)
    /// `ints` of each line (an empty line gives `[||]`).
    let inline intRows x : int64[][] = Kit.IntRows(textOf x)
    /// One char per cell (see `Grid.ofText`).
    let inline grid x : Grid<char> = Kit.Grid(textOf x)
    /// Digit values; non-digits are -1.
    let inline digitGrid x : Grid<int> = Kit.DigitGrid(textOf x)
    /// Each cell is `f c`.
    let inline parseGrid (f: char -> 'T) x : Grid<'T> = Kit.ParseGrid(textOf x, Func<char, 'T>(f))

    /// Matches the whole string against a pattern (`{}`, `{:d}`, `{:f}`, `{:w}`, named `{x:d}`):
    /// `parse "{:w} {:d}" s |> Option.map (fun r -> r.Str 0, r.Long 1)`. `None` if it does not match.
    let inline parse (pattern: string) x : Parsed option = Kit.Parse(pattern, textOf x) |> Option.ofObj

    /// `parse` applied to each line.
    let inline parseLines (pattern: string) x : Parsed option[] =
        Kit.ParseLines(pattern, textOf x) |> Array.map Option.ofObj

    /// `match line with Parse "{x:d},{y:d}" r -> r.Long "x" + r.Long "y" | _ -> 0L`.
    let (|Parse|_|) (pattern: string) (s: string) : Parsed option = Kit.Parse(pattern, s) |> Option.ofObj

    // ---------------------------------------------------------------- geometry

    /// Deconstructs a point: `let (XY (x, y)) = p` or `fun (XY (x, y)) -> ...`.
    let (|XY|) (p: Point) : int * int = p.X, p.Y

    /// `|ax - bx| + |ay - by|`.
    let manhattan (a: Point) (b: Point) : int = a.Manhattan b

    /// The unit deltas N, E, S, W.
    let dirs4 : Point list = List.ofSeq Kit.Dirs4

    /// The unit deltas N, NE, E, SE, S, SW, W, NW.
    let dirs8 : Point list = List.ofSeq Kit.Dirs8

    // ---------------------------------------------------------------- searches (KIT.md §3)
    // Generic over the node type ('T: points, tuples, records, strings; structural equality).
    // `neighbors` returns any sequence (list, array, seq). Visualized versions are in `Viz`.

    /// Breadth-first search visiting every reachable node: `(bfs nbrs start).Dist`.
    let bfs (neighbors: 'T -> #seq<'T>) (start: 'T) : Search<'T, int64> = Host.bfs null None neighbors start

    /// Breadth-first search to `goal`: `r.GoalDist`, `r.Path`.
    let bfsTo (goal: 'T) (neighbors: 'T -> #seq<'T>) (start: 'T) : Search<'T, int64> =
        Host.bfs null (Some(Host.isNode goal)) neighbors start

    /// Breadth-first search to the first node satisfying `isGoal`.
    let bfsUntil (isGoal: 'T -> bool) (neighbors: 'T -> #seq<'T>) (start: 'T) : Search<'T, int64> =
        Host.bfs null (Some isGoal) neighbors start

    /// Depth-first preorder, neighbors in the order given.
    let dfs (neighbors: 'T -> #seq<'T>) (start: 'T) : 'T list = Kit.Dfs(start, Host.nbrs neighbors) |> List.ofSeq

    /// Dijkstra over every reachable node; `neighbors` yields `(node, cost)` with cost >= 0 of any
    /// numeric type (`int`, `int64`, `float`, ...).
    let dijkstra (neighbors: 'T -> #seq<'T * 'C>) (start: 'T) : Search<'T, 'C> = Host.dijkstra null None neighbors start

    /// Dijkstra to `goal`: `r.GoalDist`.
    let dijkstraTo (goal: 'T) (neighbors: 'T -> #seq<'T * 'C>) (start: 'T) : Search<'T, 'C> =
        Host.dijkstra null (Some(Host.isNode goal)) neighbors start

    /// Dijkstra to the first popped node satisfying `isGoal`.
    let dijkstraUntil (isGoal: 'T -> bool) (neighbors: 'T -> #seq<'T * 'C>) (start: 'T) : Search<'T, 'C> =
        Host.dijkstra null (Some isGoal) neighbors start

    /// A* to `goal` with an admissible `heuristic`: `Some (cost, path)` or `None` if unreachable.
    let astar (heuristic: 'T -> 'C) (goal: 'T) (neighbors: 'T -> #seq<'T * 'C>) (start: 'T) : ('C * 'T list) option =
        Host.astar null heuristic (Host.isNode goal) neighbors start

    /// A* to the first node satisfying `isGoal`.
    let astarUntil (heuristic: 'T -> 'C) (isGoal: 'T -> bool) (neighbors: 'T -> #seq<'T * 'C>) (start: 'T) : ('C * 'T list) option =
        Host.astar null heuristic isGoal neighbors start

    /// The 4-connected cells equal to the start cell, reachable from `start`, in BFS order.
    let floodFill (start: Point) (g: Grid<'T>) : Point list = Host.floodFill null null start g

    /// `floodFill` through cells with `same startValue value`.
    let floodFillBy (same: 'T -> 'T -> bool) (start: Point) (g: Grid<'T>) : Point list =
        Host.floodFill null (Func<'T, 'T, bool>(same)) start g

    /// Every 4-connected group of equal cells.
    let regions (g: Grid<'T>) : Point list list = Kit.Regions(g) |> Seq.map List.ofSeq |> List.ofSeq

    /// Kahn's algorithm (`(a, b)` puts `a` before `b`), ties to the smallest node; `None` on a cycle.
    /// Nodes that appear only in `edges` are included.
    let topoSort (edges: seq<'T * 'T>) (nodes: seq<'T>) : 'T list option =
        match Kit.TopoSort(nodes, edges |> Seq.map (fun (a, b) -> struct (a, b))) with
        | null -> None
        | r -> Some(List.ofSeq r)

    // ---------------------------------------------------------------- cycles, search, memo

    /// `(mu, lambda)`: the index of the first repeated state and the cycle length.
    let findCycle (step: 'T -> 'T) (start: 'T) : int64 * int64 =
        let struct (mu, lam) = Kit.FindCycle(start, Func<'T, 'T>(step))
        mu, lam

    /// The state after `n` steps, skipping ahead through the cycle.
    let nthState (step: 'T -> 'T) (n: int64) (start: 'T) : 'T = Kit.NthState(start, Func<'T, 'T>(step), n)

    /// The first `x` in `[lo, hi)` with `pred x` (monotone), or `hi`.
    let binarySearch (pred: int64 -> bool) (lo: int64) (hi: int64) : int64 = Kit.BinarySearch(lo, hi, Func<int64, bool>(pred))

    /// Caches `f` by argument (use a tuple for several): `let rec` through the result, or `memoizeRec`.
    let memoize (f: 'A -> 'R) : 'A -> 'R =
        let m = Kit.Memoize(Func<'A, 'R>(f))
        m.Invoke

    /// A memoized recursive function: `memoizeRec (fun self n -> if n < 2 then n else self (n-1) + self (n-2))`.
    let memoizeRec (f: ('A -> 'R) -> 'A -> 'R) : 'A -> 'R =
        let m = Kit.MemoizeRec(Func<Func<'A, 'R>, 'A, 'R>(fun self a -> f self.Invoke a))
        m.Invoke

    /// The `k`-element combinations in itertools order (lazy).
    let combinations (k: int) (items: seq<'T>) : seq<'T list> = Kit.Combinations(items, k) |> Seq.map List.ofArray

    /// The permutations in itertools order (lazy).
    let permutations (items: seq<'T>) : seq<'T list> = Kit.Permutations(items) |> Seq.map List.ofArray

    // ---------------------------------------------------------------- number theory, geometry

    /// Non-negative gcd.
    let gcd (a: int64) (b: int64) : int64 = Kit.Gcd(a, b)

    /// Non-negative lcm of all values (throws `OverflowException` past 64 bits).
    let lcm (values: seq<int64>) : int64 = Kit.Lcm(values)

    /// `(g, x, y)` with `a*x + b*y = g`.
    let egcd (a: int64) (b: int64) : int64 * int64 * int64 =
        let struct (g, x, y) = Kit.Egcd(a, b)
        g, x, y

    /// The inverse of `a` modulo `m`, if any.
    let modInv (a: int64) (m: int64) : int64 option = Kit.ModInv(a, m) |> Option.ofNullable

    /// `a` modulo `m` in `[0, m)` (unlike `%`, never negative).
    let modulo (a: int64) (m: int64) : int64 = Kit.Mod(a, m)

    /// `b^e mod m`.
    let modPow (b: int64) (e: int64) (m: int64) : int64 = Kit.ModPow(b, e, m)

    /// Generalized CRT: `Some (x, M)` (smallest non-negative `x`, combined modulus `M`) or `None`.
    let crt (residues: seq<int64>) (moduli: seq<int64>) : (int64 * int64) option =
        let r = Kit.Crt(residues, moduli)
        if r.HasValue then
            let struct (x, m) = r.Value
            Some(x, m)
        else
            None

    /// Absolute polygon area; vertices `(x, y)` in order (`int` or `int64`).
    let inline shoelace (points: seq< ^n * ^n >) : float =
        Kit.Shoelace(points |> Seq.map (fun (x, y) -> struct (int64 x, int64 y)))

    /// Pick's theorem for a lattice polygon given by its vertices `(x, y)`.
    let inline latticePoints (points: seq< ^n * ^n >) : {| Interior: int64; Boundary: int64 |} =
        let r = Kit.LatticePoints(points |> Seq.map (fun (x, y) -> struct (int64 x, int64 y)))
        {| Interior = r.Interior; Boundary = r.Boundary |}

/// Search instrumentation (KIT.md §4): the searches of `FSharpKit`, drawing on a grid view.
/// `let v = Viz.create ctx "map"` (after `Grid.show ctx "map" g`), then `start |> Viz.bfsTo v goal nbrs`.
/// They highlight `frontier`, `visited` and finally `path`, and end a frame per BFS layer or per
/// `every` pops (`Viz(ctx, "map", every = 100)` for the host constructor's options). Below
/// verbosity 2 the Viz is disabled and the search costs what the plain one does.
[<RequireQualifiedAccess; CompilationRepresentation(CompilationRepresentationFlags.ModuleSuffix)>]
module Viz =
    /// Draws on grid view `viewId`, a frame per step.
    let create (ctx: Ctx) (viewId: string) : Viz = new Viz(ctx, viewId)
    /// Draws on grid view `viewId`, a frame every `n` steps.
    let every (n: int) (ctx: Ctx) (viewId: string) : Viz = new Viz(ctx, viewId, n)

    let bfs (viz: Viz) (neighbors: 'T -> #seq<'T>) (start: 'T) : Search<'T, int64> = Host.bfs viz None neighbors start
    let bfsTo (viz: Viz) (goal: 'T) (neighbors: 'T -> #seq<'T>) (start: 'T) : Search<'T, int64> =
        Host.bfs viz (Some(Host.isNode goal)) neighbors start
    let bfsUntil (viz: Viz) (isGoal: 'T -> bool) (neighbors: 'T -> #seq<'T>) (start: 'T) : Search<'T, int64> =
        Host.bfs viz (Some isGoal) neighbors start
    let dijkstra (viz: Viz) (neighbors: 'T -> #seq<'T * 'C>) (start: 'T) : Search<'T, 'C> =
        Host.dijkstra viz None neighbors start
    let dijkstraTo (viz: Viz) (goal: 'T) (neighbors: 'T -> #seq<'T * 'C>) (start: 'T) : Search<'T, 'C> =
        Host.dijkstra viz (Some(Host.isNode goal)) neighbors start
    let dijkstraUntil (viz: Viz) (isGoal: 'T -> bool) (neighbors: 'T -> #seq<'T * 'C>) (start: 'T) : Search<'T, 'C> =
        Host.dijkstra viz (Some isGoal) neighbors start
    let astar (viz: Viz) (heuristic: 'T -> 'C) (goal: 'T) (neighbors: 'T -> #seq<'T * 'C>) (start: 'T) : ('C * 'T list) option =
        Host.astar viz heuristic (Host.isNode goal) neighbors start
    let astarUntil (viz: Viz) (heuristic: 'T -> 'C) (isGoal: 'T -> bool) (neighbors: 'T -> #seq<'T * 'C>) (start: 'T) : ('C * 'T list) option =
        Host.astar viz heuristic isGoal neighbors start
    let floodFill (viz: Viz) (start: Point) (g: Grid<'T>) : Point list = Host.floodFill viz null start g
    let floodFillBy (viz: Viz) (same: 'T -> 'T -> bool) (start: Point) (g: Grid<'T>) : Point list =
        Host.floodFill viz (Func<'T, 'T, bool>(same)) start g
