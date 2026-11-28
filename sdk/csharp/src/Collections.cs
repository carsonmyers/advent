using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;

namespace Adv;

// Collections (sdk/spec/KIT.md section 2): Counter, DefaultMap, Interval, IntervalSet, UnionFind.

/// <summary>The kit's "natural order": ordinal for strings, <see cref="Comparer{T}.Default"/> otherwise.</summary>
internal static class NaturalOrder<T>
{
    public static readonly IComparer<T> Comparer =
        typeof(T) == typeof(string) ? (IComparer<T>)(object)StringComparer.Ordinal : Comparer<T>.Default;
}

/// <summary>
/// Counts keys. <c>new Counter&lt;string&gt;(words)</c>, <c>c.Add(k)</c>, <c>c[k]</c> (0 when absent),
/// <see cref="MostCommon"/> (count descending, then key ascending: ordinal for strings).
/// </summary>
public sealed class Counter<TKey> : IEnumerable<KeyValuePair<TKey, long>> where TKey : notnull
{
    private readonly Dictionary<TKey, long> _counts;

    public Counter() => _counts = new Dictionary<TKey, long>();

    public Counter(IEqualityComparer<TKey>? comparer) => _counts = new Dictionary<TKey, long>(comparer);

    /// <summary>Count every item of <paramref name="items"/>.</summary>
    public Counter(IEnumerable<TKey> items) : this()
    {
        foreach (var k in items) Add(k);
    }

    /// <summary>Add <paramref name="n"/> (default 1) to the count of <paramref name="key"/>.</summary>
    public void Add(TKey key, long n = 1)
    {
        System.Runtime.InteropServices.CollectionsMarshal.GetValueRefOrAddDefault(_counts, key, out _) += n;
    }

    /// <summary>The count of <paramref name="key"/> (0 when absent).</summary>
    public long Get(TKey key) => _counts.GetValueOrDefault(key);

    /// <summary>The count of <paramref name="key"/> (0 when absent); setting replaces it.</summary>
    public long this[TKey key]
    {
        get => _counts.GetValueOrDefault(key);
        set => _counts[key] = value;
    }

    /// <summary>The number of distinct keys.</summary>
    public int Count => _counts.Count;

    /// <summary>The sum of all counts.</summary>
    public long Total()
    {
        long t = 0;
        foreach (var v in _counts.Values) t += v;
        return t;
    }

    public IEnumerable<TKey> Keys => _counts.Keys;

    public bool ContainsKey(TKey key) => _counts.ContainsKey(key);

    public bool Remove(TKey key) => _counts.Remove(key);

    /// <summary>All <c>(key, count)</c> pairs: count descending, then key ascending; the first <paramref name="n"/> if given.</summary>
    public List<(TKey Key, long Count)> MostCommon(int? n = null)
    {
        var items = new List<(TKey Key, long Count)>(_counts.Count);
        foreach (var kv in _counts) items.Add((kv.Key, kv.Value));
        var cmp = NaturalOrder<TKey>.Comparer;
        items.Sort((a, b) => a.Count != b.Count ? b.Count.CompareTo(a.Count) : cmp.Compare(a.Key, b.Key));
        if (n is int k && k < items.Count) items.RemoveRange(k, items.Count - k);
        return items;
    }

    public IEnumerator<KeyValuePair<TKey, long>> GetEnumerator() => _counts.GetEnumerator();
    IEnumerator IEnumerable.GetEnumerator() => GetEnumerator();
}

/// <summary>
/// A dictionary whose indexer creates missing entries with a factory (Python's <c>defaultdict</c>):
/// <c>var adj = new DefaultMap&lt;string, List&lt;string&gt;&gt;(() =&gt; new());</c> then
/// <c>adj[a].Add(b)</c>. Reading through the <see cref="IDictionary{TKey,TValue}"/> interface keeps
/// the plain dictionary behavior.
/// </summary>
public class DefaultMap<TKey, TValue> : Dictionary<TKey, TValue> where TKey : notnull
{
    private readonly Func<TKey, TValue> _factory;

    public DefaultMap(Func<TValue> factory) => _factory = _ => factory();

