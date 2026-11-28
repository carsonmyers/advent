using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.Text;

namespace Adv;

// View handles: one typed method per op of crates/adv-protocol/src/views.rs (a port of
// sdk/python/adv/_views.py). Handles are created through Ctx (ctx.Grid(..), ctx.Array(..), ...).
// Below verbosity 2 (or in plain format) Ctx returns a disabled handle whose methods return after
// one null check, so solution code can call view methods unconditionally.
//
// The API is plain classes and methods (optional parameters, no extension methods, no `ref`
// tricks), so F# and VB.NET can call it too. Points are (int X, int Y) value tuples, edges
// (string From, string To) value tuples.

/// <summary>Named highlight styles (any other name hashes to a stable color; <c>#rrggbb</c> also works).</summary>
public static class Style
{
    public const string Current = "current";
    public const string Frontier = "frontier";
    public const string Visited = "visited";
    public const string Path = "path";
    public const string Good = "good";
    public const string Bad = "bad";
    public const string Dim = "dim";
}

/// <summary>Common view handle behavior: <see cref="Enabled"/>, <see cref="Id"/>, <see cref="Kind"/>.</summary>
public abstract class View
{
    private protected readonly Emitter? Em;
    private protected readonly Slot? S;

    private protected View(Emitter? em, Slot? slot)
    {
        Em = em;
        S = slot;
    }

    /// <summary>False for the inert handle returned below verbosity 2 (every method is a no-op).</summary>
    public bool Enabled => S is not null;

    /// <summary>The view id (null when disabled).</summary>
    public string? Id => S?.Id;

    /// <summary>The view kind (<c>grid</c>, ...; null when disabled).</summary>
    public string? Kind => S?.Kind;

    private protected static void Mark(Slot s, bool data)
    {
        if (data) s.DataDirty = true;
        else s.DecoDirty = true;
    }

    private protected static string Str(object? o) =>
        o as string ?? Convert.ToString(o, CultureInfo.InvariantCulture) ?? "";

    private protected static JsonBuilder NewOp(string name) => new JsonBuilder().Str("op", name);
}

/// <summary>Builders shared by every kind (<c>Title</c>, <c>Prop</c>) and <c>ClearHighlight</c>.</summary>
public abstract class View<TSelf> : View where TSelf : View<TSelf>
{
    private protected View(Emitter? em, Slot? slot) : base(em, slot) { }

    /// <summary>Set the title shown above the view.</summary>
    public TSelf Title(string title)
    {
        if (S is { } s)
        {
            s.Title = title;
            Em!.SetMeta(s);
        }
        return (TSelf)this;
    }

    /// <summary>Set one view prop (any JSON-able value).</summary>
    public TSelf Prop(string key, object? value)
    {
        if (S is { } s)
        {
            (s.Props ??= new OrderedDictionary<string, object?>())[key] = value;
            Em!.SetMeta(s);
        }
        return (TSelf)this;
    }

    /// <summary>Clear the highlights of one style, or every highlight when <paramref name="style"/> is null.</summary>
    public void ClearHighlight(string? style = null)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        string op = style is null ? "{\"op\":\"clear_highlight\"}" : NewOp("clear_highlight").Str("style", style).ToString();
        if (s.Shadow is CustomShadow c)
        {
            if (p) Em.WriteOp(s, op);
            else
            {
                c.Pending.Add(op);
                s.DecoDirty = true;
            }
            return;
        }
        bool data = s.Shadow.ClearHighlight(style);
        if (p) Em.WriteOp(s, op);
        else Mark(s, data);
    }

    /// <summary>Clear every highlight.</summary>
    public void ClearHighlights() => ClearHighlight(null);
}

// ---------------------------------------------------------------------------------- text

/// <summary><c>text</c> view: a block of text.</summary>
public sealed class TextView : View<TextView>
{
    internal static readonly TextView Off = new(null, null);
    internal TextView(Emitter? em, Slot? slot) : base(em, slot) { }

