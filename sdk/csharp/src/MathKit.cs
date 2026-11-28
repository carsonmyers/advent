using System;
using System.Collections.Generic;

namespace Adv;

// Math, cycles, memoization, combinatorics and binary search (sdk/spec/KIT.md section 3).

/// <summary>The result of <see cref="Kit.LatticePoints(IEnumerable{Point})"/>: lattice points strictly inside and on the boundary.</summary>
public readonly record struct LatticeCount(long Interior, long Boundary);

public static partial class Kit
{
    // ------------------------------------------------------------------ number theory

    /// <summary>The greatest common divisor (non-negative).</summary>
    public static long Gcd(long a, long b)
    {
        a = Math.Abs(a);
        b = Math.Abs(b);
        while (b != 0) (a, b) = (b, a % b);
        return a;
    }

    /// <summary>The gcd of all <paramref name="values"/> (0 for none).</summary>
    public static long Gcd(IEnumerable<long> values)
    {
        long g = 0;
        foreach (var v in values) g = Gcd(g, v);
        return g;
    }

    /// <summary>The least common multiple of <paramref name="values"/> (non-negative; 1 for none). Throws <see cref="OverflowException"/> past 64 bits.</summary>
    public static long Lcm(IEnumerable<long> values)
    {
        long r = 1;
        foreach (var v in values)
        {
            if (v == 0) return 0;
            long a = Math.Abs(v);
            r = checked(r / Gcd(r, a) * a);
        }
        return r;
    }

    /// <summary><c>Lcm(a, b, c, ...)</c>.</summary>
    public static long Lcm(params long[] values) => Lcm((IEnumerable<long>)values);

    /// <summary>The least common multiple of <paramref name="values"/> (int input).</summary>
    public static long Lcm(IEnumerable<int> values)
    {
        var l = new List<long>();
        foreach (var v in values) l.Add(v);
        return Lcm(l);
    }

    /// <summary><c>(g, x, y)</c> with <c>a*x + b*y == g == gcd(a, b)</c>.</summary>
    public static (long G, long X, long Y) Egcd(long a, long b)
    {
        long x0 = 1, x1 = 0, y0 = 0, y1 = 1;
        while (b != 0)
        {
            long q = Math.DivRem(a, b, out long rem);
            (a, b) = (b, rem);
            (x0, x1) = (x1, x0 - q * x1);
            (y0, y1) = (y1, y0 - q * y1);
        }
        return a < 0 ? (-a, -x0, -y0) : (a, x0, y0);
    }

    /// <summary>The inverse of <paramref name="a"/> modulo <paramref name="m"/> (in <c>[0, m)</c>), or null.</summary>
    public static long? ModInv(long a, long m)
    {
        var (g, x, _) = Egcd(Mod(a, m), m);
        return g == 1 ? Mod(x, m) : null;
    }

    /// <summary>The non-negative remainder of <paramref name="a"/> modulo <paramref name="m"/> (m &gt; 0).</summary>
    public static long Mod(long a, long m)
    {
        long r = a % m;
        return r < 0 ? r + m : r;
    }

    /// <summary><c>b^e mod m</c> (e ≥ 0, m &gt; 0), without overflow.</summary>
    public static long ModPow(long b, long e, long m)
    {
        Int128 r = 1 % m, x = Mod(b, m);
        while (e > 0)
        {
            if ((e & 1) != 0) r = r * x % m;
            x = x * x % m;
            e >>= 1;
        }
        return (long)r;
    }

    /// <summary>
    /// The generalized Chinese remainder theorem (moduli need not be coprime): <c>(X, M)</c> with
    /// <c>X</c> the smallest non-negative solution of <c>X ≡ r_i (mod m_i)</c> and <c>M</c> the
    /// combined modulus, or null if there is none. Intermediate products use 128 bits.
    /// </summary>
    public static (long X, long M)? Crt(IEnumerable<long> residues, IEnumerable<long> moduli)
    {
        Int128 x = 0, m = 1;
        using var re = residues.GetEnumerator();
        using var me = moduli.GetEnumerator();
        while (re.MoveNext() && me.MoveNext())
        {
            Int128 n = me.Current;
            Int128 r = ((re.Current % n) + n) % n;
            Int128 g = Gcd128(m, n);
            Int128 diff = r - x;
            if (diff % g != 0) return null;
            Int128 ng = n / g;
            Int128 t = 0;
            if (ng > 1)
            {
                Int128 inv = Inv128((m / g) % ng, ng);
                t = ((diff / g) % ng + ng) % ng * inv % ng;
            }
            x += m * t;
            m *= ng;
            x = ((x % m) + m) % m;
        }
        return ((long)x, checked((long)m));
    }

