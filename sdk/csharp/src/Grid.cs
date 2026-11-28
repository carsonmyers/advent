using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text;

namespace Adv;

/// <summary>
/// A rectangular grid of cells (sdk/spec/KIT.md section 2), stored row-major. Coordinates are
/// <c>(x, y)</c> = (column, row). <c>g[x, y]</c> / <c>g[p]</c> read and write (and throw outside the
/// grid); <see cref="Get(int, int, T)"/> and <see cref="TryGet(Point, out T)"/> never throw.
/// <para>
/// After <see cref="Show"/> every <see cref="Set(int, int, T)"/> / <see cref="Fill"/> (and indexer
/// write) also updates the view: one <c>set</c> op per write at verbosity 3, one snapshot per
/// changed frame at verbosity 2. Writing to <see cref="Cells"/> directly bypasses that.
/// </para>
/// </summary>
public sealed class Grid<T>
{
    private T[] _cells;
    private GridView? _view;

    public int Width { get; private set; }
    public int Height { get; private set; }

    /// <summary>The cells, row-major (<c>Cells[y * Width + x]</c>); not a copy.</summary>
    public T[] Cells => _cells;

    /// <summary>A <paramref name="width"/> × <paramref name="height"/> grid filled with <paramref name="fill"/>.</summary>
    public Grid(int width, int height, T fill)
    {
        ArgumentOutOfRangeException.ThrowIfNegative(width);
        ArgumentOutOfRangeException.ThrowIfNegative(height);
        Width = width;
        Height = height;
        _cells = new T[width * height];
        if (fill is not null && !EqualityComparer<T>.Default.Equals(fill, default!)) Array.Fill(_cells, fill);
    }

    /// <summary>Wrap a row-major array of <paramref name="width"/> × <paramref name="height"/> cells (not copied).</summary>
    public Grid(int width, int height, T[] cells)
    {
        if (cells.Length != width * height) throw new ArgumentException($"{cells.Length} cells for a {width}x{height} grid");
        Width = width;
        Height = height;
        _cells = cells;
    }

    /// <summary>A grid from a <c>[y, x]</c> array (copied).</summary>
    public Grid(T[,] cells) : this(cells.GetLength(1), cells.GetLength(0), new T[cells.Length])
    {
        for (int y = 0; y < Height; y++)
            for (int x = 0; x < Width; x++)
                _cells[y * Width + x] = cells[y, x];
    }

    /// <summary><c>new Grid&lt;T&gt;(width, height, fill)</c>.</summary>
    public static Grid<T> New(int width, int height, T fill) => new(width, height, fill);

    /// <summary>From rows of cells; rows shorter than the longest are padded with <paramref name="pad"/>.</summary>
    public static Grid<T> FromRows(IEnumerable<IEnumerable<T>> rows, T pad)
    {
        var list = new List<List<T>>();
        int w = 0;
        foreach (var r in rows)
        {
            var row = new List<T>(r);
            w = Math.Max(w, row.Count);
            list.Add(row);
        }
        var cells = new T[w * list.Count];
        for (int y = 0; y < list.Count; y++)
            for (int x = 0; x < w; x++)
                cells[y * w + x] = x < list[y].Count ? list[y][x] : pad;
        return new Grid<T>(w, list.Count, cells);
    }

    /// <summary>A copy (not linked to any view).</summary>
    public Grid<T> Copy() => new(Width, Height, (T[])_cells.Clone());

    // ------------------------------------------------------------------ access

    public bool InBounds(int x, int y) => (uint)x < (uint)Width && (uint)y < (uint)Height;
    public bool InBounds(Point p) => InBounds(p.X, p.Y);

    /// <summary>The cell at <c>(x, y)</c>; throws <see cref="IndexOutOfRangeException"/> outside the grid. Writes update a shown view.</summary>
    public T this[int x, int y]
    {
        get => InBounds(x, y) ? _cells[y * Width + x] : throw Outside(x, y);
        set => Set(x, y, value);
    }

