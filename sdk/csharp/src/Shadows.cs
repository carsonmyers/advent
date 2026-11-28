using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text;

namespace Adv;

// Per-kind view mirrors ("shadows"), a port of the shadow classes in sdk/python/adv/_emit.py.
// Every op a view handle sends is applied to its shadow (verbosity >= 2). At verbosity 2 a data
// change makes the emitter re-send a snapshot (WriteData) at the next frame, followed by one patch
// with the sticky decorations (Decorations(afterSnapshot: true)); a decoration-only change sends
// one patch that clears the highlights and re-sends the current ones (Decorations(false)).
// The typed apply methods live on each shadow; the view handles (Views.cs) call them directly.

/// <summary>Helpers for writing JSON arrays into a buffer.</summary>
internal static class JArr
{
    public static void Ints(StringBuilder sb, IEnumerable<long> xs)
    {
        sb.Append('[');
        bool first = true;
        foreach (long x in xs)
        {
            if (!first) sb.Append(',');
            first = false;
            sb.Append(x.ToString(CultureInfo.InvariantCulture));
        }
        sb.Append(']');
    }

    public static void Ints(StringBuilder sb, IEnumerable<int> xs)
    {
        sb.Append('[');
        bool first = true;
        foreach (int x in xs)
        {
            if (!first) sb.Append(',');
            first = false;
            sb.Append(x.ToString(CultureInfo.InvariantCulture));
        }
        sb.Append(']');
    }

    public static void Strs(StringBuilder sb, IEnumerable<string> xs)
    {
        sb.Append('[');
        bool first = true;
        foreach (string x in xs)
        {
            if (!first) sb.Append(',');
            first = false;
            Json.WriteString(sb, x);
        }
        sb.Append(']');
    }

    public static void Points(StringBuilder sb, IEnumerable<(int X, int Y)> ps)
    {
        sb.Append('[');
        bool first = true;
        foreach (var (x, y) in ps)
        {
            if (!first) sb.Append(',');
            first = false;
            sb.Append('[').Append(x.ToString(CultureInfo.InvariantCulture)).Append(',')
              .Append(y.ToString(CultureInfo.InvariantCulture)).Append(']');
        }
        sb.Append(']');
    }

    public static void Pairs(StringBuilder sb, IEnumerable<(string A, string B)> ps)
    {
        sb.Append('[');
        bool first = true;
        foreach (var (a, b) in ps)
        {
            if (!first) sb.Append(',');
            first = false;
            sb.Append('[');
            Json.WriteString(sb, a);
            sb.Append(',');
            Json.WriteString(sb, b);
            sb.Append(']');
        }
        sb.Append(']');
    }

    public static void Values(StringBuilder sb, IEnumerable<object?> xs)
    {
        sb.Append('[');
        bool first = true;
        foreach (object? x in xs)
        {
            if (!first) sb.Append(',');
            first = false;
            Json.Write(sb, x);
        }
        sb.Append(']');
    }
}

/// <summary>Latest style per target; <c>Clear(style)</c> drops the targets whose style is <c>style</c>.</summary>
internal sealed class Marks<T> where T : notnull
{
    private Dictionary<T, string> _map = new();
    private readonly IComparer<T> _cmp;

    public Marks(IComparer<T>? cmp = null) => _cmp = cmp ?? Comparer<T>.Default;

    public void Add(T key, string style) => _map[key] = style;

    public void Clear(string? style)
    {
        if (style is null) { _map.Clear(); return; }
        var kept = new Dictionary<T, string>();
        foreach (var kv in _map)
            if (kv.Value != style) kept[kv.Key] = kv.Value;
        _map = kept;
    }

    /// <summary>(style, sorted targets), sorted by style name (ordinal).</summary>
    public List<(string Style, List<T> Keys)> Groups()
    {
        var by = new Dictionary<string, List<T>>();
        foreach (var kv in _map)
        {
            if (!by.TryGetValue(kv.Value, out var list)) by[kv.Value] = list = new List<T>();
            list.Add(kv.Key);
        }
        var styles = new List<string>(by.Keys);
        styles.Sort(StringComparer.Ordinal);
        var outp = new List<(string, List<T>)>(styles.Count);
        foreach (var s in styles)
        {
            var ks = by[s];
            ks.Sort(_cmp);
            outp.Add((s, ks));
        }
        return outp;
    }
}

