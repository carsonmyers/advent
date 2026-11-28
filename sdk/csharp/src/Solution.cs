using System;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text;
using System.Threading;

namespace Adv;

/// <summary>
/// The entry point of a solution:
/// <code>
/// using Adv;
///
/// Solution.Run(Part1, Part2);
///
/// static object Part1(Input input, Ctx ctx)
/// {
///     var lines = input.Lines();
///     ctx.Log($"{lines.Length} lines");
///     return lines.Length;
/// }
///
/// static object Part2(Input input, Ctx ctx) => throw new NotImplementedException();
/// </code>
/// </summary>
public static class Solution
{
    public const int ExitOk = 0;
    /// <summary>The part threw an exception or returned null.</summary>
    public const int ExitError = 1;
    /// <summary>Bad invocation: an invalid flag value or an unknown part.</summary>
    public const int ExitUsage = 2;
    /// <summary>The part threw <see cref="NotImplementedException"/> (or was not given).</summary>
    public const int ExitNotImplemented = 3;

    /// <summary>
    /// Stack size of the thread that runs the part (only reserved address space): 1 GiB on 64-bit,
    /// 256 MiB on 32-bit, because deep recursion is common in puzzle solutions.
    /// </summary>
    public static readonly int StackSize = Environment.Is64BitProcess ? 1 << 30 : 256 << 20;

    /// <summary>
    /// Run a solution: parse the invocation, read stdin, call the requested part on a big-stack
    /// thread, emit its answer, and exit the process.
    /// <list type="bullet">
    /// <item><c>--format ndjson</c> (the companion): <c>hello</c>, gated logs/values, then <c>answer</c>.</item>
    /// <item><c>--format plain</c> (default; manual runs): only the answer on stdout; logs go to
    /// stderr at verbosity &gt;= 1. <c>--year</c>/<c>--day</c> default to 0.</item>
    /// <item>Exit codes: 0 ok, 1 the part threw (or returned null), 2 bad flags / unknown part,
    /// 3 not implemented (<see cref="NotImplementedException"/>, or the part omitted).</item>
    /// </list>
    /// The answer is the result formatted with the invariant culture. Run also sets the invariant
    /// culture as the current culture, and replaces <see cref="Console.Out"/>/<see cref="Console.Error"/>
    /// with UTF-8 writers, so <c>Console.WriteLine</c> from a solution shows up as a log line.
    /// </summary>
    public static void Run(Func<Input, Ctx, object?>? part1, Func<Input, Ctx, object?>? part2 = null)
    {
        string[] argv = Environment.GetCommandLineArgs();
        Environment.Exit(Execute(argv.Length > 0 ? argv[1..] : argv, part1, part2));
    }

    /// <summary><see cref="Run"/> without the final <see cref="Environment.Exit"/>: returns the exit code.</summary>
    public static int Execute(string[] args, Func<Input, Ctx, object?>? part1, Func<Input, Ctx, object?>? part2 = null)
    {
        CultureInfo.DefaultThreadCurrentCulture = CultureInfo.InvariantCulture;
        CultureInfo.DefaultThreadCurrentUICulture = CultureInfo.InvariantCulture;
        CultureInfo.CurrentCulture = CultureInfo.InvariantCulture;

        var utf8 = new UTF8Encoding(false);
        var stdout = new StreamWriter(Console.OpenStandardOutput(), utf8, 1 << 16) { AutoFlush = false, NewLine = "\n" };
        var stderr = new StreamWriter(Console.OpenStandardError(), utf8, 1 << 12) { AutoFlush = true, NewLine = "\n" };
        Console.SetOut(stdout);
        Console.SetError(stderr);
        TextWriter output = Console.Out, error = Console.Error; // synchronized wrappers

        Invocation inv;
        try
        {
            inv = Invocation.Parse(args);
        }
        catch (InvocationException e)
        {
            error.WriteLine("adv: " + e.Message);
            return ExitUsage;
        }

        string text;
        try
        {
            using var stdin = Console.OpenStandardInput();
            using var ms = new MemoryStream();
            stdin.CopyTo(ms);
            text = new UTF8Encoding(false, false).GetString(ms.GetBuffer(), 0, (int)ms.Length);
        }
        catch (IOException e)
        {
            error.WriteLine("adv: reading stdin: " + e.Message);
            text = "";
        }
        if (text.StartsWith('﻿')) text = text[1..];

        int code = ExitError;
        void Worker() => code = RunWith(inv, text, part1, part2, output, error);

        Thread? t = null;
        foreach (int size in new[] { StackSize, 256 << 20, 64 << 20 })
        {
            try
            {
                t = new Thread(Worker, size) { Name = "solution", IsBackground = true };
                t.CurrentCulture = CultureInfo.InvariantCulture;
                t.Start();
                break;
            }
            catch (Exception e) when (e is OutOfMemoryException or ThreadStartException or ArgumentOutOfRangeException)
            {
                t = null;
            }
        }
        if (t is null) Worker();
        else t.Join();

        try { output.Flush(); } catch (IOException) { }
        try { error.Flush(); } catch (IOException) { }
        return code;
    }