    private static Int128 Gcd128(Int128 a, Int128 b)
    {
        if (a < 0) a = -a;
        if (b < 0) b = -b;
        while (b != 0) (a, b) = (b, a % b);
        return a;
    }

    private static Int128 Inv128(Int128 a, Int128 m)
    {
        Int128 x0 = 1, x1 = 0, b = m;
        a = ((a % m) + m) % m;
        while (b != 0)
        {
            Int128 q = a / b;
            (a, b) = (b, a - q * b);
            (x0, x1) = (x1, x0 - q * x1);
        }
        return ((x0 % m) + m) % m;
    }

    // ------------------------------------------------------------------ polygons

    /// <summary>The absolute area of the polygon with these vertices (in order).</summary>
    public static double Shoelace(IEnumerable<(long X, long Y)> points)
    {
        var pts = new List<(long X, long Y)>(points);
        Int128 s = 0;
        for (int i = 0; i < pts.Count; i++)
        {
            var (x1, y1) = pts[i];
            var (x2, y2) = pts[(i + 1) % pts.Count];
            s += (Int128)x1 * y2 - (Int128)x2 * y1;
        }
        return (double)(s < 0 ? -s : s) / 2.0;
    }

    /// <summary>The absolute area of the polygon with these vertices (in order).</summary>
    public static double Shoelace(IEnumerable<Point> points) => Shoelace(Widen(points));

    /// <summary>Pick's theorem for a lattice polygon given by its vertices: the interior and boundary lattice point counts.</summary>
    public static LatticeCount LatticePoints(IEnumerable<(long X, long Y)> points)
    {
        var pts = new List<(long X, long Y)>(points);
        Int128 s = 0;
        long b = 0;
        for (int i = 0; i < pts.Count; i++)
        {
            var (x1, y1) = pts[i];
            var (x2, y2) = pts[(i + 1) % pts.Count];
            s += (Int128)x1 * y2 - (Int128)x2 * y1;
            b += Gcd(x2 - x1, y2 - y1);
        }
        Int128 a2 = s < 0 ? -s : s;
        return new LatticeCount((long)((a2 - b + 2) / 2), b);
    }

    /// <summary>Pick's theorem for a lattice polygon given by its vertices.</summary>
    public static LatticeCount LatticePoints(IEnumerable<Point> points) => LatticePoints(Widen(points));

    private static IEnumerable<(long X, long Y)> Widen(IEnumerable<Point> points)
    {
        foreach (var p in points) yield return (p.X, p.Y);
    }

    // ------------------------------------------------------------------ binary search

    /// <summary>The first <c>x</c> in <c>[lo, hi)</c> with <paramref name="pred"/> true (pred monotone), or <paramref name="hi"/> if none.</summary>
    public static long BinarySearch(long lo, long hi, Func<long, bool> pred)
    {
        while (lo < hi)
        {
            long mid = lo + (hi - lo) / 2;
            if (pred(mid)) hi = mid;
            else lo = mid + 1;
        }
        return lo;
    }

    // ------------------------------------------------------------------ cycles

    /// <summary>
    /// <c>(Mu, Lambda)</c>: the index of the first repeated state and the cycle length, for the
    /// sequence <c>start, step(start), ...</c>. States are hashed (use records, tuples or strings
    /// for compound states, or pass <paramref name="comparer"/>).
    /// </summary>
    public static (long Mu, long Lambda) FindCycle<T>(T start, Func<T, T> step, IEqualityComparer<T>? comparer = null) where T : notnull
    {
        var seen = new Dictionary<T, long>(comparer);
        var s = start;
        long i = 0;
        while (!seen.ContainsKey(s))
        {
            seen[s] = i++;
            s = step(s);
        }
        long mu = seen[s];
        return (mu, i - mu);
    }