    public void Set(string text)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        ((TextShadow)s.Shadow).Text = text;
        if (p) Em.WriteOp(s, NewOp("set").Str("text", text).ToString());
        else s.DataDirty = true;
    }

    public void Append(string text)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        ((TextShadow)s.Shadow).Text += text;
        if (p) Em.WriteOp(s, NewOp("append").Str("text", text).ToString());
        else s.DataDirty = true;
    }

    public void Snapshot(string text)
    {
        if (S is { } s) Em!.Replace(s, new TextShadow(text));
    }
}

// ---------------------------------------------------------------------------------- grid

/// <summary>Turns the accepted grid shapes into rows of cells.</summary>
internal static class GridRows
{
    public static string[] Split(string row)
    {
        var cells = new List<string>(row.Length);
        foreach (var r in row.EnumerateRunes()) cells.Add(r.ToString());
        return cells.ToArray();
    }

    /// <summary>A string with newlines: one row per line (a trailing newline and <c>\r</c> are dropped).</summary>
    public static List<string[]> FromText(string text)
    {
        var lines = new List<string>(text.Split('\n'));
        if (lines.Count > 0 && lines[^1].Length == 0) lines.RemoveAt(lines.Count - 1);
        var rows = new List<string[]>(lines.Count);
        foreach (var l in lines) rows.Add(Split(l.TrimEnd('\r')));
        return rows;
    }

    public static List<string[]> FromRows(IEnumerable<string> rows)
    {
        var outp = new List<string[]>();
        foreach (var r in rows) outp.Add(Split(r));
        return outp;
    }

    public static List<string[]> FromCells<T>(IEnumerable<IEnumerable<T>> cells)
    {
        var outp = new List<string[]>();
        foreach (var row in cells)
        {
            var r = new List<string>();
            foreach (var c in row) r.Add(c as string ?? Convert.ToString(c, CultureInfo.InvariantCulture) ?? "");
            outp.Add(r.ToArray());
        }
        return outp;
    }

    public static List<string[]> FromArray<T>(T[,] cells)
    {
        int h = cells.GetLength(0), w = cells.GetLength(1);
        var outp = new List<string[]>(h);
        for (int y = 0; y < h; y++)
        {
            var r = new string[w];
            for (int x = 0; x < w; x++)
            {
                object? c = cells[y, x];
                r[x] = c as string ?? Convert.ToString(c, CultureInfo.InvariantCulture) ?? "";
            }
            outp.Add(r);
        }
        return outp;
    }
}

/// <summary>
/// <c>grid</c> view. Coordinates are <c>x</c> = column, <c>y</c> = row (<c>cells[y][x]</c>). A cell is
/// a short string, usually one character.
/// </summary>
public sealed class GridView : View<GridView>
{
    internal static readonly GridView Off = new(null, null);
    internal GridView(Emitter? em, Slot? slot) : base(em, slot) { }

    /// <summary>Cell value → style or <c>#rrggbb</c>: <c>{ ["#"] = "#555555", ["O"] = Style.Good }</c>.</summary>
    public GridView Palette(IDictionary<string, string> palette)
    {
        if (S is null) return this;
        var d = new OrderedDictionary<string, object?>();
        foreach (var kv in palette) d[kv.Key] = kv.Value;
        return Prop("palette", d);
    }

    /// <summary>One palette entry (adds to the existing palette).</summary>
    public GridView Palette(string value, string style)
    {
        if (S is not { } s) return this;
        var d = s.Props?.GetValueOrDefault("palette") as OrderedDictionary<string, object?> ?? new OrderedDictionary<string, object?>();
        d[value] = style;
        return Prop("palette", d);
    }

    public GridView CellWidth(int width) => Prop("cell_width", width);

    public GridView Rulers(bool on = true) => Prop("rulers", on);

    /// <summary>Width and height of the mirrored grid (0 when disabled).</summary>
    public int Width => S is { } s ? ((GridShadow)s.Shadow).W : 0;
    public int Height => S is { } s ? ((GridShadow)s.Shadow).H : 0;