    /// <summary>The testable core of <see cref="Run"/> (no argv, stdin or thread). Returns the exit code.</summary>
    public static int RunWith(Invocation inv, string text, Func<Input, Ctx, object?>? part1,
        Func<Input, Ctx, object?>? part2, TextWriter output, TextWriter error)
    {
        var em = new Emitter(inv.Verbosity, inv.Ndjson, output, error);
        em.Hello();
        var ctx = new Ctx(inv, em);
        int part = inv.Part;
        if (part != 1 && part != 2)
        {
            em.Finish();
            em.Error($"unknown part {part} (expected 1 or 2)");
            return ExitUsage;
        }
        var fn = part == 1 ? part1 : part2;
        if (fn is null)
        {
            em.Finish();
            em.Error($"part {part} is not implemented yet");
            return ExitNotImplemented;
        }
        object? result;
        try
        {
            result = fn(new Input(text), ctx);
        }
        catch (Exception raw)
        {
            var e = Unwrap(raw);
            em.Finish();
            if (e is NotImplementedException)
            {
                string detail = e.Message == new NotImplementedException().Message ? "" : ": " + e.Message;
                em.Error($"part {part} is not implemented yet{detail}{Where(e)}");
                return ExitNotImplemented;
            }
            try { error.Write(e.ToString() + "\n"); } catch (IOException) { }
            string msg = $"part {part} threw {e.GetType().Name}";
            if (!string.IsNullOrEmpty(e.Message)) msg += ": " + e.Message;
            em.Error(msg + Where(e));
            return ExitError;
        }
        if (result is null)
        {
            em.Finish();
            em.Error($"part {part} returned null (missing return?)");
            return ExitError;
        }
        em.Finish();
        em.Answer(Convert.ToString(result, CultureInfo.InvariantCulture) ?? "");
        return ExitOk;
    }

    private static Exception Unwrap(Exception e)
    {
        while (true)
        {
            if (e is TargetInvocationException { InnerException: { } inner }) e = inner;
            else if (e is AggregateException { InnerExceptions.Count: 1 } agg) e = agg.InnerExceptions[0];
            else return e;
        }
    }

    // " (at main.cs:12)": the innermost frame that has source information and is not the SDK's own
    // source (sdk/csharp/src), i.e. the user's code. No user frame: no location.
    private static string Where(Exception e)
    {
        try
        {
            foreach (var f in new StackTrace(e, true).GetFrames())
            {
                string? file = f.GetFileName();
                int line = f.GetFileLineNumber();
                if (!string.IsNullOrEmpty(file) && line > 0 && line != 0xFEEFEE && !IsSdkSource(file))
                    return $" (at {Path.GetFileName(file)}:{line})";
            }
        }
        catch (Exception) { }
        return "";
    }

    // The directory of this file as the compiler saw it, so it matches the PDB's paths.
    private static readonly string SdkSourceDir = SourceDir();

    private static string SourceDir([CallerFilePath] string path = "") =>
        Path.GetDirectoryName(path) ?? "";

    private static bool IsSdkSource(string file)
    {
        if (SdkSourceDir.Length == 0) return false;
        string dir = Path.GetDirectoryName(file) ?? "";
        return string.Equals(Path.TrimEndingDirectorySeparator(dir), Path.TrimEndingDirectorySeparator(SdkSourceDir),
            OperatingSystem.IsWindows() ? StringComparison.OrdinalIgnoreCase : StringComparison.Ordinal);
    }
}
