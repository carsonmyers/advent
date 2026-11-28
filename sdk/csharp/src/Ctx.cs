using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.IO;

namespace Adv;

/// <summary>
/// Per-run context: logging, progress, watched values, frames, layout and view constructors.
/// Everything is gated on the verbosity: views and frames at &gt;= 2 (ndjson only), every patch at &gt;= 3,
/// <c>Log</c>/<c>Progress</c>/<c>Value</c> at &gt;= 1. Below the level each call returns after
/// one check, so solutions can call them unconditionally. Not thread-safe: call it from the
/// thread that runs the part.
/// </summary>
public sealed class Ctx
{
    public Invocation Invocation { get; }
    public Emitter Emitter { get; }
    public int Verbosity { get; }
    public int Part { get; }
    public bool IsSample { get; }

    /// <summary>
    /// True when logs are written (verbosity &gt;= 1). Check it before building an expensive
    /// message: <c>if (ctx.LogsOn) ctx.Log(Describe(state));</c>.
    /// </summary>
    public bool LogsOn { get; }

    /// <summary>
    /// True when views and frames are emitted (ndjson and verbosity &gt;= 2). Below that the view
    /// constructors return inert handles; check it before building expensive view data.
    /// </summary>
    public bool Viz { get; }

    /// <summary>True when every patch is emitted (ndjson and verbosity &gt;= 3).</summary>
    public bool VizPatches { get; }

    public Ctx(Invocation invocation, Emitter emitter)
    {
        Invocation = invocation;
        Emitter = emitter;
        Verbosity = invocation.Verbosity;
        Part = invocation.Part;
        IsSample = invocation.IsSample;
        LogsOn = emitter.LogsOn;
        Viz = emitter.ViewsOn;
        VizPatches = emitter.PatchesOn;
    }

    /// <summary>A Ctx writing ndjson to <paramref name="output"/> (tests).</summary>
    public static Ctx ToStream(TextWriter output, int verbosity = 3, TextWriter? error = null)
    {
        var inv = new Invocation { Verbosity = verbosity, Format = "ndjson" };
        return new Ctx(inv, new Emitter(verbosity, true, output, error ?? TextWriter.Null));
    }

    /// <summary>A Ctx that emits nothing (call code that wants a ctx outside a run).</summary>
    public static Ctx Silent() => new(new Invocation(), new Emitter(0, false, TextWriter.Null, TextWriter.Null));

    private static string Str(object? o) => o as string ?? Convert.ToString(o, CultureInfo.InvariantCulture) ?? "";

    // ------------------------------------------------------------------ logs

    /// <summary>Log at <paramref name="level"/>. Non-strings are formatted with the invariant culture.</summary>
    public void Log(LogLevel level, object? msg)
    {
        if (LogsOn) Emitter.Log(level, Str(msg));
    }

    /// <summary>Log at info level.</summary>
    public void Log(object? msg)
    {
        if (LogsOn) Emitter.Log(LogLevel.Info, Str(msg));
    }

    public void Trace(object? msg) => Log(LogLevel.Trace, msg);
    public void Debug(object? msg) => Log(LogLevel.Debug, msg);
    public void Info(object? msg) => Log(LogLevel.Info, msg);
    public void Warn(object? msg) => Log(LogLevel.Warn, msg);
    public void Error(object? msg) => Log(LogLevel.Error, msg);

    /// <summary>A progress bar (throttled to one message per 20 ms; <c>done &gt;= total</c> always goes out).</summary>
    public void Progress(long done, long? total = null, string? label = null)
    {
        if (LogsOn) Emitter.Progress(done, total, label);
    }

    /// <summary>A named watched value: any value <see cref="Json"/> can encode.</summary>
    public void Value(string name, object? value)
    {
        if (LogsOn) Emitter.Value(name, value);
    }

    /// <summary>Flush buffered output now.</summary>
    public void Flush() => Emitter.Flush();

    /// <summary>Write a raw protocol message (ndjson only, no gating), e.g. a dictionary with a <c>$adv</c> key.</summary>
    public void Send(object message) => Emitter.Send(message);

    // ------------------------------------------------------------------ frames and layout

    /// <summary>
    /// End a timeline step. At verbosity 2 the views changed since the last frame are sent first
    /// (one snapshot each); at 3 every op has already been sent.
    /// </summary>
    public void Frame(string? label = null)
    {
        if (Viz) Emitter.Frame(label);
    }