    public void Set(int x, int y, string v)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        ((GridShadow)s.Shadow).Set(x, y, v);
        if (p)
        {
            var sb = new StringBuilder("{\"op\":\"set\",\"x\":", 48);
            sb.Append(x.ToString(CultureInfo.InvariantCulture)).Append(",\"y\":")
              .Append(y.ToString(CultureInfo.InvariantCulture)).Append(",\"v\":");
            Json.WriteString(sb, v);
            Em.WriteOp(s, sb.Append('}').ToString());
        }
        else s.DataDirty = true;
    }

    public void Set(int x, int y, char v)
    {
        if (S is not null) Set(x, y, v.ToString());
    }

    public void Set((int X, int Y) p, string v) => Set(p.X, p.Y, v);
    public void Set((int X, int Y) p, char v) => Set(p.X, p.Y, v);

    /// <summary>Set many cells in one op.</summary>
    public void SetMany(IEnumerable<(int X, int Y, string V)> cells)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        var sh = (GridShadow)s.Shadow;
        var list = new List<(int X, int Y, string V)>(cells);
        foreach (var (x, y, v) in list) sh.Set(x, y, v);
        if (!p)
        {
            s.DataDirty = true;
            return;
        }
        Em.WriteOp(s, NewOp("set_many").With("cells", sb =>
        {
            sb.Append('[');
            for (int i = 0; i < list.Count; i++)
            {
                if (i > 0) sb.Append(',');
                sb.Append('[').Append(list[i].X.ToString(CultureInfo.InvariantCulture)).Append(',')
                  .Append(list[i].Y.ToString(CultureInfo.InvariantCulture)).Append(',');
                Json.WriteString(sb, list[i].V);
                sb.Append(']');
            }
            sb.Append(']');
        }).ToString());
    }

    public void Fill(string v)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        ((GridShadow)s.Shadow).Fill(v);
        if (p) Em.WriteOp(s, NewOp("fill").Str("v", v).ToString());
        else s.DataDirty = true;
    }

    public void Fill(char v)
    {
        if (S is not null) Fill(v.ToString());
    }

    /// <summary>Resize, keeping the overlapping cells; new cells get <paramref name="fill"/> (default a space).</summary>
    public void Resize(int width, int height, string? fill = null)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        ((GridShadow)s.Shadow).Resize(width, height, fill);
        if (!p)
        {
            s.DataDirty = true;
            return;
        }
        var op = NewOp("resize").Int("width", width).Int("height", height);
        if (fill is not null) op.Str("fill", fill);
        Em.WriteOp(s, op.ToString());
    }

    /// <summary>Highlight <paramref name="cells"/> with <paramref name="style"/> until cleared.</summary>
    public void Highlight(IEnumerable<(int X, int Y)> cells, string style)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        var list = new List<(int, int)>(cells);
        var marks = ((GridShadow)s.Shadow).Marks;
        foreach (var c in list) marks.Add(c, style);
        if (p) Em.WriteOp(s, NewOp("highlight").With("cells", sb => JArr.Points(sb, list)).Str("style", style).ToString());
        else s.DecoDirty = true;
    }

    /// <summary>Highlight one cell.</summary>
    public void Highlight(int x, int y, string style)
    {
        if (S is not null) Highlight([(x, y)], style);
    }

    /// <summary>A text label drawn on a cell (until <see cref="ClearMarkers"/>).</summary>
    public void Marker(int x, int y, string label, string? style = null)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        ((GridShadow)s.Shadow).Markers[(x, y)] = (label, style);
        if (!p)
        {
            s.DecoDirty = true;
            return;
        }
        var op = NewOp("marker").Int("x", x).Int("y", y).Str("label", label);
        if (style is not null) op.Str("style", style);
        Em.WriteOp(s, op.ToString());
    }

    public void ClearMarkers()
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        ((GridShadow)s.Shadow).Markers.Clear();
        if (p) Em.WriteOp(s, "{\"op\":\"clear_markers\"}");
        else s.DecoDirty = true;
    }

    /// <summary>Replace the whole grid: one string per row (one character per cell).</summary>
    public void Snapshot(IEnumerable<string> rows)
    {
        if (S is { } s) Em!.Replace(s, new GridShadow(GridRows.FromRows(rows)));
    }

    /// <summary>Replace the whole grid from a string with newlines.</summary>
    public void Snapshot(string text)
    {
        if (S is { } s) Em!.Replace(s, new GridShadow(GridRows.FromText(text)));
    }

    /// <summary>Replace the whole grid from rows of cells (each cell formatted with the invariant culture).</summary>
    public void Snapshot<T>(IEnumerable<IEnumerable<T>> cells)
    {
        if (S is { } s) Em!.Replace(s, new GridShadow(GridRows.FromCells(cells)));
    }

    /// <summary>Replace the whole grid from a <c>[y, x]</c> array.</summary>
    public void Snapshot<T>(T[,] cells)
    {
        if (S is { } s) Em!.Replace(s, new GridShadow(GridRows.FromArray(cells)));
    }
}