    /// <summary>The factory gets the missing key.</summary>
    public DefaultMap(Func<TKey, TValue> factory) => _factory = factory;

    /// <summary>Missing entries start as <paramref name="value"/> (use for immutable values only).</summary>
    public DefaultMap(TValue value) => _factory = _ => value;

    /// <summary>The value of <paramref name="key"/>, created (and stored) by the factory when missing.</summary>
    public new TValue this[TKey key]
    {
        get
        {
            if (TryGetValue(key, out var v)) return v;
            v = _factory(key);
            base[key] = v;
            return v;
        }
        set => base[key] = value;
    }
}

/// <summary>
/// An inclusive integer interval <c>[Lo, Hi]</c>; <see cref="Len"/> is <c>Hi - Lo + 1</c>. Encodes to
/// JSON as <c>[lo, hi]</c>.
/// </summary>
public readonly record struct Interval(long Lo, long Hi) : IComparable<Interval>, IJsonValue
{
    public static implicit operator Interval((long Lo, long Hi) t) => new(t.Lo, t.Hi);

    /// <summary><c>Hi - Lo + 1</c> (≤ 0 for an empty interval).</summary>
    public long Len => Hi - Lo + 1;

    public bool IsEmpty => Hi < Lo;

    public bool Contains(long x) => Lo <= x && x <= Hi;

    /// <summary>True if <paramref name="o"/> lies entirely inside this interval.</summary>
    public bool Contains(Interval o) => Lo <= o.Lo && o.Hi <= Hi;

    /// <summary>The overlap, or null.</summary>
    public Interval? Intersect(Interval o)
    {
        long lo = Math.Max(Lo, o.Lo), hi = Math.Min(Hi, o.Hi);
        return lo <= hi ? new Interval(lo, hi) : null;
    }

    public bool Overlaps(Interval o) => Math.Max(Lo, o.Lo) <= Math.Min(Hi, o.Hi);

    /// <summary>Sorted, with overlapping <b>or adjacent</b> intervals coalesced (empty ones dropped).</summary>
    public static List<Interval> Merge(IEnumerable<Interval> intervals)
    {
        var ivs = new List<Interval>(intervals);
        ivs.Sort();
        var r = new List<Interval>(ivs.Count);
        foreach (var i in ivs)
        {
            if (i.Hi < i.Lo) continue;
            if (r.Count > 0 && i.Lo <= r[^1].Hi + 1)
            {
                if (i.Hi > r[^1].Hi) r[^1] = new Interval(r[^1].Lo, i.Hi);
            }
            else r.Add(i);
        }
        return r;
    }

    public int CompareTo(Interval o) => Lo != o.Lo ? Lo.CompareTo(o.Lo) : Hi.CompareTo(o.Hi);

    public override string ToString() => string.Create(CultureInfo.InvariantCulture, $"[{Lo}, {Hi}]");

    object? IJsonValue.ToJson() => new[] { Lo, Hi };
}

/// <summary>A set of integers kept as sorted, disjoint, non-adjacent inclusive intervals.</summary>
public sealed class IntervalSet : IEnumerable<Interval>, IJsonValue
{
    private List<Interval> _ivs;

    public IntervalSet() => _ivs = [];

    public IntervalSet(IEnumerable<Interval> intervals) => _ivs = Interval.Merge(intervals);

    /// <summary>The intervals, sorted (a copy).</summary>
    public List<Interval> Intervals => new(_ivs);

    /// <summary>The number of intervals (see <see cref="Total"/> for the number of integers).</summary>
    public int Count => _ivs.Count;

    // The index of the first interval whose Hi >= x.
    private int FirstHiAtLeast(long x)
    {
        int lo = 0, hi = _ivs.Count;
        while (lo < hi)
        {
            int mid = (lo + hi) >>> 1;
            if (_ivs[mid].Hi < x) lo = mid + 1;
            else hi = mid;
        }
        return lo;
    }

