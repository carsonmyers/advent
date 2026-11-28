namespace Adv

open System.Collections.Generic

/// Views from F#: a thin layer over the C# host's view API (sdk/csharp/src/Views.cs, Ctx.cs,
/// Layout.cs), which already works from F# as it is (`ctx.Grid("map", rows).Title("Map")`,
/// `g.Set(x, y, "@")`, `ctx.Frame "step"`). This module only adds what is awkward from F#:
///
/// - functions for the pipeline style: `frame ctx "f1"`, `layout ctx node`;
/// - overloads that take F# reference tuples where the host takes C# value tuples (points
///   `(x, y)`, cells `(x, y, v)`, edges `(a, b)`, tree nodes `(id, label, parent option)`);
/// - map views from `(key, value)` sequences, and custom views/ops from `(string * obj)` lists.
///
/// The host's own value-tuple overloads stay usable too: `g.Highlight([ struct (1, 2) ], Style.Path)`.
/// It is `[<AutoOpen>]`, so `open Adv` brings it in.
[<AutoOpen>]
module FSharpViews =

    let inline private pts (cells: seq<int * int>) = cells |> Seq.map (fun (x, y) -> struct (x, y))

    let inline private edges (es: seq<string * string>) = es |> Seq.map (fun (a, b) -> struct (a, b))

    let private kvs (entries: seq<'k * 'v>) = entries |> Seq.map (fun (k, v) -> KeyValuePair(k, v))

    let private nodes (ns: seq<string * string * string option>) =
        ns |> Seq.map (fun (id, label, parent) -> struct (id, label, Option.toObj parent))

    /// A JSON object for a custom view's props, data or ops: `jsonObj [ "op", box "move"; "x", box 3 ]`.
    /// (The host encodes `IDictionary`; an F# `Map` or `dict` is not one, so build objects with this.)
    let jsonObj (fields: seq<string * obj>) : Dictionary<string, obj> =
        let d = Dictionary<string, obj>()
        for k, v in fields do d.[k] <- v
        d

    /// Ends a timeline step (`ctx.Frame label`): at verbosity 2 the changed views are sent as one
    /// snapshot each, at 3 every op has already been sent. Free below verbosity 2.
    let frame (ctx: Ctx) (label: string) : unit = ctx.Frame(label)

    /// `frame` with a label built only when views are on: `frameWith ctx (fun () -> $"step {i}")`.
    let frameWith (ctx: Ctx) (label: unit -> string) : unit = if ctx.Viz then ctx.Frame(label ())

    /// Arranges the views (`ctx.Layout root`): a view id, a view handle or a `Layout` node, e.g.
    /// `layout ctx (Layout.Row("map", Layout.Column("regs", "stack")))`.
    let layout (ctx: Ctx) (root: obj) : unit = ctx.Layout(root)

    type Ctx with
        /// A `map` view of `(key, value)` pairs (keys are stringified): `ctx.Map("regs", [ "a", 1; "b", 2 ])`.
        /// An F# `Map` works with the host's overload as it is.
        member ctx.Map(id: string, entries: seq<'k * 'v>, ?title: string) : MapView =
            ctx.Map(id, kvs entries, Option.toObj title)

        /// A `grid` view from rows of cells (`char[][]`, `int[][]`, ...; F# does not see a `'T[]`
        /// sequence as the host's `IEnumerable<IEnumerable<T>>`). Cells use the invariant culture.
        member ctx.Grid(id: string, cells: seq<'T[]>, ?title: string) : GridView =
            ctx.Grid(id, cells |> Seq.map (fun r -> r :> seq<'T>), Option.toObj title)

        /// A `grid` view from rows of cells as lists (`[ [ 1; 2 ]; [ 3; 4 ] ]`).
        member ctx.Grid(id: string, cells: seq<'T list>, ?title: string) : GridView =
            ctx.Grid(id, cells |> Seq.map (fun r -> r :> seq<'T>), Option.toObj title)

        /// A `tree` view of `(id, label, parent)` nodes, `None` for a root.
        member ctx.Tree(id: string, nodes': seq<string * string * string option>, ?title: string) : TreeView =
            ctx.Tree(id, nodes nodes', Option.toObj title)

        /// A custom-kind view; `props` and `data` as `(name, value)` lists (see `jsonObj`).
        member ctx.Custom(kind: string, id: string, props: seq<string * obj>, ?data: obj, ?title: string) : CustomView =
            ctx.Custom(kind, id, jsonObj props, Option.toObj data, Option.toObj title)

    type GridView with
        /// Sets several cells at once: `g.SetMany [ (1, 0, "@"); (2, 0, "#") ]`.
        member g.SetMany(cells: seq<int * int * string>) : unit =
            g.SetMany(cells |> Seq.map (fun (x, y, v) -> struct (x, y, v)))

        /// Replaces every cell from rows of cells (`char[][]`, `int[][]`, ...).
        member g.Snapshot(cells: seq<'T[]>) : unit = g.Snapshot(cells |> Seq.map (fun r -> r :> seq<'T>))

        /// Replaces every cell from rows of cells as lists.
        member g.Snapshot(cells: seq<'T list>) : unit = g.Snapshot(cells |> Seq.map (fun r -> r :> seq<'T>))

        /// Highlights cells: `g.Highlight([ (1, 0); (2, 0) ], Style.Path)`.
        member g.Highlight(cells: seq<int * int>, style: string) : unit = g.Highlight(pts cells, style)

        /// Sets one cell from a point tuple: `g.Set((x, y), "@")`.
        member g.Set(p: int * int, v: string) : unit = g.Set(fst p, snd p, v)

        /// Sets one cell from a point tuple: `g.Set((x, y), '@')`.
        member g.Set(p: int * int, v: char) : unit = g.Set(fst p, snd p, v)

        /// A palette from `(cell value, style or #rrggbb)` pairs: `g.Palette [ "#", "#666666"; "@", Style.Current ]`.
        member g.Palette(pairs: seq<string * string>) : GridView =
            let d = Dictionary<string, string>()
            for k, v in pairs do d.[k] <- v
            g.Palette(d)

    type MapView with
        /// Sets several keys: `m.Update [ "a", 1; "b", 2 ]`.
        member m.Update(entries: seq<'k * 'v>) : unit = m.Update(kvs entries)

        /// Replaces every entry.
        member m.Snapshot(entries: seq<'k * 'v>) : unit = m.Snapshot(kvs entries)

    type TreeView with
        /// Replaces every node: `(id, label, parent)`, `None` for a root.
        member t.Snapshot(nodes': seq<string * string * string option>) : unit = t.Snapshot(nodes nodes')

    type GraphView with
        /// Highlights edges: `gr.HighlightEdges([ "a", "b" ], Style.Path)`.
        member gr.HighlightEdges(es: seq<string * string>, style: string) : unit =
            gr.HighlightEdges(edges es, style)

        /// Highlights nodes and edges in one op.
        member gr.Highlight(ns: seq<string>, es: seq<string * string>, style: string) : unit =
            gr.Highlight(ns, edges es, style)

        /// Replaces the graph: node ids and `(from, to)` edges.
        member gr.Snapshot(ns: seq<string>, es: seq<string * string>) : unit = gr.Snapshot(ns, edges es)

    type SeriesView with
        /// Replaces every series: `s.Snapshot [ "cost", [ 1.0; 2.0 ] ]`.
        member s.Snapshot(series: seq<string * #seq<float>>) : unit =
            s.Snapshot(series |> Seq.map (fun (k, v) -> KeyValuePair(k, v :> seq<float>)))

    type CustomView with
        /// Sends one op as `(name, value)` fields: `cv.Op [ "op", box "move"; "x", box 3 ]`.
        member cv.Op(fields: seq<string * obj>) : unit = cv.Op(jsonObj fields)