    public T this[Point p]
    {
        get => this[p.X, p.Y];
        set => Set(p.X, p.Y, value);
    }

    /// <summary>The cell at <c>(x, y)</c>, or <paramref name="fallback"/> (default: <c>default(T)</c>) outside the grid.</summary>
    public T Get(int x, int y, T fallback = default!) => InBounds(x, y) ? _cells[y * Width + x] : fallback;

    public T Get(Point p, T fallback = default!) => Get(p.X, p.Y, fallback);

    /// <summary>True and the cell when <c>(x, y)</c> is inside the grid.</summary>
    public bool TryGet(int x, int y, out T value)
    {
        if (InBounds(x, y))
        {
            value = _cells[y * Width + x];
            return true;
        }
        value = default!;
        return false;
    }

    public bool TryGet(Point p, out T value) => TryGet(p.X, p.Y, out value);

    /// <summary>The cell with both coordinates taken modulo the size (negatives wrap).</summary>
    public T GetWrap(int x, int y)
    {
        int xx = ((x % Width) + Width) % Width, yy = ((y % Height) + Height) % Height;
        return _cells[yy * Width + xx];
    }

    public T GetWrap(Point p) => GetWrap(p.X, p.Y);

    /// <summary>Set a cell (throws outside the grid) and patch the shown view, if any.</summary>
    public void Set(int x, int y, T v)
    {
        if (!InBounds(x, y)) throw Outside(x, y);
        _cells[y * Width + x] = v;
        _view?.Set(x, y, CellString(v));
    }

    public void Set(Point p, T v) => Set(p.X, p.Y, v);

    /// <summary>Set every cell to <paramref name="v"/>.</summary>
    public void Fill(T v)
    {
        Array.Fill(_cells, v);
        _view?.Fill(CellString(v));
    }

    private IndexOutOfRangeException Outside(int x, int y) =>
        new(string.Create(CultureInfo.InvariantCulture, $"({x}, {y}) is outside the {Width}x{Height} grid"));

    // ------------------------------------------------------------------ queries

    /// <summary>The first position holding <paramref name="v"/> in row-major order, or null.</summary>
    public Point? Find(T v)
    {
        int i = Array.IndexOf(_cells, v);
        return i < 0 ? null : new Point(i % Width, i / Width);
    }

    /// <summary>The first position whose cell satisfies <paramref name="pred"/>, or null.</summary>
    public Point? Find(Func<T, bool> pred)
    {
        for (int i = 0; i < _cells.Length; i++)
            if (pred(_cells[i])) return new Point(i % Width, i / Width);
        return null;
    }

    /// <summary>Every position holding <paramref name="v"/>, row-major.</summary>
    public List<Point> FindAll(T v)
    {
        var eq = EqualityComparer<T>.Default;
        var r = new List<Point>();
        for (int i = 0; i < _cells.Length; i++)
            if (eq.Equals(_cells[i], v)) r.Add(new Point(i % Width, i / Width));
        return r;
    }

    public List<Point> FindAll(Func<T, bool> pred)
    {
        var r = new List<Point>();
        for (int i = 0; i < _cells.Length; i++)
            if (pred(_cells[i])) r.Add(new Point(i % Width, i / Width));
        return r;
    }

    /// <summary>The number of cells equal to <paramref name="v"/>.</summary>
    public int Count(T v)
    {
        var eq = EqualityComparer<T>.Default;
        int n = 0;
        foreach (var c in _cells) if (eq.Equals(c, v)) n++;
        return n;
    }

    public int Count(Func<T, bool> pred)
    {
        int n = 0;
        foreach (var c in _cells) if (pred(c)) n++;
        return n;
    }