    /// <summary>Add every integer in <c>[lo, hi]</c>.</summary>
    public void Add(long lo, long hi)
    {
        if (hi < lo) return;
        int i = lo == long.MinValue ? 0 : FirstHiAtLeast(lo - 1), j = i;
        while (j < _ivs.Count && _ivs[j].Lo <= hi + 1)
        {
            lo = Math.Min(lo, _ivs[j].Lo);
            hi = Math.Max(hi, _ivs[j].Hi);
            j++;
        }
        _ivs.RemoveRange(i, j - i);
        _ivs.Insert(i, new Interval(lo, hi));
    }

    public void Add(Interval iv) => Add(iv.Lo, iv.Hi);

    /// <summary>Remove every integer in <c>[lo, hi]</c>.</summary>
    public void Remove(long lo, long hi)
    {
        if (hi < lo) return;
        var r = new List<Interval>(_ivs.Count + 1);
        foreach (var iv in _ivs)
        {
            if (iv.Hi < lo || iv.Lo > hi)
            {
                r.Add(iv);
                continue;
            }
            if (iv.Lo < lo) r.Add(new Interval(iv.Lo, lo - 1));
            if (iv.Hi > hi) r.Add(new Interval(hi + 1, iv.Hi));
        }
        _ivs = r;
    }

    public void Remove(Interval iv) => Remove(iv.Lo, iv.Hi);

    /// <summary>The number of integers in the set.</summary>
    public long Total()
    {
        long t = 0;
        foreach (var iv in _ivs) t += iv.Len;
        return t;
    }

    public bool Contains(long x)
    {
        int i = FirstHiAtLeast(x);
        return i < _ivs.Count && _ivs[i].Lo <= x;
    }

    public IEnumerator<Interval> GetEnumerator() => _ivs.GetEnumerator();
    IEnumerator IEnumerable.GetEnumerator() => GetEnumerator();

    object? IJsonValue.ToJson() => _ivs;

    public override string ToString() => "{" + string.Join(", ", _ivs) + "}";
}

/// <summary>Disjoint sets over <c>0..n-1</c> with union by size and path halving.</summary>
public sealed class UnionFind
{
    private readonly int[] _parent;
    private readonly int[] _size;

    public UnionFind(int n)
    {
        _parent = new int[n];
        _size = new int[n];
        for (int i = 0; i < n; i++)
        {
            _parent[i] = i;
            _size[i] = 1;
        }
        Groups = n;
    }

    /// <summary>The number of elements.</summary>
    public int Length => _parent.Length;

    /// <summary>The representative of <paramref name="x"/>'s group.</summary>
    public int Find(int x)
    {
        var p = _parent;
        while (p[x] != x)
        {
            p[x] = p[p[x]];
            x = p[x];
        }
        return x;
    }

    /// <summary>Merge the groups of <paramref name="a"/> and <paramref name="b"/>; true if they were separate.</summary>
    public bool Union(int a, int b)
    {
        int ra = Find(a), rb = Find(b);
        if (ra == rb) return false;
        if (_size[ra] < _size[rb]) (ra, rb) = (rb, ra);
        _parent[rb] = ra;
        _size[ra] += _size[rb];
        Groups--;
        return true;
    }

    public bool Same(int a, int b) => Find(a) == Find(b);

    /// <summary>The size of <paramref name="x"/>'s group.</summary>
    public int Size(int x) => _size[Find(x)];

    /// <summary>The number of groups.</summary>
    public int Groups { get; private set; }

    /// <summary>Every group's size, descending.</summary>
    public List<int> GroupSizes()
    {
        var r = new List<int>();
        for (int i = 0; i < _parent.Length; i++)
            if (Find(i) == i) r.Add(_size[i]);
        r.Sort((a, b) => b.CompareTo(a));
        return r;
    }

    /// <summary>The groups as lists of members, in order of their smallest member.</summary>
    public List<List<int>> Members()
    {
        var by = new Dictionary<int, List<int>>();
        var r = new List<List<int>>();
        for (int i = 0; i < _parent.Length; i++)
        {
            int root = Find(i);
            if (!by.TryGetValue(root, out var l))
            {
                by[root] = l = [];
                r.Add(l);
            }
            l.Add(i);
        }
        return r;
    }
}
