using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text;

namespace Adv;

/// <summary>
/// The adv kit (sdk/spec/KIT.md), PascalCase: input shaping (this file), <see cref="Grid{T}"/>,
/// geometry (<see cref="Point"/>, <see cref="Dir"/>), collections (<see cref="Counter{TKey}"/>,
/// <see cref="DefaultMap{TKey, TValue}"/>, <see cref="Interval"/>, <see cref="IntervalSet"/>,
/// <see cref="UnionFind"/>), searches and math. Plain static methods: <c>using static Adv.Kit;</c>
/// in C#, <c>open type Adv.Kit</c> in F#. Integers are 64-bit (<c>long</c>).
/// </summary>
public static partial class Kit
{
    // ------------------------------------------------------------------ lines and blocks

    /// <summary>
    /// Split on <c>\n</c>, strip one trailing <c>\r</c> per line, and drop trailing empty lines.
    /// Interior empty lines are kept. <c>"a\nb\n"</c> and <c>"a\nb"</c> both give 2 lines, <c>""</c> gives 0.
    /// </summary>
    public static string[] Lines(string text)
    {
        var parts = text.Split('\n');
        var lines = new List<string>(parts.Length);
        foreach (var p in parts)
            lines.Add(p.EndsWith('\r') ? p[..^1] : p);
        int n = lines.Count;
        while (n > 0 && lines[n - 1].Length == 0) n--;
        return lines.GetRange(0, n).ToArray();
    }

    /// <summary>
    /// Blocks separated by runs of blank lines, each its lines joined with <c>\n</c> (no trailing
    /// newline). Empty blocks are dropped.
    /// </summary>
    public static string[] Blocks(string text)
    {
        var outp = new List<string>();
        var cur = new List<string>();
        foreach (var raw in text.Split('\n'))
        {
            var ln = raw.EndsWith('\r') ? raw[..^1] : raw;
            if (ln.Length == 0)
            {
                if (cur.Count > 0)
                {
                    outp.Add(string.Join('\n', cur));
                    cur.Clear();
                }
            }
            else cur.Add(ln);
        }
        if (cur.Count > 0) outp.Add(string.Join('\n', cur));
        return outp.ToArray();
    }

    /// <summary>An alias of <see cref="Blocks"/>.</summary>
    public static string[] Sections(string text) => Blocks(text);

    /// <summary>Split on any whitespace; empty strings dropped.</summary>
    public static string[] Words(string text) =>
        text.Split((char[]?)null, StringSplitOptions.RemoveEmptyEntries);

    /// <summary>The Unicode scalar values of <paramref name="s"/>, one string each (a surrogate pair stays together).</summary>
    public static string[] Chars(string s)
    {
        var r = new List<string>(s.Length);
        foreach (var rune in s.EnumerateRunes()) r.Add(rune.ToString());
        return r.ToArray();
    }

    // ------------------------------------------------------------------ numbers

    private static bool IsDigit(char c) => c is >= '0' and <= '9';

    // A '-' counts as a sign only at the start or after a non-alphanumeric character.
    private static bool SignAt(string t, int i) =>
        t[i] == '-' && i + 1 < t.Length && IsDigit(t[i + 1]) && (i == 0 || !char.IsLetterOrDigit(t[i - 1]));

    /// <summary>
    /// Every integer in <paramref name="text"/>: runs of digits, with a leading <c>-</c> that is a sign
    /// only at the start or after a non-alphanumeric character (<c>x=-3</c> gives -3, <c>5-8</c> gives 5, 8).
    /// </summary>
    public static long[] Ints(string text)
    {
        var r = new List<long>();
        int i = 0, n = text.Length;
        while (i < n)
        {
            char c = text[i];
            if (IsDigit(c) || SignAt(text, i))
            {
                int s = i;
                i++;
                while (i < n && IsDigit(text[i])) i++;
                r.Add(long.Parse(text.AsSpan(s, i - s), NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture));
            }
            else i++;
        }
        return r.ToArray();
    }

    /// <summary>Every run of digits (signs ignored).</summary>
    public static long[] Uints(string text)
    {
        var r = new List<long>();
        int i = 0, n = text.Length;
        while (i < n)
        {
            if (IsDigit(text[i]))
            {
                int s = i;
                while (i < n && IsDigit(text[i])) i++;
                r.Add(long.Parse(text.AsSpan(s, i - s), NumberStyles.None, CultureInfo.InvariantCulture));
            }
            else i++;
        }
        return r.ToArray();
    }

    /// <summary>Like <see cref="Ints"/>, but matching <c>\d+(\.\d+)?</c>.</summary>
    public static double[] Floats(string text)
    {
        var r = new List<double>();
        int i = 0, n = text.Length;
        while (i < n)
        {
            if (IsDigit(text[i]) || SignAt(text, i))
            {
                int s = i;
                i++;
                while (i < n && IsDigit(text[i])) i++;
                if (i + 1 < n && text[i] == '.' && IsDigit(text[i + 1]))
                {
                    i++;
                    while (i < n && IsDigit(text[i])) i++;
                }
                r.Add(double.Parse(text.AsSpan(s, i - s), NumberStyles.AllowLeadingSign | NumberStyles.AllowDecimalPoint, CultureInfo.InvariantCulture));
            }
            else i++;
        }
        return r.ToArray();
    }