    /// <summary>In-bounds neighbors in the order N, E, S, W.</summary>
    public List<Point> Neighbors4(int x, int y)
    {
        var r = new List<Point>(4);
        if (y > 0) r.Add(new(x, y - 1));
        if (x + 1 < Width) r.Add(new(x + 1, y));
        if (y + 1 < Height) r.Add(new(x, y + 1));
        if (x > 0) r.Add(new(x - 1, y));
        return r;
    }

    public List<Point> Neighbors4(Point p) => Neighbors4(p.X, p.Y);

    /// <summary>In-bounds neighbors in the order N, NE, E, SE, S, SW, W, NW.</summary>
    public List<Point> Neighbors8(int x, int y)
    {
        var r = new List<Point>(8);
        foreach (var d in Kit.Dirs8)
            if (InBounds(x + d.X, y + d.Y)) r.Add(new(x + d.X, y + d.Y));
        return r;
    }

    public List<Point> Neighbors8(Point p) => Neighbors8(p.X, p.Y);

    /// <summary>Every position, row-major.</summary>
    public List<Point> Positions()
    {
        var r = new List<Point>(_cells.Length);
        for (int y = 0; y < Height; y++)
            for (int x = 0; x < Width; x++)
                r.Add(new(x, y));
        return r;
    }

    /// <summary><c>(position, value)</c> for every cell, row-major.</summary>
    public IEnumerable<(Point Pos, T Value)> Items()
    {
        for (int i = 0; i < _cells.Length; i++)
            yield return (new Point(i % Width, i / Width), _cells[i]);
    }

    /// <summary>Row <paramref name="y"/> (a copy).</summary>
    public T[] Row(int y) => _cells.AsSpan(y * Width, Width).ToArray();

    /// <summary>Column <paramref name="x"/> (a copy).</summary>
    public T[] Col(int x)
    {
        var r = new T[Height];
        for (int y = 0; y < Height; y++) r[y] = _cells[y * Width + x];
        return r;
    }

    /// <summary>The rows, top to bottom (copies).</summary>
    public T[][] Rows()
    {
        var r = new T[Height][];
        for (int y = 0; y < Height; y++) r[y] = Row(y);
        return r;
    }

    /// <summary>The columns, left to right (copies).</summary>
    public T[][] Cols()
    {
        var r = new T[Width][];
        for (int x = 0; x < Width; x++) r[x] = Col(x);
        return r;
    }

    // ------------------------------------------------------------------ transforms (new grids)

    /// <summary>A new grid of <c>f(cell)</c>.</summary>
    public Grid<U> Map<U>(Func<T, U> f)
    {
        var c = new U[_cells.Length];
        for (int i = 0; i < c.Length; i++) c[i] = f(_cells[i]);
        return new Grid<U>(Width, Height, c);
    }

    /// <summary>A new grid of <c>f(position, cell)</c>.</summary>
    public Grid<U> Map<U>(Func<Point, T, U> f)
    {
        var c = new U[_cells.Length];
        for (int i = 0; i < c.Length; i++) c[i] = f(new Point(i % Width, i / Width), _cells[i]);
        return new Grid<U>(Width, Height, c);
    }

    private Grid<T> Remap(int w, int h, Func<int, int, int> src)
    {
        var c = new T[w * h];
        for (int y = 0; y < h; y++)
            for (int x = 0; x < w; x++)
                c[y * w + x] = _cells[src(x, y)];
        return new Grid<T>(w, h, c);
    }

    /// <summary>Rows become columns: <c>t[x, y] == g[y, x]</c>.</summary>
    public Grid<T> Transpose() => Remap(Height, Width, (x, y) => x * Width + y);

    /// <summary>Rotated a quarter turn clockwise.</summary>
    public Grid<T> RotateCw() => Remap(Height, Width, (x, y) => (Height - 1 - x) * Width + y);

    /// <summary>Rotated a quarter turn counterclockwise.</summary>
    public Grid<T> RotateCcw() => Remap(Height, Width, (x, y) => x * Width + (Width - 1 - y));