    /// <summary>End a timeline step with a label that is only built at verbosity &gt;= 2.</summary>
    public void Frame(Func<string> label)
    {
        if (Viz) Emitter.Frame(label());
    }

    /// <summary>
    /// Arrange views: a view id, a view handle, or a <see cref="LayoutNode"/>
    /// (<c>ctx.Layout(Layout.Row("map", "regs"))</c>).
    /// </summary>
    public void Layout(object root)
    {
        if (Viz) Emitter.Layout(Adv.Layout.Node(root));
    }

    // ------------------------------------------------------------------ views

    private Slot? Declare(string id, string kind, Shadow shadow, string? title)
    {
        var s = Emitter.Declare(id, kind, shadow);
        if (s is not null) s.Title = title;
        return s;
    }

    /// <summary>A <c>grid</c> view from one string per row (one character per cell).</summary>
    public GridView Grid(string id, IEnumerable<string> rows, string? title = null) =>
        Viz ? new GridView(Emitter, Declare(id, "grid", new GridShadow(GridRows.FromRows(rows)), title)) : GridView.Off;

    /// <summary>A <c>grid</c> view from a string with newlines.</summary>
    public GridView Grid(string id, string text, string? title = null) =>
        Viz ? new GridView(Emitter, Declare(id, "grid", new GridShadow(GridRows.FromText(text)), title)) : GridView.Off;

    /// <summary>A <c>grid</c> view from rows of cells (<c>char[][]</c>, <c>List&lt;int[]&gt;</c>, ...), formatted with the invariant culture.</summary>
    public GridView Grid<T>(string id, IEnumerable<IEnumerable<T>> cells, string? title = null) =>
        Viz ? new GridView(Emitter, Declare(id, "grid", new GridShadow(GridRows.FromCells(cells)), title)) : GridView.Off;

    /// <summary>A <c>grid</c> view from a <c>[y, x]</c> array.</summary>
    public GridView Grid<T>(string id, T[,] cells, string? title = null) =>
        Viz ? new GridView(Emitter, Declare(id, "grid", new GridShadow(GridRows.FromArray(cells)), title)) : GridView.Off;

    /// <summary>An empty <c>grid</c> view of <paramref name="width"/> × <paramref name="height"/> cells of <paramref name="fill"/>.</summary>
    public GridView Grid(string id, int width, int height, string fill = ".", string? title = null)
    {
        if (!Viz) return GridView.Off;
        var rows = new List<string[]>(height);
        for (int y = 0; y < height; y++)
        {
            var r = new string[Math.Max(width, 0)];
            System.Array.Fill(r, fill);
            rows.Add(r);
        }
        return new GridView(Emitter, Declare(id, "grid", new GridShadow(rows), title));
    }

    /// <summary>An empty <c>array</c> view.</summary>
    public ArrayView Array(string id, string? title = null) =>
        Viz ? new ArrayView(Emitter, Declare(id, "array", new ArrayShadow(new List<object?>()), title)) : ArrayView.Off;

    /// <summary>An <c>array</c> view of <paramref name="items"/> (any JSON-able values).</summary>
    public ArrayView Array<T>(string id, IEnumerable<T> items, string? title = null) =>
        Viz ? new ArrayView(Emitter, Declare(id, "array", new ArrayShadow(ArrayView.Items(items)), title)) : ArrayView.Off;

    /// <summary>An empty <c>map</c> view (key/value pairs; good for registers).</summary>
    public MapView Map(string id, string? title = null) =>
        Viz ? new MapView(Emitter, Declare(id, "map", new MapShadow(new OrderedDictionary<string, object?>()), title)) : MapView.Off;

    /// <summary>A <c>map</c> view of <paramref name="entries"/> (a dictionary, say; keys are stringified).</summary>
    public MapView Map<TKey, TValue>(string id, IEnumerable<KeyValuePair<TKey, TValue>> entries, string? title = null) =>
        Viz ? new MapView(Emitter, Declare(id, "map", new MapShadow(MapView.Entries(entries)), title)) : MapView.Off;

