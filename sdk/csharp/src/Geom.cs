using System;
using System.Collections.Generic;
using System.Globalization;

namespace Adv;

// Geometry (sdk/spec/KIT.md section 2): Point, Dir, Manhattan.

/// <summary>
/// An <c>(X, Y)</c> point: X = column, Y = row (growing downward). Vector arithmetic (<c>+</c>,
/// <c>-</c>, <c>* k</c>), row-major ordering (by Y, then X), and implicit conversions to and from
/// the <c>(int X, int Y)</c> tuples the view API uses. Encodes to JSON as <c>[x, y]</c>.
/// </summary>
public readonly record struct Point(int X, int Y) : IComparable<Point>, IComparable, IJsonValue
{
    public static readonly Point Zero = new(0, 0);

    public static implicit operator Point((int X, int Y) t) => new(t.X, t.Y);
    public static implicit operator (int X, int Y)(Point p) => (p.X, p.Y);

    public static Point operator +(Point a, Point b) => new(a.X + b.X, a.Y + b.Y);
    public static Point operator -(Point a, Point b) => new(a.X - b.X, a.Y - b.Y);
    public static Point operator -(Point a) => new(-a.X, -a.Y);
    public static Point operator *(Point a, int k) => new(a.X * k, a.Y * k);
    public static Point operator *(int k, Point a) => new(a.X * k, a.Y * k);
    public static Point operator +(Point a, Dir d) => a + d.Delta;

    public static bool operator <(Point a, Point b) => a.CompareTo(b) < 0;
    public static bool operator >(Point a, Point b) => a.CompareTo(b) > 0;
    public static bool operator <=(Point a, Point b) => a.CompareTo(b) <= 0;
    public static bool operator >=(Point a, Point b) => a.CompareTo(b) >= 0;

    /// <summary>Row-major: by Y, then X.</summary>
    public int CompareTo(Point o) => Y != o.Y ? Y.CompareTo(o.Y) : X.CompareTo(o.X);

    int IComparable.CompareTo(object? o) => o is Point p ? CompareTo(p) : throw new ArgumentException("not a Point");

    /// <summary><c>|dx| + |dy|</c>.</summary>
    public int Manhattan(Point o) => Math.Abs(X - o.X) + Math.Abs(Y - o.Y);

    /// <summary>The distance to the origin, <c>|x| + |y|</c>.</summary>
    public int Manhattan() => Math.Abs(X) + Math.Abs(Y);

    /// <summary>The four neighbors in the order N, E, S, W.</summary>
    public Point[] Neighbors4() => [new(X, Y - 1), new(X + 1, Y), new(X, Y + 1), new(X - 1, Y)];

    /// <summary>The eight neighbors in the order N, NE, E, SE, S, SW, W, NW.</summary>
    public Point[] Neighbors8()
    {
        var r = new Point[8];
        for (int i = 0; i < 8; i++) r[i] = this + Kit.Dirs8[i];
        return r;
    }

    /// <summary>Move <paramref name="n"/> steps in direction <paramref name="d"/>.</summary>
    public Point Step(Dir d, int n = 1) => new(X + d.Dx * n, Y + d.Dy * n);

    /// <summary>Move <paramref name="n"/> steps along the delta <paramref name="delta"/>.</summary>
    public Point Step(Point delta, int n = 1) => new(X + delta.X * n, Y + delta.Y * n);

    public override string ToString() =>
        string.Create(CultureInfo.InvariantCulture, $"({X}, {Y})");

    object? IJsonValue.ToJson() => new[] { X, Y };
}

/// <summary>A search node that has a grid position (used by search instrumentation, <see cref="Viz"/>).</summary>
public interface IPositioned
{
    Point Pos { get; }
}