// ---------------------------------------------------------------------------------- array

/// <summary><c>array</c> view: a list of JSON values, with named index pointers.</summary>
public sealed class ArrayView : View<ArrayView>
{
    internal static readonly ArrayView Off = new(null, null);
    internal ArrayView(Emitter? em, Slot? slot) : base(em, slot) { }

    private ArrayShadow Sh(Slot s) => (ArrayShadow)s.Shadow;

    public void Set(int i, object? v)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        Sh(s).Set(i, v);
        if (p) Em.WriteOp(s, NewOp("set").Int("i", i).Val("v", v).ToString());
        else s.DataDirty = true;
    }

    public void Push(object? v)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        Sh(s).Items.Add(v);
        if (p) Em.WriteOp(s, NewOp("push").Val("v", v).ToString());
        else s.DataDirty = true;
    }

    public void Pop()
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        Sh(s).Pop();
        if (p) Em.WriteOp(s, "{\"op\":\"pop\"}");
        else s.DataDirty = true;
    }

    public void Insert(int i, object? v)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        Sh(s).Insert(i, v);
        if (p) Em.WriteOp(s, NewOp("insert").Int("i", i).Val("v", v).ToString());
        else s.DataDirty = true;
    }

    public void Remove(int i)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        Sh(s).Remove(i);
        if (p) Em.WriteOp(s, NewOp("remove").Int("i", i).ToString());
        else s.DataDirty = true;
    }

    public void Swap(int i, int j)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        Sh(s).Swap(i, j);
        if (p) Em.WriteOp(s, NewOp("swap").Int("i", i).Int("j", j).ToString());
        else s.DataDirty = true;
    }

    /// <summary>A named index pointer (<c>lo</c>, <c>hi</c>); <c>null</c> removes it.</summary>
    public void Pointer(string name, int? i)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        Sh(s).Pointer(name, i);
        if (p) Em.WriteOp(s, NewOp("pointer").Str("name", name).Val("i", i).ToString());
        else s.DataDirty = true;
    }

    public void Highlight(IEnumerable<int> indices, string style)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        var list = new List<int>(indices);
        foreach (int i in list) Sh(s).Marks.Add(i, style);
        if (p) Em.WriteOp(s, NewOp("highlight").With("indices", sb => JArr.Ints(sb, list)).Str("style", style).ToString());
        else s.DecoDirty = true;
    }

    public void Highlight(int i, string style)
    {
        if (S is not null) Highlight([i], style);
    }

    public void Snapshot<T>(IEnumerable<T> items)
    {
        if (S is { } s) Em!.Replace(s, new ArrayShadow(Items(items)));
    }

    internal static List<object?> Items<T>(IEnumerable<T>? items)
    {
        var l = new List<object?>();
        if (items is not null)
            foreach (var x in items) l.Add(x);
        return l;
    }
}

// ---------------------------------------------------------------------------------- map

/// <summary><c>map</c> view: key/value entries in insertion order (good for registers). Keys are stringified.</summary>
public sealed class MapView : View<MapView>
{
    internal static readonly MapView Off = new(null, null);
    internal MapView(Emitter? em, Slot? slot) : base(em, slot) { }