    /// <summary><see cref="Ints"/> of each of <see cref="Lines"/>; empty lines give empty arrays.</summary>
    public static long[][] IntRows(string text)
    {
        var ls = Lines(text);
        var r = new long[ls.Length][];
        for (int i = 0; i < ls.Length; i++) r[i] = Ints(ls[i]);
        return r;
    }

    // ------------------------------------------------------------------ parse

    /// <summary>
    /// scanf-style parse of the <b>whole</b> string: <c>Parse("{:d},{:d} -&gt; {x:d}", s)</c>.
    /// Placeholders: <c>{}</c> (lazy string), <c>{:d}</c> (long), <c>{:f}</c> (double), <c>{:w}</c>
    /// (non-space word); named ones (<c>{name:d}</c>) are read by name. <c>{{</c>/<c>}}</c> are literal
    /// braces. Null when the string doesn't match. Patterns are compiled once and cached.
    /// </summary>
    public static Parsed? Parse(string pattern, string s) => Pattern.Get(pattern).Match(s);

    /// <summary><see cref="Parse"/> applied to each of <see cref="Lines"/> (null entries for lines that don't match).</summary>
    public static Parsed?[] ParseLines(string pattern, string text)
    {
        var p = Pattern.Get(pattern);
        var ls = Lines(text);
        var r = new Parsed?[ls.Length];
        for (int i = 0; i < ls.Length; i++) r[i] = p.Match(ls[i]);
        return r;
    }
}

/// <summary>An invalid <see cref="Kit.Parse"/> pattern.</summary>
public sealed class PatternException(string message) : ArgumentException(message);

/// <summary>A compiled <see cref="Kit.Parse"/> pattern; reuse it in hot loops (<c>new Pattern(p).Match(s)</c>).</summary>
public sealed class Pattern
{
    private enum Kind { Str, Int, Float }

    private static readonly Dictionary<string, Pattern> Cache = new();

    private readonly System.Text.RegularExpressions.Regex _re;
    private readonly Kind[] _kinds;
    private readonly string[]? _names;

    public string Source { get; }

    public Pattern(string pattern)
    {
        Source = pattern;
        var rx = new StringBuilder(@"\A(?:");
        var lit = new StringBuilder();
        var kinds = new List<Kind>();
        var names = new List<string?>();
        int i = 0, n = pattern.Length;
        while (i < n)
        {
            char c = pattern[i];
            if (c == '{' && i + 1 < n && pattern[i + 1] == '{')
            {
                lit.Append('{');
                i += 2;
            }
            else if (c == '}' && i + 1 < n && pattern[i + 1] == '}')
            {
                lit.Append('}');
                i += 2;
            }
            else if (c == '}') throw new PatternException($"unmatched '}}' in \"{pattern}\"");
            else if (c == '{')
            {
                int j = pattern.IndexOf('}', i + 1);
                if (j < 0) throw new PatternException($"unclosed '{{' in \"{pattern}\"");
                var spec = pattern[(i + 1)..j];
                int colon = spec.IndexOf(':');
                string name = colon < 0 ? spec : spec[..colon], ty = colon < 0 ? "" : spec[(colon + 1)..];
                foreach (char ch in name)
                    if (!char.IsLetterOrDigit(ch) && ch != '_') throw new PatternException($"bad placeholder name \"{name}\"");
                rx.Append(System.Text.RegularExpressions.Regex.Escape(lit.ToString()));
                lit.Clear();
                switch (ty)
                {
                    case "": rx.Append("(.*?)"); kinds.Add(Kind.Str); break;
                    case "d": rx.Append("(-?[0-9]+)"); kinds.Add(Kind.Int); break;
                    case "f": rx.Append(@"(-?[0-9]+(?:\.[0-9]+)?)"); kinds.Add(Kind.Float); break;
                    case "w": rx.Append(@"(\S+)"); kinds.Add(Kind.Str); break;
                    default: throw new PatternException($"unknown type \"{ty}\" in {{{spec}}}");
                }
                names.Add(name.Length > 0 ? name : null);
                i = j + 1;
            }
            else
            {
                lit.Append(c);
                i++;
            }
        }
        rx.Append(System.Text.RegularExpressions.Regex.Escape(lit.ToString())).Append(@")\z");
        int named = names.FindAll(x => x is not null).Count;
        if (named > 0 && named != names.Count) throw new PatternException($"mixes named and unnamed placeholders: \"{pattern}\"");
        if (named > 0)
        {
            var set = new HashSet<string>();
            foreach (var nm in names)
                if (!set.Add(nm!)) throw new PatternException($"duplicate placeholder name \"{nm}\"");
        }
        _names = named > 0 ? names.ConvertAll(x => x!).ToArray() : null;
        _kinds = kinds.ToArray();
        _re = new System.Text.RegularExpressions.Regex(rx.ToString(),
            System.Text.RegularExpressions.RegexOptions.Singleline | System.Text.RegularExpressions.RegexOptions.CultureInvariant);
    }