internal sealed class PairComparer : IComparer<(string A, string B)>
{
    public static readonly PairComparer Instance = new();

    public int Compare((string A, string B) x, (string A, string B) y)
    {
        int c = string.CompareOrdinal(x.A, y.A);
        return c != 0 ? c : string.CompareOrdinal(x.B, y.B);
    }
}

internal abstract class Shadow
{
    public virtual bool HasSnapshot => true;

    /// <summary>The snapshot data (one JSON object) for the <c>snapshot</c> message.</summary>
    public abstract void WriteData(StringBuilder sb);

    /// <summary>The sticky decorations as op JSON strings.</summary>
    public virtual void Decorations(bool afterSnapshot, List<string> ops) { }

    /// <summary><c>clear_highlight</c>; true if it changes data (kinds without highlights).</summary>
    public virtual bool ClearHighlight(string? style) => true;

    protected static string ClearOp(string? style) =>
        style is null ? "{\"op\":\"clear_highlight\"}" : new JsonBuilder().Str("op", "clear_highlight").Str("style", style).ToString();

    protected static void HighlightOps<T>(Marks<T> marks, string field, Action<StringBuilder, List<T>> write, List<string> ops)
        where T : notnull
    {
        foreach (var (style, keys) in marks.Groups())
            ops.Add(new JsonBuilder().Str("op", "highlight").With(field, sb => write(sb, keys)).Str("style", style).ToString());
    }
}

internal sealed class TextShadow(string text) : Shadow
{
    public string Text = text;

    public override void WriteData(StringBuilder sb)
    {
        sb.Append("{\"text\":");
        Json.WriteString(sb, Text);
        sb.Append('}');
    }
}

internal sealed class GridShadow : Shadow
{
    public int W, H;
    public string[][] Cells;
    public readonly Marks<(int, int)> Marks = new();
    public readonly Dictionary<(int, int), (string Label, string? Style)> Markers = new();

    public GridShadow(List<string[]> rows)
    {
        H = rows.Count;
        W = 0;
        foreach (var r in rows) W = Math.Max(W, r.Length);
        Cells = new string[H][];
        for (int y = 0; y < H; y++)
        {
            var r = rows[y];
            if (r.Length == W) { Cells[y] = r; continue; }
            var full = new string[W];
            Array.Copy(r, full, r.Length);
            for (int x = r.Length; x < W; x++) full[x] = " ";
            Cells[y] = full;
        }
    }

    public void Set(int x, int y, string v)
    {
        if ((uint)x < (uint)W && (uint)y < (uint)H) Cells[y][x] = v;
    }

    public void Fill(string v)
    {
        foreach (var row in Cells) Array.Fill(row, v);
    }

    public void Resize(int w, int h, string? fill)
    {
        fill ??= " ";
        w = Math.Max(w, 0);
        h = Math.Max(h, 0);
        var cells = new string[h][];
        for (int y = 0; y < h; y++)
        {
            var row = new string[w];
            Array.Fill(row, fill);
            if (y < H) Array.Copy(Cells[y], row, Math.Min(w, W));
            cells[y] = row;
        }
        W = w;
        H = h;
        Cells = cells;
    }

    public override bool ClearHighlight(string? style)
    {
        Marks.Clear(style);
        return false;
    }

    public override void WriteData(StringBuilder sb)
    {
        bool single = true;
        foreach (var row in Cells)
        {
            foreach (var c in row)
                if (c.Length != 1) { single = false; break; }
            if (!single) break;
        }
        if (single)
        {
            sb.Append("{\"rows\":[");
            for (int y = 0; y < H; y++)
            {
                if (y > 0) sb.Append(',');
                Json.WriteString(sb, string.Concat(Cells[y]));
            }
            sb.Append("]}");
        }
        else
        {
            sb.Append("{\"cells\":[");
            for (int y = 0; y < H; y++)
            {
                if (y > 0) sb.Append(',');
                JArr.Strs(sb, Cells[y]);
            }
            sb.Append("]}");
        }
    }

    public override void Decorations(bool afterSnapshot, List<string> ops)
    {
        if (!afterSnapshot)
        {
            ops.Add("{\"op\":\"clear_highlight\"}");
            ops.Add("{\"op\":\"clear_markers\"}");
        }
        HighlightOps(Marks, "cells", (sb, ks) => JArr.Points(sb, ks), ops);
        var keys = new List<(int, int)>(Markers.Keys);
        keys.Sort();
        foreach (var (x, y) in keys)
        {
            var (label, style) = Markers[(x, y)];
            var op = new JsonBuilder().Str("op", "marker").Int("x", x).Int("y", y).Str("label", label);
            if (style is not null) op.Str("style", style);
            ops.Add(op.ToString());
        }
    }
}

