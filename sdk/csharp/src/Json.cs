using System;
using System.Collections;
using System.Diagnostics.CodeAnalysis;
using System.Globalization;
using System.Reflection;
using System.IO;
using System.Numerics;
using System.Runtime.CompilerServices;
using System.Text;
using System.Text.Encodings.Web;
using System.Text.Json;
using System.Text.Json.Nodes;

namespace Adv;

/// <summary>A value that knows its own JSON form (returned value is encoded by <see cref="Json"/>).</summary>
public interface IJsonValue
{
    object? ToJson();
}

/// <summary>
/// Already-encoded JSON, written as is by <see cref="Json"/> (e.g. a custom view's op built by hand).
/// The text must be one valid JSON value; it is not checked.
/// </summary>
public sealed class RawJson(string json)
{
    public string Text { get; } = json;
    public override string ToString() => Text;
}

/// <summary>
/// A small builder for one JSON object, written straight into a buffer (no intermediate
/// dictionary): <c>new JsonBuilder().Str("op", "set").Int("x", 1).ToString()</c>. Used for view ops
/// and snapshots; keys are written as given (they must be distinct).
/// </summary>
public sealed class JsonBuilder
{
    private readonly StringBuilder _sb = new("{");
    private bool _first = true;

    private StringBuilder Key(string key)
    {
        if (!_first) _sb.Append(',');
        _first = false;
        Json.WriteString(_sb, key);
        return _sb.Append(':');
    }

    public JsonBuilder Str(string key, string value) { Json.WriteString(Key(key), value); return this; }
    public JsonBuilder Int(string key, long value) { Key(key).Append(value.ToString(CultureInfo.InvariantCulture)); return this; }
    public JsonBuilder Num(string key, double value) { Json.Write(Key(key), value); return this; }
    public JsonBuilder Bool(string key, bool value) { Key(key).Append(value ? "true" : "false"); return this; }
    /// <summary>Any value <see cref="Json.Encode"/> accepts.</summary>
    public JsonBuilder Val(string key, object? value) { Json.Write(Key(key), value); return this; }
    /// <summary>Already-encoded JSON.</summary>
    public JsonBuilder Raw(string key, string json) { Key(key).Append(json); return this; }
    /// <summary>Write the value with <paramref name="write"/> into the underlying buffer.</summary>
    public JsonBuilder With(string key, Action<StringBuilder> write) { write(Key(key)); return this; }

    public override string ToString() => _sb.ToString() + "}";
}

/// <summary>
/// The compact JSON encoder used for every protocol message: one line, no whitespace, non-ASCII
/// written as is (the output stream is UTF-8), only <c>"</c>, <c>\</c> and control characters
/// escaped. Hand-rolled (no reflection), so it works under trimming/AOT.
/// </summary>
/// <remarks>
/// Encodes: null; string, char; bool; every integer type, <see cref="BigInteger"/>, decimal;
/// float/double (NaN and infinities become null); enums (as their name); <see cref="IJsonValue"/>;
/// <see cref="JsonNode"/> and <see cref="JsonElement"/>; <see cref="IDictionary"/> (keys are
/// stringified); tuples (<see cref="ITuple"/>) and <see cref="IEnumerable"/> as arrays. Anything
/// else becomes its invariant-culture string.
/// </remarks>
public static class Json
{
    private static readonly JsonWriterOptions RawOptions = new()
    {
        Encoder = JavaScriptEncoder.UnsafeRelaxedJsonEscaping,
        Indented = false,
    };

    private static string Raw(Action<Utf8JsonWriter> write)
    {
        using var ms = new MemoryStream();
        using (var w = new Utf8JsonWriter(ms, RawOptions)) write(w);
        return Encoding.UTF8.GetString(ms.ToArray());
    }

    public static string Encode(object? value)
    {
        var sb = new StringBuilder();
        Write(sb, value, 0);
        return sb.ToString();
    }

    /// <summary>A JSON string literal, quotes included.</summary>
    public static string Quote(string s)
    {
        var sb = new StringBuilder(s.Length + 2);
        WriteString(sb, s);
        return sb.ToString();
    }

    public static void WriteString(StringBuilder sb, string s)
    {
        sb.Append('"');
        int start = 0;
        for (int i = 0; i < s.Length; i++)
        {
            char c = s[i];
            if (c >= 0x20 && c != '"' && c != '\\') continue;
            sb.Append(s, start, i - start);
            start = i + 1;
            switch (c)
            {
                case '"': sb.Append("\\\""); break;
                case '\\': sb.Append("\\\\"); break;
                case '\n': sb.Append("\\n"); break;
                case '\r': sb.Append("\\r"); break;
                case '\t': sb.Append("\\t"); break;
                case '\b': sb.Append("\\b"); break;
                case '\f': sb.Append("\\f"); break;
                default: sb.Append("\\u").Append(((int)c).ToString("x4", CultureInfo.InvariantCulture)); break;
            }
        }
        sb.Append(s, start, s.Length - start);
        sb.Append('"');
    }

