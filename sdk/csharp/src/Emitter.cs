using System;
using System.Diagnostics;
using System.IO;
using System.Text;

namespace Adv;

/// <summary>Log levels of the <c>log</c> message.</summary>
public enum LogLevel
{
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

/// <summary>
/// The output side of the SDK: one shared emitter per run (the same rules as the Python SDK's
/// <c>_emit.py</c>).
/// <list type="bullet">
/// <item>Every message is one compact JSON line written to <see cref="Out"/>. The stream is
/// flushed at most every 50 ms when a message completes, and always at the end (answer/error),
/// never per line.</item>
/// <item>Gating: <c>log</c>/<c>progress</c>/<c>value</c> at verbosity &gt;= 1 (ndjson); in plain
/// format logs go to <see cref="Err"/> instead, and progress/values are dropped.</item>
/// <item>Progress is throttled to one message per 20 ms; the last suppressed one is sent at the
/// end, and <c>done &gt;= total</c> always goes out.</item>
/// <item>I/O errors (the companion closed the pipe) are swallowed and output stops.</item>
/// </list>
/// </summary>
public sealed class Emitter
{
    public const int ProtocolVersion = 1;
    public const string SdkName = "csharp/0.1.0";

    public static readonly TimeSpan FlushInterval = TimeSpan.FromMilliseconds(50);
    public static readonly TimeSpan ProgressInterval = TimeSpan.FromMilliseconds(20);

    private readonly Func<TimeSpan> _clock;
    private TimeSpan _lastFlush;
    private TimeSpan? _lastProgress;
    private string? _pendingProgress;
    private bool _broken;

    public int Verbosity { get; }
    public bool Ndjson { get; }
    public TextWriter Out { get; }
    public TextWriter Err { get; }

    /// <summary>True when views and frames are emitted (ndjson and verbosity &gt;= 2).</summary>
    public bool ViewsOn => Ndjson && Verbosity >= 2;
    /// <summary>True when every patch is emitted (ndjson and verbosity &gt;= 3).</summary>
    public bool PatchesOn => Ndjson && Verbosity >= 3;
    /// <summary>True when logs are emitted (verbosity &gt;= 1, either format).</summary>
    public bool LogsOn => Verbosity >= 1;

    public Emitter(int verbosity, bool ndjson, TextWriter output, TextWriter error, Func<TimeSpan>? clock = null)
    {
        Verbosity = verbosity;
        Ndjson = ndjson;
        Out = output;
        Err = error;
        if (clock is null)
        {
            var sw = Stopwatch.StartNew();
            clock = () => sw.Elapsed;
        }
        _clock = clock;
        _lastFlush = _clock();
    }

    // ------------------------------------------------------------------ raw output

    private void Write(string s)
    {
        if (_broken) return;
        try { Out.Write(s); }
        catch (Exception e) when (e is IOException or ObjectDisposedException) { _broken = true; }
    }

    public void FlushNow()
    {
        _lastFlush = _clock();
        if (_broken) return;
        try { Out.Flush(); }
        catch (Exception e) when (e is IOException or ObjectDisposedException) { _broken = true; }
    }

    private void MaybeFlush()
    {
        if (_clock() - _lastFlush >= FlushInterval) FlushNow();
    }

    /// <summary>Write one already-encoded JSON message line (ndjson only, no gating).</summary>
    public void WriteMsg(string json)
    {
        if (!Ndjson) return;
        Write(json + "\n");
        MaybeFlush();
    }

    public void Flush() => FlushNow();

    // ------------------------------------------------------------------ messages

    private static string Head(string kind) => "{\"$adv\":\"" + kind + "\"";

    public void Hello() =>
        WriteMsg(Head("hello") + ",\"protocol\":" + ProtocolVersion + ",\"sdk\":" + Json.Quote(SdkName) + "}");

    /// <summary>Write a raw protocol message (ndjson only, no gating), e.g. a dictionary with a <c>$adv</c> key.</summary>
    public void Send(object message) => WriteMsg(Json.Encode(message));

    public static string LevelName(LogLevel level) => level switch
    {
        LogLevel.Trace => "trace",
        LogLevel.Debug => "debug",
        LogLevel.Warn => "warn",
        LogLevel.Error => "error",
        _ => "info",
    };

    public void Log(LogLevel level, string msg)
    {
        if (Verbosity < 1) return;
        if (Ndjson)
        {
            WriteMsg(Head("log") + ",\"level\":\"" + LevelName(level) + "\",\"msg\":" + Json.Quote(msg) + "}");
            return;
        }
        string prefix = level == LogLevel.Info ? "" : "[" + LevelName(level) + "] ";
        try { Err.Write(prefix + msg + "\n"); }
        catch (Exception e) when (e is IOException or ObjectDisposedException) { }
    }

    public void Progress(long done, long? total = null, string? label = null)
    {
        if (Verbosity < 1 || !Ndjson) return;
        var sb = new StringBuilder(Head("progress"));
        sb.Append(",\"done\":").Append(done);
        if (total is { } t) sb.Append(",\"total\":").Append(t);
        if (label is not null) sb.Append(",\"label\":").Append(Json.Quote(label));
        sb.Append('}');
        string m = sb.ToString();
        var now = _clock();
        bool last = total is { } tt && done >= tt;
        if (!last && _lastProgress is { } lp && now - lp < ProgressInterval)
        {
            _pendingProgress = m;
            return;
        }
        _lastProgress = now;
        _pendingProgress = null;
        WriteMsg(m);
    }

    public void Value(string name, object? value)
    {
        if (Verbosity >= 1 && Ndjson)
            WriteMsg(Head("value") + ",\"name\":" + Json.Quote(name) + ",\"value\":" + Json.Encode(value) + "}");
    }

    /// <summary>End of the part: send the last suppressed progress message.</summary>
    public void Finish()
    {
        if (_pendingProgress is { } m)
        {
            _pendingProgress = null;
            WriteMsg(m);
        }
    }

    public void Answer(string value)
    {
        if (Ndjson) WriteMsg(Head("answer") + ",\"value\":" + Json.Quote(value) + "}");
        else Write(value + "\n");
        FlushNow();
    }

    /// <summary>An <c>error</c> message (ndjson), and <c>error: msg</c> on stderr (both formats).</summary>
    public void Error(string msg)
    {
        WriteMsg(Head("error") + ",\"msg\":" + Json.Quote(msg) + "}");
        FlushNow();
        try
        {
            Err.Write("error: " + msg + "\n");
            Err.Flush();
        }
        catch (Exception e) when (e is IOException or ObjectDisposedException) { }
    }
}