internal sealed class ArrayShadow(List<object?> items) : Shadow
{
    public readonly List<object?> Items = items;
    public readonly Dictionary<string, int> Pointers = new();
    public readonly Marks<int> Marks = new();

    public void Set(int i, object? v)
    {
        if ((uint)i < (uint)Items.Count) Items[i] = v;
    }

    public void Pop()
    {
        if (Items.Count > 0) Items.RemoveAt(Items.Count - 1);
    }

    public void Insert(int i, object? v) => Items.Insert(Math.Clamp(i, 0, Items.Count), v);

    public void Remove(int i)
    {
        if ((uint)i < (uint)Items.Count) Items.RemoveAt(i);
    }

    public void Swap(int i, int j)
    {
        if ((uint)i < (uint)Items.Count && (uint)j < (uint)Items.Count)
            (Items[i], Items[j]) = (Items[j], Items[i]);
    }

    public void Pointer(string name, int? i)
    {
        if (i is { } v) Pointers[name] = v;
        else Pointers.Remove(name);
    }

    public override bool ClearHighlight(string? style)
    {
        Marks.Clear(style);
        return false;
    }

    public override void WriteData(StringBuilder sb)
    {
        sb.Append("{\"items\":");
        JArr.Values(sb, Items);
        sb.Append('}');
    }

    public override void Decorations(bool afterSnapshot, List<string> ops)
    {
        if (!afterSnapshot) ops.Add("{\"op\":\"clear_highlight\"}");
        else
        {
            var names = new List<string>(Pointers.Keys);
            names.Sort(StringComparer.Ordinal);
            foreach (var n in names)
                ops.Add(new JsonBuilder().Str("op", "pointer").Str("name", n).Int("i", Pointers[n]).ToString());
        }
        HighlightOps(Marks, "indices", (sb, ks) => JArr.Ints(sb, ks), ops);
    }
}

internal sealed class MapShadow(OrderedDictionary<string, object?> entries) : Shadow
{
    public readonly OrderedDictionary<string, object?> Entries = entries;
    public readonly Marks<string> Marks = new(StringComparer.Ordinal);

    public override bool ClearHighlight(string? style)
    {
        Marks.Clear(style);
        return false;
    }

    public override void WriteData(StringBuilder sb)
    {
        sb.Append("{\"entries\":[");
        bool first = true;
        foreach (var kv in Entries)
        {
            if (!first) sb.Append(',');
            first = false;
            sb.Append('[');
            Json.WriteString(sb, kv.Key);
            sb.Append(',');
            Json.Write(sb, kv.Value);
            sb.Append(']');
        }
        sb.Append("]}");
    }

    public override void Decorations(bool afterSnapshot, List<string> ops)
    {
        if (!afterSnapshot) ops.Add("{\"op\":\"clear_highlight\"}");
        HighlightOps(Marks, "keys", (sb, ks) => JArr.Strs(sb, ks), ops);
    }
}

internal sealed class TreeShadow(OrderedDictionary<string, (string Label, string? Parent)> nodes) : Shadow
{
    public OrderedDictionary<string, (string Label, string? Parent)> Nodes = nodes;
    public readonly Marks<string> Marks = new(StringComparer.Ordinal);

    public void SetLabel(string id, string label)
    {
        if (Nodes.TryGetValue(id, out var n)) Nodes[id] = (label, n.Parent);
    }

    /// <summary>Remove the node and its whole subtree.</summary>
    public void Remove(string id)
    {
        var gone = new HashSet<string> { id };
        while (true)
        {
            int before = gone.Count;
            foreach (var kv in Nodes)
                if (kv.Value.Parent is { } p && gone.Contains(p)) gone.Add(kv.Key);
            if (gone.Count == before) break;
        }
        var kept = new OrderedDictionary<string, (string, string?)>();
        foreach (var kv in Nodes)
            if (!gone.Contains(kv.Key)) kept.Add(kv.Key, kv.Value);
        Nodes = kept;
    }

    public override bool ClearHighlight(string? style)
    {
        Marks.Clear(style);
        return false;
    }