    public static void Write(StringBuilder sb, object? value) => Write(sb, value, 0);

    private static void Write(StringBuilder sb, object? value, int depth)
    {
        if (depth > 256) throw new InvalidOperationException("JSON value nested too deeply (a cycle?)");
        var inv = CultureInfo.InvariantCulture;
        switch (value)
        {
            case null: sb.Append("null"); return;
            case string s: WriteString(sb, s); return;
            case RawJson r: sb.Append(r.Text); return;
            case JsonBuilder o: sb.Append(o.ToString()); return;
            case char c: WriteString(sb, c.ToString()); return;
            case bool b: sb.Append(b ? "true" : "false"); return;
            case int or long or short or sbyte or byte or ushort or uint or ulong or nint or nuint
                or Int128 or UInt128 or BigInteger or decimal:
                sb.Append(((IFormattable)value).ToString(null, inv)); return;
            case double d: WriteDouble(sb, d); return;
            case float f: WriteDouble(sb, f); return;
            case Half h: WriteDouble(sb, (double)h); return;
            case Enum e: WriteString(sb, e.ToString()); return;
            case IJsonValue j: Write(sb, j.ToJson(), depth + 1); return;
            case JsonNode n: sb.Append(Raw(w => n.WriteTo(w))); return;
            case JsonElement el:
                sb.Append(el.ValueKind == JsonValueKind.Undefined ? "null" : Raw(el.WriteTo)); return;
            case IDictionary dict:
            {
                sb.Append('{');
                bool first = true;
                foreach (DictionaryEntry kv in dict)
                {
                    if (!first) sb.Append(',');
                    first = false;
                    WriteString(sb, Convert.ToString(kv.Key, inv) ?? "");
                    sb.Append(':');
                    Write(sb, kv.Value, depth + 1);
                }
                sb.Append('}');
                return;
            }
            case IEnumerable gd when IsGenericDictionary(gd.GetType()):
            {
                // IDictionary<K,V> / IReadOnlyDictionary<K,V> without the non-generic IDictionary
                // (F# Map and dict, ImmutableDictionary, ...): an object, in iteration order.
                sb.Append('{');
                bool first = true;
                foreach (object? item in gd)
                {
                    if (item is null) continue;
                    var kvp = KvpProps(item.GetType());
                    if (!first) sb.Append(',');
                    first = false;
                    WriteString(sb, Convert.ToString(kvp.Key.GetValue(item), inv) ?? "");
                    sb.Append(':');
                    Write(sb, kvp.Value.GetValue(item), depth + 1);
                }
                sb.Append('}');
                return;
            }
            case ITuple t:
            {
                sb.Append('[');
                for (int i = 0; i < t.Length; i++)
                {
                    if (i > 0) sb.Append(',');
                    Write(sb, t[i], depth + 1);
                }
                sb.Append(']');
                return;
            }
            case IEnumerable seq:
            {
                sb.Append('[');
                bool first = true;
                foreach (object? x in seq)
                {
                    if (!first) sb.Append(',');
                    first = false;
                    Write(sb, x, depth + 1);
                }
                sb.Append(']');
                return;
            }
            default:
                WriteString(sb, Convert.ToString(value, inv) ?? ""); return;
        }
    }

    // Whether a type implements IDictionary<K,V> or IReadOnlyDictionary<K,V>; cached per type.
    private static readonly System.Collections.Concurrent.ConcurrentDictionary<Type, bool> DictTypes = new();

    // The Key/Value properties of a boxed KeyValuePair<K,V> item type; cached per type.
    private static readonly System.Collections.Concurrent.ConcurrentDictionary<Type, (PropertyInfo Key, PropertyInfo Value)> KvpTypes = new();

    [UnconditionalSuppressMessage("Trimming", "IL2070", Justification = "Only the interface list of a live object's type is read.")]
    private static bool IsGenericDictionary(Type type) =>
        DictTypes.GetOrAdd(type, static t =>
        {
            if (t == typeof(string) || t.IsArray) return false;
            foreach (var i in t.GetInterfaces())
            {
                if (!i.IsGenericType) continue;
                var def = i.GetGenericTypeDefinition();
                if (def == typeof(System.Collections.Generic.IDictionary<,>) || def == typeof(System.Collections.Generic.IReadOnlyDictionary<,>)) return true;
            }
            return false;
        });

    [UnconditionalSuppressMessage("Trimming", "IL2070", Justification = "KeyValuePair<,>.Key/Value are public properties of a type in use.")]
    private static (PropertyInfo Key, PropertyInfo Value) KvpProps(Type t) =>
        KvpTypes.GetOrAdd(t, static t => (t.GetProperty("Key")!, t.GetProperty("Value")!));

    private static void WriteDouble(StringBuilder sb, double d)
    {
        if (double.IsFinite(d)) sb.Append(d.ToString("R", CultureInfo.InvariantCulture));
        else sb.Append("null");
    }
}
