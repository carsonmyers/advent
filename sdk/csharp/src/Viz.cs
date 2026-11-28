using System;
using System.Collections.Generic;
using System.Runtime.CompilerServices;

namespace Adv;

/// <summary>
/// Where a search draws itself (sdk/spec/KIT.md section 4): grid view <c>viewId</c> (usually from
/// <c>grid.Show(ctx, id)</c>) plus how often to end a frame (every <c>every</c> BFS layers or
/// priority-queue pops). Pass it as <c>viz: new Viz(ctx, "map")</c> to <see cref="Kit.Bfs{T}(T, Func{T, IEnumerable{T}}, Func{T, bool}?, Viz?)"/>,
/// <c>Dijkstra</c>, <c>AStar</c> and <c>FloodFill</c>: they highlight <c>frontier</c>, <c>visited</c>
/// and finally <c>path</c>.
/// <para>
/// Below verbosity 2, or when there is no grid view <c>viewId</c> (a warning is logged then), the
/// Viz is disabled and the search pays one null check per step.
/// </para>
/// </summary>
public sealed class Viz
{
    private readonly Ctx? _ctx;
    private readonly GridView? _view;
    private long _ticks;

    /// <summary>Frames are ended every <see cref="Every"/> steps (≥ 1).</summary>
    public int Every { get; }

    /// <summary>Maps a search node to its grid position (null: don't draw it). Default <see cref="DefaultPos"/>.</summary>
    public Func<object?, Point?> Pos { get; }

    public Viz(Ctx ctx, string viewId = "grid", int every = 1, Func<object?, Point?>? pos = null)
    {
        Every = Math.Max(1, every);
        Pos = pos ?? DefaultPos;
        if (ctx is null || !ctx.Viz) return;
        _ctx = ctx;
        if (ctx.FindView(viewId) is GridView g) _view = g;
        else ctx.Warn($"viz: no grid view \"{viewId}\"; call grid.Show(ctx, \"{viewId}\") first");
    }

    /// <summary>True when the search will draw (verbosity ≥ 2 and the grid view exists).</summary>
    public bool Enabled => _view is not null;

    /// <summary>The grid view drawn on, or null.</summary>
    public GridView? View => _view;

    internal static Viz? Active(Viz? v) => v is { _view: not null } ? v : null;

    /// <summary>
    /// The grid position of a search node: a <see cref="Point"/>, an <c>(int, int)</c> tuple, an
    /// <see cref="IPositioned"/>, or a tuple whose first item is one of those (e.g. <c>(Point, Dir)</c>
    /// states). Null otherwise (the node is not drawn).
    /// </summary>
    public static Point? DefaultPos(object? node) => node switch
    {
        Point p => p,
        ValueTuple<int, int> t => new Point(t.Item1, t.Item2),
        IPositioned ip => ip.Pos,
        ITuple { Length: > 0 } t => t[0] switch
        {
            Point p => p,
            ValueTuple<int, int> u => new Point(u.Item1, u.Item2),
            IPositioned ip => ip.Pos,
            _ => null,
        },
        _ => null,
    };

    internal void Highlight<T>(IEnumerable<T> nodes, string style)
    {
        var pts = new List<(int X, int Y)>();
        foreach (var n in nodes)
            if (Pos(n) is Point p) pts.Add((p.X, p.Y));
        if (pts.Count > 0) _view!.Highlight(pts, style);
    }

    internal void HighlightOne<T>(T node, string style)
    {
        if (Pos(node) is Point p) _view!.Highlight([(p.X, p.Y)], style);
    }

    internal void Clear(string style) => _view!.ClearHighlight(style);

    /// <summary>Count a step; end a frame every <see cref="Every"/> steps.</summary>
    internal void Tick(Func<string> label)
    {
        if (++_ticks % Every == 0) _ctx!.Frame(label);
    }

    /// <summary>The final frame: clear the frontier and mark <paramref name="path"/> (if any).</summary>
    internal void Finish<T>(List<T>? path)
    {
        Clear(Style.Frontier);
        if (path is { Count: > 0 })
        {
            Highlight(path, Style.Path);
            _ctx!.Frame("path");
        }
        else _ctx!.Frame("done");
    }
}