    private MapShadow Sh(Slot s) => (MapShadow)s.Shadow;

    /// <summary>Show the entries sorted by key.</summary>
    public MapView Sorted(bool on = true) => Prop("sorted", on);

    public void Set(object key, object? v)
    {
        if (S is not { } s) return;
        string k = Str(key);
        bool p = Em!.BeginOp(s);
        Sh(s).Entries[k] = v;
        if (p) Em.WriteOp(s, NewOp("set").Str("k", k).Val("v", v).ToString());
        else s.DataDirty = true;
    }

    public void Delete(object key)
    {
        if (S is not { } s) return;
        string k = Str(key);
        bool p = Em!.BeginOp(s);
        Sh(s).Entries.Remove(k);
        if (p) Em.WriteOp(s, NewOp("del").Str("k", k).ToString());
        else s.DataDirty = true;
    }

    public void Clear()
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        Sh(s).Entries.Clear();
        if (p) Em.WriteOp(s, "{\"op\":\"clear\"}");
        else s.DataDirty = true;
    }

    /// <summary><see cref="Set"/> for every entry.</summary>
    public void Update<TKey, TValue>(IEnumerable<KeyValuePair<TKey, TValue>> entries)
    {
        if (S is null) return;
        foreach (var kv in entries) Set(kv.Key!, kv.Value);
    }

    public void Highlight<T>(IEnumerable<T> keys, string style)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        var list = new List<string>();
        foreach (var k in keys) list.Add(Str(k));
        foreach (var k in list) Sh(s).Marks.Add(k, style);
        if (p) Em.WriteOp(s, NewOp("highlight").With("keys", sb => JArr.Strs(sb, list)).Str("style", style).ToString());
        else s.DecoDirty = true;
    }

    public void Snapshot<TKey, TValue>(IEnumerable<KeyValuePair<TKey, TValue>> entries)
    {
        if (S is { } s) Em!.Replace(s, new MapShadow(Entries(entries)));
    }

    internal static OrderedDictionary<string, object?> Entries<TKey, TValue>(IEnumerable<KeyValuePair<TKey, TValue>>? entries)
    {
        var d = new OrderedDictionary<string, object?>();
        if (entries is not null)
            foreach (var kv in entries) d[Str(kv.Key)] = kv.Value;
        return d;
    }
}

// ---------------------------------------------------------------------------------- tree

/// <summary><c>tree</c> view: nodes with an id, a label and an optional parent id.</summary>
public sealed class TreeView : View<TreeView>
{
    internal static readonly TreeView Off = new(null, null);
    internal TreeView(Emitter? em, Slot? slot) : base(em, slot) { }

    private TreeShadow Sh(Slot s) => (TreeShadow)s.Shadow;

    /// <summary>Add (or replace) a node; the label defaults to the id.</summary>
    public void AddNode(string id, string? label = null, string? parent = null)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        string l = label ?? id;
        Sh(s).Nodes[id] = (l, parent);
        if (!p)
        {
            s.DataDirty = true;
            return;
        }
        var op = NewOp("add_node").Str("id", id).Str("label", l);
        if (parent is not null) op.Str("parent", parent);
        Em.WriteOp(s, op.ToString());
    }

    public void SetLabel(string id, string label)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        Sh(s).SetLabel(id, label);
        if (p) Em.WriteOp(s, NewOp("set_label").Str("id", id).Str("label", label).ToString());
        else s.DataDirty = true;
    }

    /// <summary>Remove the node and its subtree.</summary>
    public void Remove(string id)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        Sh(s).Remove(id);
        if (p) Em.WriteOp(s, NewOp("remove").Str("id", id).ToString());
        else s.DataDirty = true;
    }

    public void Highlight(IEnumerable<string> ids, string style)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        var list = new List<string>(ids);
        foreach (var i in list) Sh(s).Marks.Add(i, style);
        if (p) Em.WriteOp(s, NewOp("highlight").With("ids", sb => JArr.Strs(sb, list)).Str("style", style).ToString());
        else s.DecoDirty = true;
    }

    public void Highlight(string id, string style)
    {
        if (S is not null) Highlight([id], style);
    }

    /// <summary>Replace every node: <c>(id, label, parent)</c>, parent null for a root.</summary>
    public void Snapshot(IEnumerable<(string Id, string Label, string? Parent)> nodes)
    {
        if (S is { } s) Em!.Replace(s, new TreeShadow(Nodes(nodes)));
    }

    internal static OrderedDictionary<string, (string, string?)> Nodes(IEnumerable<(string Id, string Label, string? Parent)>? nodes)
    {
        var d = new OrderedDictionary<string, (string, string?)>();
        if (nodes is not null)
            foreach (var (id, label, parent) in nodes) d[id] = (label, parent);
        return d;
    }
}