    /// <summary>Mirrored left to right.</summary>
    public Grid<T> FlipH() => Remap(Width, Height, (x, y) => y * Width + (Width - 1 - x));

    /// <summary>Mirrored top to bottom.</summary>
    public Grid<T> FlipV() => Remap(Width, Height, (x, y) => (Height - 1 - y) * Width + x);

    // ------------------------------------------------------------------ display

    internal static string CellString(T v) => v switch
    {
        string s => s,
        char c => c.ToString(),
        _ => Convert.ToString(v, CultureInfo.InvariantCulture) ?? "",
    };

    /// <summary>Rows joined with <c>\n</c>, each row's cells concatenated as strings.</summary>
    public override string ToString()
    {
        var sb = new StringBuilder(_cells.Length + Height);
        for (int y = 0; y < Height; y++)
        {
            if (y > 0) sb.Append('\n');
            for (int x = 0; x < Width; x++)
            {
                var v = _cells[y * Width + x];
                if (v is char c) sb.Append(c);
                else sb.Append(CellString(v));
            }
        }
        return sb.ToString();
    }

    // ------------------------------------------------------------------ instrumentation

    /// <summary>
    /// Declare a <c>grid</c> view <paramref name="id"/> showing this grid and link it, so later
    /// writes patch it (KIT.md section 4). Below verbosity 2 this does nothing and returns the inert
    /// handle. Returns the view handle (<c>Highlight</c>, <c>Marker</c>, <c>Palette</c>, ...).
    /// </summary>
    public GridView Show(Ctx ctx, string id = "grid", string? title = null)
    {
        if (!ctx.Viz) return GridView.Off;
        GridView view;
        if (typeof(T) == typeof(char))
        {
            var rows = new string[Height];
            var chars = (char[])(object)_cells;
            for (int y = 0; y < Height; y++) rows[y] = new string(chars, y * Width, Width);
            view = ctx.Grid(id, rows, title);
        }
        else
        {
            var rows = new string[Height][];
            for (int y = 0; y < Height; y++)
            {
                rows[y] = new string[Width];
                for (int x = 0; x < Width; x++) rows[y][x] = CellString(_cells[y * Width + x]);
            }
            view = ctx.Grid(id, rows, title);
        }
        if (view.Enabled) _view = view;
        return view;
    }

    /// <summary>The linked view handle (from <see cref="Show"/>), or null.</summary>
    public GridView? View => _view;

    /// <summary>Stop patching the shown view.</summary>
    public void Unlink() => _view = null;
}

public static partial class Kit
{
    /// <summary>A char grid of <see cref="Lines"/>; rows shorter than the longest are padded with <c>' '</c>.</summary>
    public static Grid<char> Grid(string text) => ParseGrid(text, c => c, ' ');

    /// <summary>A grid of digit values; non-digits (and padding) become -1.</summary>
    public static Grid<int> DigitGrid(string text) => ParseGrid(text, c => c is >= '0' and <= '9' ? c - '0' : -1, ' ');

    /// <summary>A grid of <c>f(char)</c> over <see cref="Lines"/>; short rows are padded with <paramref name="pad"/> (mapped too).</summary>
    public static Grid<T> ParseGrid<T>(string text, Func<char, T> f, char pad = ' ')
    {
        var ls = Lines(text);
        int w = 0;
        foreach (var l in ls) w = Math.Max(w, l.Length);
        var cells = new T[w * ls.Length];
        T padV = f(pad);
        for (int y = 0; y < ls.Length; y++)
        {
            var l = ls[y];
            for (int x = 0; x < w; x++) cells[y * w + x] = x < l.Length ? f(l[x]) : padV;
        }
        return new Grid<T>(w, ls.Length, cells);
    }

    /// <summary><c>new Grid&lt;T&gt;(width, height, fill)</c> with type inference.</summary>
    public static Grid<T> NewGrid<T>(int width, int height, T fill) => new(width, height, fill);
}
