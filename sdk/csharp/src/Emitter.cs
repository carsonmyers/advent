using System;
using System.Collections.Generic;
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

/// <summary>One declared view: its identity, metadata, mirror and dirty flags.</summary>
internal sealed class Slot
{
    public readonly string Id;
    public readonly string Kind;
    public readonly string IdJson;
    /// <summary><c>{"$adv":"patch","id":"…","ops":[</c></summary>
    public readonly string Prefix;
    public string? Title;
    public OrderedDictionary<string, object?>? Props;
    public Shadow Shadow;
    public bool Declared, DataDirty, DecoDirty;

    public Slot(string id, string kind, Shadow shadow)
    {
        Id = id;
        Kind = kind;
        Shadow = shadow;
        IdJson = Json.Quote(id);
        Prefix = "{\"$adv\":\"patch\",\"id\":" + IdJson + ",\"ops\":[";
    }
}

/// <summary>
/// The output side of the SDK: one shared emitter per run (the same rules as the Python SDK's
/// <c>_emit.py</c> and the Rust SDK's <c>emit.rs</c>).
/// <list type="bullet">
/// <item>Every message is one compact JSON line written to <see cref="Out"/>. The stream is
/// flushed at most every 50 ms when a message completes, and always at the end (answer/error),
/// never per line.</item>
/// <item>Consecutive patch ops for the same view are coalesced into one <c>patch</c> line (up to
/// 1024 ops). Any other message closes the open line first, so the order is exact.</item>
/// <item>Gating: <c>log</c>/<c>progress</c>/<c>value</c> at verbosity &gt;= 1 (in plain format logs
/// go to <see cref="Err"/> instead, and progress/values are dropped); <c>view</c>/<c>snapshot</c>/
/// <c>frame</c>/<c>layout</c> at &gt;= 2 (ndjson only); every <c>patch</c> at &gt;= 3. At verbosity 2
/// each view keeps a mirror (shadow) that every op updates; a data change re-sends a
/// <c>snapshot</c> at the next frame followed by one patch that re-applies the sticky decorations
/// (highlights, markers, pointers, annotations); a decoration-only change sends one patch that
/// clears the highlights and re-sends the current ones.</item>
/// <item>Views are declared lazily: the <c>view</c> + initial <c>snapshot</c> lines are written
/// right before the next output, so builder calls (<c>.Title()</c>, <c>.Palette()</c>) are free.</item>
/// <item>Progress is throttled to one message per 20 ms; the last suppressed one is sent at the
/// end, and <c>done &gt;= total</c> always goes out.</item>
/// <item>I/O errors (the companion closed the pipe) are swallowed and output stops.</item>
/// </list>
/// </summary>
public sealed class Emitter
{
    public const int ProtocolVersion = 1;
    /// <summary>The default <see cref="SdkName"/>.</summary>
    public const string DefaultSdkName = "csharp/0.1.0";

    /// <summary>
    /// The <c>sdk</c> field of the <c>hello</c> message. Guest languages that wrap this SDK
    /// (F#, VB.NET) set it before <see cref="Solution.Run"/>, e.g. to <c>"fsharp/0.1.0"</c>.
    /// </summary>
    public static string SdkName { get; set; } = DefaultSdkName;
    public const int MaxOpsPerLine = 1024;

    public static readonly TimeSpan FlushInterval = TimeSpan.FromMilliseconds(50);
    public static readonly TimeSpan ProgressInterval = TimeSpan.FromMilliseconds(20);

    private readonly Func<TimeSpan> _clock;
    private TimeSpan _lastFlush;
    private TimeSpan? _lastProgress;
    private string? _pendingProgress;
    private bool _broken;

    private readonly List<Slot> _slots = new();
    private readonly Dictionary<string, Slot> _byId = new();
    private bool _pendingDecl;
    private Slot? _openSlot;
    private readonly StringBuilder _ops = new();
    private int _opCount;

    public int Verbosity { get; }
    public bool Ndjson { get; }
    public TextWriter Out { get; }
    public TextWriter Err { get; }

    /// <summary>True when views and frames are emitted (ndjson and verbosity &gt;= 2).</summary>
    public bool ViewsOn { get; }
    /// <summary>True when every patch is emitted (ndjson and verbosity &gt;= 3).</summary>
    public bool PatchesOn { get; }
    /// <summary>True when logs are emitted (verbosity &gt;= 1, either format).</summary>
    public bool LogsOn => Verbosity >= 1;