// ---------------------------------------------------------------------------------- graph

/// <summary><c>graph</c> view: nodes (optionally positioned) and edges.</summary>
public sealed class GraphView : View<GraphView>
{
    internal static readonly GraphView Off = new(null, null);
    internal GraphView(Emitter? em, Slot? slot) : base(em, slot) { }

    private GraphShadow Sh(Slot s) => (GraphShadow)s.Shadow;

    /// <summary>Draw edges as arrows.</summary>
    public GraphView Directed(bool on = true) => Prop("directed", on);

    /// <summary>Add (or replace) a node; <paramref name="x"/>/<paramref name="y"/> pin its position.</summary>
    public void AddNode(string id, string? label = null, double? x = null, double? y = null)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        var n = new GraphShadow.Node(id, label, x, y);
        Sh(s).AddNode(n);
        if (p) Em.WriteOp(s, NewOp("add_node").Raw("node", n.Json()).ToString());
        else s.DataDirty = true;
    }

    public void AddEdge(string from, string to, string? label = null)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        var e = new GraphShadow.Edge(from, to, label);
        Sh(s).Edges.Add(e);
        if (p) Em.WriteOp(s, NewOp("add_edge").Raw("edge", e.Json()).ToString());
        else s.DataDirty = true;
    }

    /// <summary>Remove a node and its incident edges.</summary>
    public void RemoveNode(string id)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        Sh(s).RemoveNode(id);
        if (p) Em.WriteOp(s, NewOp("remove_node").Str("id", id).ToString());
        else s.DataDirty = true;
    }

    public void RemoveEdge(string from, string to)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        Sh(s).RemoveEdge(from, to);
        if (p) Em.WriteOp(s, NewOp("remove_edge").Str("from", from).Str("to", to).ToString());
        else s.DataDirty = true;
    }

    public void SetLabel(string id, string label)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        Sh(s).SetLabel(id, label);
        if (p) Em.WriteOp(s, NewOp("set_label").Str("id", id).Str("label", label).ToString());
        else s.DataDirty = true;
    }

    /// <summary>Highlight nodes and edges (either may be null) with <paramref name="style"/>.</summary>
    public void Highlight(IEnumerable<string>? nodes, IEnumerable<(string From, string To)>? edges, string style = Style.Current)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        var ns = nodes is null ? new List<string>() : new List<string>(nodes);
        var es = edges is null ? new List<(string, string)>() : new List<(string, string)>(edges);
        var sh = Sh(s);
        foreach (var n in ns) sh.NodeMarks.Add(n, style);
        foreach (var e in es) sh.EdgeMarks.Add(e, style);
        if (p)
            Em.WriteOp(s, NewOp("highlight").With("nodes", sb => JArr.Strs(sb, ns))
                .With("edges", sb => JArr.Pairs(sb, es)).Str("style", style).ToString());
        else s.DecoDirty = true;
    }

    public void HighlightNodes(IEnumerable<string> nodes, string style) => Highlight(nodes, null, style);

    public void HighlightEdges(IEnumerable<(string From, string To)> edges, string style) => Highlight(null, edges, style);

    /// <summary>Replace the whole graph: node ids, and <c>(from, to)</c> edges.</summary>
    public void Snapshot(IEnumerable<string> nodes, IEnumerable<(string From, string To)>? edges = null)
    {
        if (S is not { } s) return;
        var sh = new GraphShadow();
        foreach (var n in nodes) sh.AddNode(new GraphShadow.Node(n, null, null, null));
        if (edges is not null)
            foreach (var (f, t) in edges) sh.Edges.Add(new GraphShadow.Edge(f, t, null));
        Em!.Replace(s, sh);
    }
}

