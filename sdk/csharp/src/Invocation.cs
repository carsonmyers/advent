using System;
using System.Collections.Generic;
using System.Globalization;

namespace Adv;

/// <summary>A flag has an invalid value (exit code 2).</summary>
public sealed class InvocationException : Exception
{
    public string Flag { get; }
    public string Value { get; }

    public InvocationException(string flag, string value)
        : base($"invalid value '{value}' for --{flag}")
    {
        Flag = flag;
        Value = value;
    }
}

/// <summary>
/// How a solution is invoked: flags with <c>ADV_*</c> env fallback. An exact port of
/// <c>crates/adv-protocol/src/invocation.rs</c>:
/// <list type="bullet">
/// <item><c>--flag value</c> or <c>--flag=value</c>; the last occurrence wins; a trailing
/// <c>--flag</c> with no value counts as absent; unknown flags are ignored.</item>
/// <item><c>ADV_&lt;FLAG&gt;</c> is the fallback; flags win.</item>
/// <item><c>--year</c>/<c>--day</c> default to 0 (unknown, for manual runs), <c>--part</c> to 1,
/// <c>--verbosity</c> to 0, <c>--format</c> to <c>plain</c>, <c>--input</c> to <c>real</c>,
/// <c>--event</c> to <c>aoc</c>.</item>
/// </list>
/// </summary>
public sealed record Invocation
{
    public string Event { get; init; } = "aoc";
    public uint Year { get; init; }
    public uint Day { get; init; }
    public int Part { get; init; } = 1;
    public int Verbosity { get; init; }
    /// <summary><c>"plain"</c> or <c>"ndjson"</c>.</summary>
    public string Format { get; init; } = "plain";
    /// <summary><c>"real"</c> or <c>"sample"</c>.</summary>
    public string Input { get; init; } = "real";

    public bool Ndjson => Format == "ndjson";
    public bool IsSample => Input == "sample";

    public string[] ToArgs() =>
    [
        "--event", Event, "--year", Year.ToString(CultureInfo.InvariantCulture),
        "--day", Day.ToString(CultureInfo.InvariantCulture),
        "--part", Part.ToString(CultureInfo.InvariantCulture),
        "--verbosity", Verbosity.ToString(CultureInfo.InvariantCulture),
        "--format", Format, "--input", Input,
    ];

    public Dictionary<string, string> ToEnv() => new()
    {
        ["ADV_EVENT"] = Event,
        ["ADV_YEAR"] = Year.ToString(CultureInfo.InvariantCulture),
        ["ADV_DAY"] = Day.ToString(CultureInfo.InvariantCulture),
        ["ADV_PART"] = Part.ToString(CultureInfo.InvariantCulture),
        ["ADV_VERBOSITY"] = Verbosity.ToString(CultureInfo.InvariantCulture),
        ["ADV_FORMAT"] = Format,
        ["ADV_INPUT"] = Input,
    };

    /// <summary>
    /// Parse <paramref name="args"/> (without the program name), with <paramref name="env"/>
    /// (default: the process environment) as the fallback.
    /// </summary>
    /// <exception cref="InvocationException">A flag has an invalid value.</exception>
    public static Invocation Parse(IReadOnlyList<string> args, Func<string, string?>? env = null)
    {
        env ??= Environment.GetEnvironmentVariable;

        string? Get(string flag)
        {
            string lng = "--" + flag, eq = lng + "=";
            string? found = null;
            for (int i = 0; i < args.Count; i++)
            {
                string a = args[i];
                if (a == lng)
                {
                    found = i + 1 < args.Count ? args[i + 1] : null;
                    i++;
                }
                else if (a.StartsWith(eq, StringComparison.Ordinal))
                {
                    found = a[eq.Length..];
                }
            }
            return found ?? env("ADV_" + flag.ToUpperInvariant());
        }

        var inv = new Invocation();
        if (Get("year") is { } y) inv = inv with { Year = (uint)Num("year", y, uint.MaxValue) };
        if (Get("day") is { } d) inv = inv with { Day = (uint)Num("day", d, uint.MaxValue) };
        if (Get("part") is { } p) inv = inv with { Part = (int)Num("part", p, 255) };
        if (Get("verbosity") is { } v) inv = inv with { Verbosity = (int)Num("verbosity", v, 255) };
        if (Get("format") is { } f)
        {
            if (f != "plain" && f != "ndjson") throw new InvocationException("format", f);
            inv = inv with { Format = f };
        }
        if (Get("input") is { } k)
        {
            if (k != "real" && k != "sample") throw new InvocationException("input", k);
            inv = inv with { Input = k };
        }
        if (Get("event") is { } e) inv = inv with { Event = e };
        return inv;
    }

    // Rust's `str::parse::<uN>` (after trimming): an optional leading '+', then ASCII digits only.
    private static ulong Num(string flag, string value, ulong max)
    {
        string s = value.Trim();
        string body = s.StartsWith('+') ? s[1..] : s;
        if (body.Length == 0) throw new InvocationException(flag, value);
        foreach (char c in body)
            if (c < '0' || c > '9') throw new InvocationException(flag, value);
        if (!ulong.TryParse(body, NumberStyles.None, CultureInfo.InvariantCulture, out ulong n) || n > max)
            throw new InvocationException(flag, value);
        return n;
    }
}