    public Emitter(int verbosity, bool ndjson, TextWriter output, TextWriter error, Func<TimeSpan>? clock = null)
    {
        Verbosity = verbosity;
        Ndjson = ndjson;
        ViewsOn = ndjson && verbosity >= 2;
        PatchesOn = ndjson && verbosity >= 3;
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

    private void ClosePatch()
    {
        if (_openSlot is not { } s) return;
        _openSlot = null;
        Write(s.Prefix);
        Write(_ops.Append("]}\n").ToString());
        _ops.Clear();
        _opCount = 0;
    }

    private void Begin()
    {
        ClosePatch();
        if (_pendingDecl) DeclarePending();
    }

    /// <summary>Write one already-encoded JSON message line (ndjson only, no gating).</summary>
    public void WriteMsg(string json)
    {
        if (!Ndjson || _broken) return;
        Begin();
        Write(json + "\n");
        MaybeFlush();
    }

    /// <summary>Close the open patch line and flush now.</summary>
    public void Flush()
    {
        ClosePatch();
        FlushNow();
    }

    // ------------------------------------------------------------------ views (internal)

    private void DeclarePending()
    {
        _pendingDecl = false;
        foreach (var s in _slots)
        {
            if (s.Declared) continue;
            s.Declared = true;
            s.DataDirty = s.DecoDirty = false;
            var m = new JsonBuilder().Str("$adv", "view").Str("id", s.Id).Str("kind", s.Kind);
            if (s.Title is not null) m.Str("title", s.Title);
            if (s.Props is { Count: > 0 } p) m.Val("props", p);
            Write(m + "\n");
            if (s.Shadow.HasSnapshot) WriteSnapshot(s);
        }
    }

    private void WriteSnapshot(Slot s)
    {
        var sb = new StringBuilder("{\"$adv\":\"snapshot\",\"id\":");
        sb.Append(s.IdJson).Append(",\"data\":");
        s.Shadow.WriteData(sb);
        sb.Append("}\n");
        Write(sb.ToString());
        var ops = new List<string>();
        s.Shadow.Decorations(true, ops);
        WritePatchLine(s, ops);
    }

    private void WritePatchLine(Slot s, List<string> ops)
    {
        if (ops.Count == 0) return;
        // Respect the per-line limit here too (a big set of decorations).
        for (int i = 0; i < ops.Count; i += MaxOpsPerLine)
        {
            int n = Math.Min(MaxOpsPerLine, ops.Count - i);
            Write(s.Prefix + string.Join(",", ops.GetRange(i, n)) + "]}\n");
        }
    }

    private void SyncDirty()
    {
        Begin();
        foreach (var s in _slots)
        {
            if (!s.Declared || !(s.DataDirty || s.DecoDirty)) continue;
            bool data = s.DataDirty;
            s.DataDirty = s.DecoDirty = false;
            if (s.Shadow is CustomShadow c)
            {
                var pending = c.Pending;
                c.Pending = new List<string>();
                if (c.HasSnapshot && data) WriteSnapshot(s);
                WritePatchLine(s, pending);
                continue;
            }
            if (data) WriteSnapshot(s);
            else
            {
                var ops = new List<string>();
                s.Shadow.Decorations(false, ops);
                WritePatchLine(s, ops);
            }
        }
    }

    /// <summary>Declare (or re-declare) a view; null when views are off.</summary>
    internal Slot? Declare(string id, string kind, Shadow shadow)
    {
        if (!ViewsOn) return null;
        var s = new Slot(id, kind, shadow);
        if (_byId.TryGetValue(id, out var old))
        {
            if (_openSlot == old) ClosePatch();
            _slots[_slots.IndexOf(old)] = s;
        }
        else _slots.Add(s);
        _byId[id] = s;
        _pendingDecl = true;
        return s;
    }

    internal Slot? FindSlot(string id) => _byId.GetValueOrDefault(id);

    /// <summary>Title/props changed: re-declare (with a snapshot of the mirror) before the next output.</summary>
    internal void SetMeta(Slot s)
    {
        if (_openSlot == s) ClosePatch();
        s.Declared = false;
        _pendingDecl = true;
    }

    /// <summary>
    /// Start an op on <paramref name="s"/>: writes pending declarations first (so their snapshot
    /// predates the op). Returns true when the caller must send the op (<see cref="WriteOp"/>);
    /// otherwise it marks the slot dirty itself after updating the shadow.
    /// </summary>
    internal bool BeginOp(Slot s)
    {
        if (_pendingDecl)
        {
            ClosePatch();
            DeclarePending();
        }
        return PatchesOn;
    }

    /// <summary>Append one encoded op to the coalesced patch line of <paramref name="s"/>.</summary>
    internal void WriteOp(Slot s, string opJson)
    {
        if (_broken) return;
        if (_openSlot != s)
        {
            Begin();
            _openSlot = s;
        }
        if (_opCount > 0) _ops.Append(',');
        _ops.Append(opJson);
        if (++_opCount >= MaxOpsPerLine)
        {
            ClosePatch();
            MaybeFlush();
        }
    }

    /// <summary>Replace the view's whole state (explicit snapshot).</summary>
    internal void Replace(Slot s, Shadow shadow)
    {
        if (_openSlot == s) ClosePatch();
        s.Shadow = shadow;
        if (!s.Declared) return; // the pending declaration carries the new snapshot
        if (PatchesOn)
        {
            Begin();
            WriteSnapshot(s);
        }
        else s.DataDirty = true;
    }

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

    /// <summary>A timeline step: send the views changed since the last frame (verbosity 2), then <c>frame</c>.</summary>
    public void Frame(string? label = null)
    {
        if (!ViewsOn) return;
        SyncDirty();
        WriteMsg(label is null ? Head("frame") + "}" : Head("frame") + ",\"label\":" + Json.Quote(label) + "}");
    }

    /// <summary>A <c>layout</c> message; <paramref name="root"/> is a <see cref="LayoutNode"/> (or any JSON-able tree).</summary>
    public void Layout(object root)
    {
        if (ViewsOn) WriteMsg(Head("layout") + ",\"root\":" + Json.Encode(root) + "}");
    }

    /// <summary>End of the part: declare pending views, send changed views (no frame), and the last suppressed progress.</summary>
    public void Finish()
    {
        if (ViewsOn) SyncDirty();
        if (_pendingProgress is { } m)
        {
            _pendingProgress = null;
            WriteMsg(m);
        }
        ClosePatch();
    }

    public void Answer(string value)
    {
        if (Ndjson) WriteMsg(Head("answer") + ",\"value\":" + Json.Quote(value) + "}");
        else
        {
            ClosePatch();
            Write(value + "\n");
        }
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