    public override void WriteData(StringBuilder sb)
    {
        sb.Append("{\"nodes\":[");
        bool first = true;
        foreach (var kv in Nodes)
        {
            if (!first) sb.Append(',');
            first = false;
            var n = new JsonBuilder().Str("id", kv.Key).Str("label", kv.Value.Label);
            if (kv.Value.Parent is { } p) n.Str("parent", p);
            sb.Append(n.ToString());
        }
        sb.Append("]}");
    }

    public override void Decorations(bool afterSnapshot, List<string> ops)
    {
        if (!afterSnapshot) ops.Add("{\"op\":\"clear_highlight\"}");
        HighlightOps(Marks, "ids", (sb, ks) => JArr.Strs(sb, ks), ops);
    }
}

internal sealed class GraphShadow : Shadow
{
    internal sealed class Node(string id, string? label, double? x, double? y)
    {
        public readonly string Id = id;
        public string? Label = label;
        public readonly double? X = x, Y = y;

        public string Json()
        {
            var b = new JsonBuilder().Str("id", Id);
            if (Label is not null) b.Str("label", Label);
            if (X is { } x) b.Num("x", x);
            if (Y is { } y) b.Num("y", y);
            return b.ToString();
        }
    }

    internal readonly record struct Edge(string From, string To, string? Label)
    {
        public string Json()
        {
            var b = new JsonBuilder().Str("from", From).Str("to", To);
            if (Label is not null) b.Str("label", Label);
            return b.ToString();
        }
    }

    public readonly OrderedDictionary<string, Node> Nodes = new();
    public List<Edge> Edges = new();
    public readonly Marks<string> NodeMarks = new(StringComparer.Ordinal);
    public readonly Marks<(string, string)> EdgeMarks = new(PairComparer.Instance);

    public void AddNode(Node n) => Nodes[n.Id] = n;

    public void RemoveNode(string id)
    {
        Nodes.Remove(id);
        Edges = Edges.FindAll(e => e.From != id && e.To != id);
    }

    public void RemoveEdge(string from, string to) => Edges = Edges.FindAll(e => !(e.From == from && e.To == to));

    public void SetLabel(string id, string label)
    {
        if (Nodes.TryGetValue(id, out var n)) n.Label = label;
    }

    public override bool ClearHighlight(string? style)
    {
        NodeMarks.Clear(style);
        EdgeMarks.Clear(style);
        return false;
    }

    public override void WriteData(StringBuilder sb)
    {
        sb.Append("{\"nodes\":[");
        bool first = true;
        foreach (var kv in Nodes)
        {
            if (!first) sb.Append(',');
            first = false;
            sb.Append(kv.Value.Json());
        }
        sb.Append("],\"edges\":[");
        for (int i = 0; i < Edges.Count; i++)
        {
            if (i > 0) sb.Append(',');
            sb.Append(Edges[i].Json());
        }
        sb.Append("]}");
    }

    public override void Decorations(bool afterSnapshot, List<string> ops)
    {
        if (!afterSnapshot) ops.Add("{\"op\":\"clear_highlight\"}");
        var by = new SortedDictionary<string, (List<string> N, List<(string, string)> E)>(StringComparer.Ordinal);
        foreach (var (s, ns) in NodeMarks.Groups()) by[s] = (ns, new List<(string, string)>());
        foreach (var (s, es) in EdgeMarks.Groups())
            by[s] = by.TryGetValue(s, out var cur) ? (cur.N, es) : (new List<string>(), es);
        foreach (var kv in by)
        {
            var (ns, es) = kv.Value;
            ops.Add(new JsonBuilder().Str("op", "highlight").With("nodes", sb => JArr.Strs(sb, ns))
                .With("edges", sb => JArr.Pairs(sb, es)).Str("style", kv.Key).ToString());
        }
    }
}

internal sealed class CodeShadow(List<string> lines, int? pc) : Shadow
{
    public readonly List<string> Lines = lines;
    public int? Pc = pc;
    public readonly Dictionary<int, string> Annotations = new();
    public readonly Marks<int> Marks = new();

    public void EditLine(int line, string text)
    {
        if ((uint)line < (uint)Lines.Count) Lines[line] = text;
    }

    public void InsertLine(int line, string text) => Lines.Insert(Math.Clamp(line, 0, Lines.Count), text);

    public void DeleteLine(int line)
    {
        if ((uint)line < (uint)Lines.Count) Lines.RemoveAt(line);
    }