// ---------------------------------------------------------------------------------- code

/// <summary><c>code</c> view: a listing plus the current line (<c>pc</c>), for assembly-style puzzles.</summary>
public sealed class CodeView : View<CodeView>
{
    internal static readonly CodeView Off = new(null, null);
    internal CodeView(Emitter? em, Slot? slot) : base(em, slot) { }

    private CodeShadow Sh(Slot s) => (CodeShadow)s.Shadow;

    /// <summary>The current line (null: none).</summary>
    public void Pc(int? line)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        Sh(s).Pc = line;
        if (p) Em.WriteOp(s, NewOp("pc").Val("line", line).ToString());
        else s.DataDirty = true;
    }

    public void EditLine(int line, string text)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        Sh(s).EditLine(line, text);
        if (p) Em.WriteOp(s, NewOp("edit_line").Int("line", line).Str("text", text).ToString());
        else s.DataDirty = true;
    }

    public void InsertLine(int line, string text)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        Sh(s).InsertLine(line, text);
        if (p) Em.WriteOp(s, NewOp("insert_line").Int("line", line).Str("text", text).ToString());
        else s.DataDirty = true;
    }

    public void DeleteLine(int line)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        Sh(s).DeleteLine(line);
        if (p) Em.WriteOp(s, NewOp("delete_line").Int("line", line).ToString());
        else s.DataDirty = true;
    }

    /// <summary>A side annotation; empty text removes it.</summary>
    public void Annotate(int line, string text)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        Sh(s).Annotate(line, text);
        if (p) Em.WriteOp(s, NewOp("annotate").Int("line", line).Str("text", text).ToString());
        else s.DataDirty = true;
    }

    public void Highlight(IEnumerable<int> lines, string style)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        var list = new List<int>(lines);
        foreach (int l in list) Sh(s).Marks.Add(l, style);
        if (p) Em.WriteOp(s, NewOp("highlight").With("lines", sb => JArr.Ints(sb, list)).Str("style", style).ToString());
        else s.DecoDirty = true;
    }

    public void Highlight(int line, string style)
    {
        if (S is not null) Highlight([line], style);
    }

    public void Snapshot(IEnumerable<string> lines, int? pc = null)
    {
        if (S is { } s) Em!.Replace(s, new CodeShadow(new List<string>(lines), pc));
    }
}

// ---------------------------------------------------------------------------------- memory

/// <summary><c>memory</c> view: integer cells from a base address, with named pointers (<c>ip</c>, <c>sp</c>).</summary>
public sealed class MemoryView : View<MemoryView>
{
    internal static readonly MemoryView Off = new(null, null);
    internal MemoryView(Emitter? em, Slot? slot) : base(em, slot) { }

    private MemoryShadow Sh(Slot s) => (MemoryShadow)s.Shadow;

    /// <summary>Display radix (2, 8, 10, 16).</summary>
    public MemoryView Radix(int radix) => Prop("radix", radix);

    /// <summary>Cells per row.</summary>
    public MemoryView Width(int width) => Prop("width", width);