/// <summary>
/// One of the four directions <see cref="N"/>, <see cref="E"/>, <see cref="S"/>, <see cref="W"/>
/// (clockwise, <see cref="Index"/> 0..3). A struct rather than an enum so the methods live on the
/// value: <c>Dir.N.TurnRight()</c>, <c>p + d</c>, <c>Dir.FromChar('^')</c>.
/// </summary>
public readonly struct Dir : IEquatable<Dir>, IComparable<Dir>, IJsonValue
{
    private static readonly (int, int)[] Deltas = [(0, -1), (1, 0), (0, 1), (-1, 0)];

    public static readonly Dir N = new(0);
    public static readonly Dir E = new(1);
    public static readonly Dir S = new(2);
    public static readonly Dir W = new(3);

    /// <summary>All four, in the order N, E, S, W.</summary>
    public static IReadOnlyList<Dir> All { get; } = [N, E, S, W];

    /// <summary>0 = N, 1 = E, 2 = S, 3 = W.</summary>
    public int Index { get; }

    private Dir(int index) => Index = index;

    /// <summary>The direction with index <paramref name="i"/> modulo 4 (negatives wrap).</summary>
    public static Dir FromIndex(int i) => new(((i % 4) + 4) % 4);

    /// <summary>N=(0,-1), E=(1,0), S=(0,1), W=(-1,0).</summary>
    public Point Delta => new(Deltas[Index].Item1, Deltas[Index].Item2);
    public int Dx => Deltas[Index].Item1;
    public int Dy => Deltas[Index].Item2;

    public Dir TurnLeft() => new((Index + 3) & 3);
    public Dir TurnRight() => new((Index + 1) & 3);
    public Dir Reverse() => new((Index + 2) & 3);

    /// <summary>Accepts <c>^&gt;v&lt;</c>, <c>URDL</c> and <c>NESW</c> (letters case-insensitive); throws otherwise.</summary>
    public static Dir FromChar(char c) =>
        TryFromChar(c) ?? throw new ArgumentException($"not a direction: '{c}'");

    /// <summary><see cref="FromChar(char)"/> for a one-character string.</summary>
    public static Dir FromChar(string c) =>
        c.Length == 1 ? FromChar(c[0]) : throw new ArgumentException($"not a direction: \"{c}\"");

    /// <summary>Like <see cref="FromChar(char)"/>, but null for an invalid char.</summary>
    public static Dir? TryFromChar(char c) => c switch
    {
        '^' or 'U' or 'u' or 'N' or 'n' => N,
        '>' or 'R' or 'r' or 'E' or 'e' => E,
        'v' or 'D' or 'd' or 'S' or 's' => S,
        '<' or 'L' or 'l' or 'W' or 'w' => W,
        _ => null,
    };

    /// <summary><c>N</c>, <c>E</c>, <c>S</c> or <c>W</c>.</summary>
    public char ToChar() => "NESW"[Index];

    /// <summary><c>^</c>, <c>&gt;</c>, <c>v</c> or <c>&lt;</c>.</summary>
    public char Arrow() => "^>v<"[Index];

    public bool Equals(Dir o) => Index == o.Index;
    public override bool Equals(object? o) => o is Dir d && d.Index == Index;
    public override int GetHashCode() => Index;
    public int CompareTo(Dir o) => Index.CompareTo(o.Index);
    public static bool operator ==(Dir a, Dir b) => a.Index == b.Index;
    public static bool operator !=(Dir a, Dir b) => a.Index != b.Index;

    public override string ToString() => ToChar().ToString();

    object? IJsonValue.ToJson() => ToString();
}

public static partial class Kit
{
    /// <summary>The four neighbor deltas, N E S W.</summary>
    public static IReadOnlyList<Point> Dirs4 { get; } = [new(0, -1), new(1, 0), new(0, 1), new(-1, 0)];

    /// <summary>The eight neighbor deltas, N NE E SE S SW W NW.</summary>
    public static IReadOnlyList<Point> Dirs8 { get; } =
        [new(0, -1), new(1, -1), new(1, 0), new(1, 1), new(0, 1), new(-1, 1), new(-1, 0), new(-1, -1)];

    /// <summary><c>|ax - bx| + |ay - by|</c>.</summary>
    public static int Manhattan(Point a, Point b) => a.Manhattan(b);

    /// <summary><c>|ax - bx| + |ay - by|</c> for 64-bit coordinates.</summary>
    public static long Manhattan((long X, long Y) a, (long X, long Y) b) => Math.Abs(a.X - b.X) + Math.Abs(a.Y - b.Y);
}