    /// <summary>An empty <c>tree</c> view.</summary>
    public TreeView Tree(string id, string? title = null) =>
        Viz ? new TreeView(Emitter, Declare(id, "tree", new TreeShadow(TreeView.Nodes(null)), title)) : TreeView.Off;

    /// <summary>A <c>tree</c> view of <c>(id, label, parent)</c> nodes (parent null for a root).</summary>
    public TreeView Tree(string id, IEnumerable<(string Id, string Label, string? Parent)> nodes, string? title = null) =>
        Viz ? new TreeView(Emitter, Declare(id, "tree", new TreeShadow(TreeView.Nodes(nodes)), title)) : TreeView.Off;

    /// <summary>An empty <c>graph</c> view (add nodes and edges, or call <see cref="GraphView.Snapshot"/>).</summary>
    public GraphView Graph(string id, string? title = null) =>
        Viz ? new GraphView(Emitter, Declare(id, "graph", new GraphShadow(), title)) : GraphView.Off;

    /// <summary>A <c>code</c> view: a listing and the current line.</summary>
    public CodeView Code(string id, IEnumerable<string> lines, int? pc = null, string? title = null) =>
        Viz ? new CodeView(Emitter, Declare(id, "code", new CodeShadow(new List<string>(lines), pc), title)) : CodeView.Off;

    /// <summary>A <c>memory</c> view of integer cells starting at <paramref name="baseAddr"/>.</summary>
    public MemoryView Memory(string id, IEnumerable<long> cells, long baseAddr = 0, string? title = null) =>
        Viz ? new MemoryView(Emitter, Declare(id, "memory", new MemoryShadow(new List<long>(cells), baseAddr), title)) : MemoryView.Off;

    /// <summary>A <c>memory</c> view of integer cells starting at <paramref name="baseAddr"/>.</summary>
    public MemoryView Memory(string id, IEnumerable<int> cells, long baseAddr = 0, string? title = null) =>
        Viz ? new MemoryView(Emitter, Declare(id, "memory", new MemoryShadow(MemoryView.Longs(cells), baseAddr), title)) : MemoryView.Off;

    /// <summary>An empty <c>memory</c> view (it grows with <see cref="MemoryView.Set"/>).</summary>
    public MemoryView Memory(string id, string? title = null) =>
        Viz ? new MemoryView(Emitter, Declare(id, "memory", new MemoryShadow(new List<long>(), 0), title)) : MemoryView.Off;

    /// <summary>A <c>series</c> view: named numeric series plotted against their index.</summary>
    public SeriesView Series(string id, string? title = null) =>
        Viz ? new SeriesView(Emitter, Declare(id, "series", new SeriesShadow(new Dictionary<string, List<double>>()), title)) : SeriesView.Off;

    /// <summary>A <c>text</c> view.</summary>
    public TextView Text(string id, string text = "", string? title = null) =>
        Viz ? new TextView(Emitter, Declare(id, "text", new TextShadow(text), title)) : TextView.Off;

    /// <summary>
    /// A custom-kind view (see <c>adv-viz-custom</c>). <paramref name="data"/>, if not null, is the
    /// first snapshot; <paramref name="props"/> is a dictionary of view props.
    /// </summary>
    public CustomView Custom(string kind, string id, IDictionary? props = null, object? data = null, string? title = null)
    {
        if (!Viz) return CustomView.Off;
        var s = Declare(id, kind, new CustomShadow(data, data is not null), title);
        if (s is not null && props is not null)
        {
            s.Props = new OrderedDictionary<string, object?>();
            foreach (DictionaryEntry kv in props) s.Props[Str(kv.Key)] = kv.Value;
        }
        return new CustomView(Emitter, s);
    }

    /// <summary>The handle of the declared view <paramref name="id"/>, or null.</summary>
    public View? FindView(string id)
    {
        if (Emitter.FindSlot(id) is not { } s) return null;
        return s.Kind switch
        {
            "grid" => new GridView(Emitter, s),
            "array" => new ArrayView(Emitter, s),
            "map" => new MapView(Emitter, s),
            "tree" => new TreeView(Emitter, s),
            "graph" => new GraphView(Emitter, s),
            "code" => new CodeView(Emitter, s),
            "memory" => new MemoryView(Emitter, s),
            "series" => new SeriesView(Emitter, s),
            "text" => new TextView(Emitter, s),
            _ => new CustomView(Emitter, s),
        };
    }
}