    internal static Pattern Get(string pattern)
    {
        lock (Cache)
        {
            if (!Cache.TryGetValue(pattern, out var p))
            {
                if (Cache.Count >= 256) Cache.Clear();
                Cache[pattern] = p = new Pattern(pattern);
            }
            return p;
        }
    }

    /// <summary>True when the placeholders are named.</summary>
    public bool IsNamed => _names is not null;

    /// <summary>Match the whole of <paramref name="s"/>, or null.</summary>
    public Parsed? Match(string s)
    {
        var m = _re.Match(s);
        if (!m.Success) return null;
        var vals = new object[_kinds.Length];
        for (int i = 0; i < vals.Length; i++)
        {
            var g = m.Groups[i + 1].Value;
            vals[i] = _kinds[i] switch
            {
                Kind.Int => long.Parse(g, NumberStyles.AllowLeadingSign, CultureInfo.InvariantCulture),
                Kind.Float => double.Parse(g, NumberStyles.AllowLeadingSign | NumberStyles.AllowDecimalPoint, CultureInfo.InvariantCulture),
                _ => g,
            };
        }
        return new Parsed(vals, _names);
    }

    public override string ToString() => $"Pattern(\"{Source}\")";
}

/// <summary>
/// The values matched by <see cref="Kit.Parse"/>: <c>long</c> for <c>{:d}</c>, <c>double</c> for
/// <c>{:f}</c>, <c>string</c> otherwise. Read them by position (<c>r.Long(0)</c>, <c>r.Str(1)</c>,
/// <c>r[2]</c>) or, for named placeholders, by name (<c>r.Long("speed")</c>). Encodes to JSON as a
/// list (unnamed) or an object (named).
/// </summary>
public sealed class Parsed : IReadOnlyList<object>, IJsonValue
{
    private readonly object[] _values;
    private readonly string[]? _names;

    internal Parsed(object[] values, string[]? names)
    {
        _values = values;
        _names = names;
    }

    /// <summary>The placeholder names, or null for an unnamed pattern.</summary>
    public IReadOnlyList<string>? Names => _names;

    public bool IsNamed => _names is not null;

    public int Count => _values.Length;

    public object this[int i] => _values[i];

    public object this[string name] => _values[IndexOf(name)];

    private int IndexOf(string name)
    {
        int i = _names is null ? -1 : Array.IndexOf(_names, name);
        return i >= 0 ? i : throw new KeyNotFoundException($"no placeholder \"{name}\"");
    }

    public long Long(int i) => Convert.ToInt64(_values[i], CultureInfo.InvariantCulture);
    public int Int(int i) => Convert.ToInt32(_values[i], CultureInfo.InvariantCulture);
    public double Double(int i) => Convert.ToDouble(_values[i], CultureInfo.InvariantCulture);
    public string Str(int i) => _values[i] as string ?? Convert.ToString(_values[i], CultureInfo.InvariantCulture)!;

    public long Long(string name) => Long(IndexOf(name));
    public int Int(string name) => Int(IndexOf(name));
    public double Double(string name) => Double(IndexOf(name));
    public string Str(string name) => Str(IndexOf(name));

    /// <summary>The values by name (named patterns), or by position as <c>"0"</c>, <c>"1"</c>, ...</summary>
    public Dictionary<string, object> ToDictionary()
    {
        var d = new Dictionary<string, object>();
        for (int i = 0; i < _values.Length; i++) d[_names?[i] ?? i.ToString(CultureInfo.InvariantCulture)] = _values[i];
        return d;
    }

    public void Deconstruct(out object a, out object b) => (a, b) = (_values[0], _values[1]);
    public void Deconstruct(out object a, out object b, out object c) => (a, b, c) = (_values[0], _values[1], _values[2]);
    public void Deconstruct(out object a, out object b, out object c, out object d) =>
        (a, b, c, d) = (_values[0], _values[1], _values[2], _values[3]);

    public IEnumerator<object> GetEnumerator() => ((IEnumerable<object>)_values).GetEnumerator();
    System.Collections.IEnumerator System.Collections.IEnumerable.GetEnumerator() => _values.GetEnumerator();

    object? IJsonValue.ToJson()
    {
        if (_names is null) return _values;
        var d = new OrderedDictionary<string, object?>();
        for (int i = 0; i < _values.Length; i++) d[_names[i]] = _values[i];
        return d;
    }

    public override string ToString() => Json.Encode(this);
}