    public void Annotate(int line, string text)
    {
        if (text.Length > 0) Annotations[line] = text;
        else Annotations.Remove(line);
    }

    public override bool ClearHighlight(string? style)
    {
        Marks.Clear(style);
        return false;
    }

    public override void WriteData(StringBuilder sb)
    {
        sb.Append("{\"lines\":");
        JArr.Strs(sb, Lines);
        if (Pc is { } pc) sb.Append(",\"pc\":").Append(pc.ToString(CultureInfo.InvariantCulture));
        sb.Append('}');
    }

    public override void Decorations(bool afterSnapshot, List<string> ops)
    {
        if (!afterSnapshot) ops.Add("{\"op\":\"clear_highlight\"}");
        else
        {
            var lines = new List<int>(Annotations.Keys);
            lines.Sort();
            foreach (int l in lines)
                ops.Add(new JsonBuilder().Str("op", "annotate").Int("line", l).Str("text", Annotations[l]).ToString());
        }
        HighlightOps(Marks, "lines", (sb, ks) => JArr.Ints(sb, ks), ops);
    }
}

internal sealed class MemoryShadow(List<long> cells, long baseAddr) : Shadow
{
    public readonly List<long> Cells = cells;
    public long Base = baseAddr;
    public readonly Dictionary<string, long> Pointers = new();
    public readonly Marks<long> Marks = new();

    public void Set(long addr, long v)
    {
        var c = Cells;
        if (c.Count == 0) Base = addr;
        if (addr < Base)
        {
            c.InsertRange(0, new long[checked((int)(Base - addr))]);
            Base = addr;
        }
        int i = checked((int)(addr - Base));
        if (i >= c.Count) c.AddRange(new long[i + 1 - c.Count]);
        c[i] = v;
    }

    public void Pointer(string name, long? addr)
    {
        if (addr is { } a) Pointers[name] = a;
        else Pointers.Remove(name);
    }

    public override bool ClearHighlight(string? style)
    {
        Marks.Clear(style);
        return false;
    }

    public override void WriteData(StringBuilder sb)
    {
        sb.Append("{\"cells\":");
        JArr.Ints(sb, Cells);
        sb.Append(",\"base\":").Append(Base.ToString(CultureInfo.InvariantCulture)).Append('}');
    }

    public override void Decorations(bool afterSnapshot, List<string> ops)
    {
        if (!afterSnapshot) ops.Add("{\"op\":\"clear_highlight\"}");
        else
        {
            var names = new List<string>(Pointers.Keys);
            names.Sort(StringComparer.Ordinal);
            foreach (var n in names)
                ops.Add(new JsonBuilder().Str("op", "pointer").Str("name", n).Int("addr", Pointers[n]).ToString());
        }
        HighlightOps(Marks, "addrs", (sb, ks) => JArr.Ints(sb, ks), ops);
    }
}

internal sealed class SeriesShadow(Dictionary<string, List<double>> series) : Shadow
{
    public readonly Dictionary<string, List<double>> Series = series;

    public void Push(string name, double v)
    {
        if (!Series.TryGetValue(name, out var list)) Series[name] = list = new List<double>();
        list.Add(v);
    }

    public void Clear(string? name)
    {
        if (name is null) Series.Clear();
        else Series.Remove(name);
    }

    public override void WriteData(StringBuilder sb)
    {
        var names = new List<string>(Series.Keys);
        names.Sort(StringComparer.Ordinal);
        sb.Append("{\"series\":{");
        for (int i = 0; i < names.Count; i++)
        {
            if (i > 0) sb.Append(',');
            Json.WriteString(sb, names[i]);
            sb.Append(":[");
            var xs = Series[names[i]];
            for (int j = 0; j < xs.Count; j++)
            {
                if (j > 0) sb.Append(',');
                Json.Write(sb, xs[j]);
            }
            sb.Append(']');
        }
        sb.Append("}}");
    }
}

/// <summary>Opaque: the last snapshot plus the ops queued since the last frame (verbosity 2).</summary>
internal sealed class CustomShadow(object? data, bool hasData) : Shadow
{
    public readonly object? Value = data;
    private readonly bool _hasData = hasData;
    public List<string> Pending = new();

    public override bool HasSnapshot => _hasData;

    public override bool ClearHighlight(string? style) => false;

    public override void WriteData(StringBuilder sb) => Json.Write(sb, Value);
}
