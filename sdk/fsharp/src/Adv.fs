namespace Adv

open System

/// Raised when a part produced no answer: it returned `None`, `()` or `Error e`.
/// The C# SDK reports it as an `error` message (exit 1).
type NoAnswerException(message: string, inner: exn) =
    inherit Exception(message, inner)
    new(message: string) = NoAnswerException(message, null)

/// The F# face of the adv SDK. It is `[<AutoOpen>]`, so `open Adv` brings in `run`, `lines`,
/// `notImplemented` and the `Ctx` extensions next to the C# SDK's `Input`, `Ctx` and `Solution`.
///
/// ```fsharp
/// open Adv
///
/// let part1 (input: Input) (ctx: Ctx) =
///     let ls = lines input
///     ctx.Logf "%d lines" ls.Length
///     ls.Length
///
/// let part2 (input: Input) (ctx: Ctx) : int = notImplemented ()
///
/// run part1 part2
/// ```
[<AutoOpen>]
module FSharp =

    /// The F# layer's version; `run` / `execute` name the SDK `fsharp/<Version>` in `hello`.
    [<Literal>]
    let Version = "0.1.0"

    /// The SDK name sent in `hello` (set on the host's `Emitter.SdkName` by `run`, `run1`, `execute`).
    [<Literal>]
    let SdkName = "fsharp/" + Version

    /// Marks a part as not written yet: the SDK reports "part N is not implemented yet" and exits 3.
    /// Its result type is generic, so it fits any part: `let part2 _ _ : int = notImplemented ()`.
    let inline notImplemented () : 'a = raise (NotImplementedException())

    /// `notImplemented` with a note: "part 2 is not implemented yet: <msg>" (exit 3).
    let inline todo (msg: string) : 'a = raise (NotImplementedException msg)

    /// The input's lines (KIT.md `lines`): split on `\n`, one trailing `\r` stripped from each,
    /// trailing empty lines dropped. `""` gives `[||]`.
    let lines (input: Input) : string[] = input.Lines()

    /// The raw input text (exactly stdin, UTF-8, BOM removed).
    let text (input: Input) : string = input.Text

    let private resultDef = typedefof<Result<int, int>>

    /// Turns a part's F# result into what the C# SDK expects (an object it formats with the
    /// invariant culture). `Ok v` and `Some v` are unwrapped (recursively); `Error e`, `None` and
    /// `()` raise NoAnswerException (an `Error` holding an exception re-raises that exception).
    let rec private answerOf (declared: Type) (value: obj) : obj =
        if isNull value then
            if declared = typeof<unit> then
                raise (NoAnswerException("returned () (missing result?)"))
            elif declared.IsGenericType && declared.GetGenericTypeDefinition() = typedefof<option<int>> then
                raise (NoAnswerException("returned None"))
            else
                raise (NoAnswerException("returned null (missing result?)"))
        else
            let t = value.GetType()
            if t.IsGenericType && t.GetGenericTypeDefinition() = typedefof<option<int>> then
                answerOf (t.GetGenericArguments().[0]) (t.GetProperty("Value").GetValue value)
            elif t.IsGenericType && t.GetGenericTypeDefinition() = typedefof<voption<int>> then
                if t.GetProperty("IsNone").GetValue value :?> bool then
                    raise (NoAnswerException("returned ValueNone"))
                answerOf (t.GetGenericArguments().[0]) (t.GetProperty("Value").GetValue value)
            elif t.IsGenericType && t.GetGenericTypeDefinition() = resultDef then
                let args = t.GetGenericArguments()
                if t.GetProperty("IsOk").GetValue value :?> bool then
                    answerOf args.[0] (t.GetProperty("ResultValue").GetValue value)
                else
                    match t.GetProperty("ErrorValue").GetValue value with
                    | :? exn as e -> raise e
                    | e -> raise (NoAnswerException(sprintf "returned Error %s" (string e)))
            else
                value

    /// Wraps an F# part function as the delegate the C# SDK takes.
    let toPart (f: Input -> Ctx -> 'a) : Func<Input, Ctx, obj> =
        Func<Input, Ctx, obj>(fun input ctx -> answerOf typeof<'a> (box (f input ctx)))

    /// Runs a solution and exits the process: parses the invocation, reads stdin, calls the
    /// requested part on a 1 GiB-stack thread and emits its answer (see sdk/csharp/GUIDE.md).
    /// A part may return any value (an int, int64, bigint, string, ...), or `Some v` / `Ok v`.
    /// An exception (`failwith`, `invalidArg`, F# `exception` types, ...), `Error e`, `None` or
    /// `()` is reported as an `error` (exit 1); `notImplemented ()` exits 3; a bad flag exits 2.
    let run (part1: Input -> Ctx -> 'a) (part2: Input -> Ctx -> 'b) : unit =
        Emitter.SdkName <- SdkName
        Solution.Run(toPart part1, toPart part2)

    /// `run` for a solution whose part 2 does not exist yet (part 2 exits 3).
    let run1 (part1: Input -> Ctx -> 'a) : unit =
        Emitter.SdkName <- SdkName
        Solution.Run(toPart part1, null)

    /// `run` without the final exit: takes the arguments, returns the exit code.
    let execute (args: string[]) (part1: Input -> Ctx -> 'a) (part2: Input -> Ctx -> 'b) : int =
        Emitter.SdkName <- SdkName
        Solution.Execute(args, toPart part1, toPart part2)

    /// The testable core (no argv, stdin or thread): runs one invocation against `text`, writing
    /// the protocol to `output` and diagnostics to `error`. Returns the exit code.
    let runWith
        (inv: Invocation)
        (text: string)
        (part1: Input -> Ctx -> 'a)
        (part2: Input -> Ctx -> 'b)
        (output: IO.TextWriter)
        (error: IO.TextWriter)
        : int =
        Solution.RunWith(inv, text, toPart part1, toPart part2, output, error)

    type Ctx with
        /// printf-style `Log` (info): `ctx.Logf "lines=%d" n`. Sent at verbosity >= 1. The string
        /// is formatted even when logs are off; guard hot loops with `if ctx.LogsOn then ...`.
        member ctx.Logf(format: Printf.StringFormat<'T, unit>) : 'T =
            Printf.kprintf (fun s -> ctx.Log(s)) format

        /// printf-style debug-level log.
        member ctx.Debugf(format: Printf.StringFormat<'T, unit>) : 'T =
            Printf.kprintf (fun s -> ctx.Debug(s)) format

        /// printf-style warn-level log.
        member ctx.Warnf(format: Printf.StringFormat<'T, unit>) : 'T =
            Printf.kprintf (fun s -> ctx.Warn(s)) format
