using System;
using System.Globalization;
using System.IO;

namespace Adv;

/// <summary>
/// Per-run context: logging, progress and watched values. Everything is gated on the verbosity:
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

    public Ctx(Invocation invocation, Emitter emitter)
    {
        Invocation = invocation;
        Emitter = emitter;
        Verbosity = invocation.Verbosity;
        Part = invocation.Part;
        IsSample = invocation.IsSample;
        LogsOn = emitter.LogsOn;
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
}