    /// <summary>The state after <paramref name="n"/> steps, skipping ahead once a cycle is found.</summary>
    public static T NthState<T>(T start, Func<T, T> step, long n, IEqualityComparer<T>? comparer = null) where T : notnull
    {
        var seen = new Dictionary<T, long>(comparer);
        var states = new List<T>();
        var s = start;
        for (long i = 0; i < n; i++)
        {
            if (seen.TryGetValue(s, out long mu))
            {
                long lam = i - mu;
                return states[(int)(mu + (n - mu) % lam)];
            }
            seen[s] = i;
            states.Add(s);
            s = step(s);
        }
        return s;
    }

    // ------------------------------------------------------------------ memoize

    /// <summary>
    /// Cache <paramref name="f"/> by argument (use a tuple for several arguments). Recursion goes
    /// through the returned delegate, so assign it first:
    /// <c>Func&lt;string, long&gt; count = null!; count = Kit.Memoize((string n) =&gt; ... count(m) ...);</c>
    /// or use <see cref="MemoizeRec{TArg, TResult}"/>. Not thread-safe.
    /// </summary>
    public static Func<TArg, TResult> Memoize<TArg, TResult>(Func<TArg, TResult> f, IEqualityComparer<TArg>? comparer = null) where TArg : notnull
    {
        var cache = new Dictionary<TArg, TResult>(comparer);
        return a =>
        {
            if (cache.TryGetValue(a, out var r)) return r;
            r = f(a);
            cache[a] = r;
            return r;
        };
    }

    /// <summary>
    /// A memoized recursive function: <paramref name="f"/> gets itself (memoized) as its first
    /// argument. <c>var count = Kit.MemoizeRec&lt;string, long&gt;((self, n) =&gt; n == "out" ? 1 : adj[n].Sum(self));</c>
    /// </summary>
    public static Func<TArg, TResult> MemoizeRec<TArg, TResult>(Func<Func<TArg, TResult>, TArg, TResult> f, IEqualityComparer<TArg>? comparer = null) where TArg : notnull
    {
        Func<TArg, TResult>? self = null;
        self = Memoize<TArg, TResult>(a => f(self!, a), comparer);
        return self;
    }

    // ------------------------------------------------------------------ combinatorics

    /// <summary>The <paramref name="k"/>-element combinations of <paramref name="items"/>, lazily, in itertools order.</summary>
    public static IEnumerable<T[]> Combinations<T>(IEnumerable<T> items, int k)
    {
        var pool = new List<T>(items);
        int n = pool.Count;
        if (k < 0 || k > n) yield break;
        var idx = new int[k];
        for (int i = 0; i < k; i++) idx[i] = i;
        while (true)
        {
            var c = new T[k];
            for (int i = 0; i < k; i++) c[i] = pool[idx[i]];
            yield return c;
            int j = k - 1;
            while (j >= 0 && idx[j] == j + n - k) j--;
            if (j < 0) yield break;
            idx[j]++;
            for (int i = j + 1; i < k; i++) idx[i] = idx[i - 1] + 1;
        }
    }

    /// <summary>The <paramref name="k"/>-permutations (default: all of them) of <paramref name="items"/>, lazily, in itertools order.</summary>
    public static IEnumerable<T[]> Permutations<T>(IEnumerable<T> items, int? k = null)
    {
        var pool = new List<T>(items);
        int n = pool.Count, r = k ?? n;
        if (r < 0 || r > n) yield break;
        var indices = new int[n];
        for (int i = 0; i < n; i++) indices[i] = i;
        var cycles = new int[r];
        for (int i = 0; i < r; i++) cycles[i] = n - i;
        yield return Take(pool, indices, r);
        while (n > 0)
        {
            int i = r - 1;
            for (; i >= 0; i--)
            {
                cycles[i]--;
                if (cycles[i] == 0)
                {
                    int first = indices[i];
                    Array.Copy(indices, i + 1, indices, i, n - i - 1);
                    indices[n - 1] = first;
                    cycles[i] = n - i;
                }
                else
                {
                    int j = n - cycles[i];
                    (indices[i], indices[j]) = (indices[j], indices[i]);
                    yield return Take(pool, indices, r);
                    break;
                }
            }
            if (i < 0) yield break;
        }
    }

    private static T[] Take<T>(List<T> pool, int[] indices, int r)
    {
        var p = new T[r];
        for (int i = 0; i < r; i++) p[i] = pool[indices[i]];
        return p;
    }
}