    /// <summary>Set one cell (the mirror grows to cover <paramref name="addr"/>).</summary>
    public void Set(long addr, long v)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        Sh(s).Set(addr, v);
        if (p) Em.WriteOp(s, NewOp("set").Int("addr", addr).Int("v", v).ToString());
        else s.DataDirty = true;
    }

    /// <summary>A named address pointer; <c>null</c> removes it.</summary>
    public void Pointer(string name, long? addr)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        Sh(s).Pointer(name, addr);
        if (p) Em.WriteOp(s, NewOp("pointer").Str("name", name).Val("addr", addr).ToString());
        else s.DataDirty = true;
    }

    public void Highlight(IEnumerable<long> addrs, string style)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        var list = new List<long>(addrs);
        foreach (long a in list) Sh(s).Marks.Add(a, style);
        if (p) Em.WriteOp(s, NewOp("highlight").With("addrs", sb => JArr.Ints(sb, list)).Str("style", style).ToString());
        else s.DecoDirty = true;
    }

    public void Highlight(IEnumerable<int> addrs, string style)
    {
        if (S is null) return;
        var l = new List<long>();
        foreach (int a in addrs) l.Add(a);
        Highlight(l, style);
    }

    public void Highlight(long addr, string style)
    {
        if (S is not null) Highlight(new List<long> { addr }, style);
    }

    public void Snapshot(IEnumerable<long> cells, long baseAddr = 0)
    {
        if (S is { } s) Em!.Replace(s, new MemoryShadow(new List<long>(cells), baseAddr));
    }

    public void Snapshot(IEnumerable<int> cells, long baseAddr = 0)
    {
        if (S is { } s) Em!.Replace(s, new MemoryShadow(Longs(cells), baseAddr));
    }

    internal static List<long> Longs(IEnumerable<int>? cells)
    {
        var l = new List<long>();
        if (cells is not null)
            foreach (int c in cells) l.Add(c);
        return l;
    }
}

// ---------------------------------------------------------------------------------- series

/// <summary><c>series</c> view: named numeric series plotted against their index.</summary>
public sealed class SeriesView : View<SeriesView>
{
    internal static readonly SeriesView Off = new(null, null);
    internal SeriesView(Emitter? em, Slot? slot) : base(em, slot) { }

    public void Push(string name, double v)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        ((SeriesShadow)s.Shadow).Push(name, v);
        if (p) Em.WriteOp(s, NewOp("push").Str("name", name).Num("v", v).ToString());
        else s.DataDirty = true;
    }

    /// <summary>Clear one series, or all of them when <paramref name="name"/> is null.</summary>
    public void Clear(string? name = null)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        ((SeriesShadow)s.Shadow).Clear(name);
        if (p) Em.WriteOp(s, name is null ? "{\"op\":\"clear\"}" : NewOp("clear").Str("name", name).ToString());
        else s.DataDirty = true;
    }

    public void ClearAll() => Clear(null);

    /// <summary>Replace every series.</summary>
    public void Snapshot<TSeq>(IEnumerable<KeyValuePair<string, TSeq>> series) where TSeq : IEnumerable<double>
    {
        if (S is not { } s) return;
        var d = new Dictionary<string, List<double>>();
        foreach (var kv in series) d[kv.Key] = new List<double>(kv.Value);
        Em!.Replace(s, new SeriesShadow(d));
    }
}

// ---------------------------------------------------------------------------------- custom

/// <summary>A custom-kind view (rendered by a plugin, JSON fallback otherwise). Data and ops are opaque JSON.</summary>
public sealed class CustomView : View<CustomView>
{
    internal static readonly CustomView Off = new(null, null);
    internal CustomView(Emitter? em, Slot? slot) : base(em, slot) { }

    /// <summary>Replace the view's data (any JSON-able value).</summary>
    public void Snapshot(object? data)
    {
        if (S is { } s) Em!.Replace(s, new CustomShadow(data, true));
    }

    /// <summary>Send one op (a JSON object with an <c>op</c> key). At verbosity 2 ops are queued and sent as one patch per frame.</summary>
    public void Op(object op)
    {
        if (S is not { } s) return;
        bool p = Em!.BeginOp(s);
        string json = Json.Encode(op);
        if (p) Em.WriteOp(s, json);
        else
        {
            ((CustomShadow)s.Shadow).Pending.Add(json);
            s.DecoDirty = true;
        }
    }

    /// <summary>Same as <see cref="Op"/>.</summary>
    public void Patch(object op) => Op(op);
}
