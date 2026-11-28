%% @doc adv: the Erlang SDK for adv puzzle solutions (OTP 27+, standard library only).
%%
%% A solution is an escript whose `main/1' calls {@link run/3}:
%% ```
%% main(Args) -> adv:run(Args, fun part1/2, fun part2/2).
%%
%% part1(Input, Ctx) ->
%%     Lines = adv:lines(Input),
%%     adv:log(Ctx, "~b lines", [length(Lines)]),
%%     length(Lines).
%% '''
%% The SDK speaks the protocol of `crates/adv-protocol/GUIDE.md': it parses the flags and `ADV_*'
%% env ({@link adv_invocation}), reads all of stdin (UTF-8, as a binary), calls the requested
%% part with `(Input, Ctx)' and prints the result as the answer. In `ndjson' format it sends
%% `hello' first and `answer' last; in `plain' format (manual runs) it prints only the answer.
%%
%% Exit codes: 0 ok; 1 the part raised, threw or exited (or returned `ok', `undefined' or `nil':
%% a missing result); 2 bad flags or an unknown part; 3 not implemented
%% ({@link not_implemented/0}, `erlang:error(not_implemented)', or a part given as `undefined').
%%
%% Guests (Elixir, Gleam) call {@link run/4} with `#{sdk => <<"elixir/0.1.0">>}' so `hello'
%% names them.
-module(adv).

-compile({no_auto_import, [error/2, error/3]}).

-export([run/2, run/3, run/4, run_with/5]).
-export([log/2, log/3, trace/2, trace/3, debug/2, debug/3, info/2, info/3,
         warn/2, warn/3, error/2, error/3,
         value/3, progress/2, progress/3, progress/4, send/2,
         verbosity/1, part/1, is_sample/1, invocation/1]).
-export([lines/1, not_implemented/0, not_implemented/1, sdk_name/0, version/0]).

-export_type([ctx/0, part_fun/0]).

-define(VERSION, <<"0.1.0">>).
-define(SDK_NAME, <<"erlang/0.1.0">>).

-define(EXIT_OK, 0).
-define(EXIT_ERROR, 1).
-define(EXIT_USAGE, 2).
-define(EXIT_NOT_IMPLEMENTED, 3).

-type ctx() :: adv_emit:emitter().
%% The context passed to a part: an opaque map (logging, values, progress, verbosity).
-type part_fun() :: fun((binary(), ctx()) -> term()) | undefined.

%% ---------------------------------------------------------------------------- run

%% @doc Run a solution that only has part 1 (part 2 reports "not implemented").
-spec run([string() | binary()], part_fun()) -> no_return().
run(Args, Part1) ->
    run(Args, Part1, undefined, #{}).

%% @equiv run(Args, Part1, Part2, #{})
-spec run([string() | binary()], part_fun(), part_fun()) -> no_return().
run(Args, Part1, Part2) ->
    run(Args, Part1, Part2, #{}).

%% @doc Parse `Args' (escript's `main/1' argument), read stdin, run the requested part, emit
%% its answer and halt the VM with the exit code.
%%
%% Options: `sdk' (binary, the name sent in `hello'; guests set `<<"elixir/0.1.0">>' etc.).
-spec run([string() | binary()], part_fun(), part_fun(), map()) -> no_return().
run(Args, Part1, Part2, Opts) ->
    adv_emit:setup_streams(),
    case adv_invocation:parse(Args) of
        {error, Msg} ->
            adv_emit:write_err([<<"adv: ">>, Msg, $\n]),
            halt(?EXIT_USAGE);
        {ok, Inv} ->
            Input = read_stdin(),
            Code = run_with(Inv, Input, Part1, Part2, Opts),
            halt(Code)
    end.

%% @doc The testable core of {@link run/4}: no argv, stdin or halt. Returns the exit code.
-spec run_with(adv_invocation:invocation(), binary(), part_fun(), part_fun(), map()) ->
    non_neg_integer().
run_with(Inv, Input, Part1, Part2, Opts) ->
    #{verbosity := V, format := F, part := Part} = Inv,
    Sdk = adv_emit:to_text(maps:get(sdk, Opts, ?SDK_NAME)),
    Ctx = adv_emit:new(V, F =:= ndjson, Sdk, #{'$adv_ctx' => true, invocation => Inv}),
    adv_emit:hello(Ctx),
    PartS = integer_to_binary(Part),
    Fun = case Part of
        1 -> {ok, Part1};
        2 -> {ok, Part2};
        _ -> unknown
    end,
    case Fun of
        unknown ->
            fail(Ctx, ?EXIT_USAGE, [<<"unknown part ">>, PartS, <<" (expected 1 or 2)">>]);
        {ok, undefined} ->
            fail(Ctx, ?EXIT_NOT_IMPLEMENTED, [<<"part ">>, PartS, <<" is not implemented yet">>]);
        {ok, Fn} when is_function(Fn, 2) ->
            call(Ctx, PartS, Fn, Input);
        {ok, Fn} when is_function(Fn, 1) ->
            call(Ctx, PartS, fun(I, _) -> Fn(I) end, Input);
        {ok, Other} ->
            fail(Ctx, ?EXIT_USAGE, [<<"part ">>, PartS, <<" is not a fun/2: ">>,
                                    adv_emit:to_text(Other)])
    end.

call(Ctx, PartS, Fn, Input) ->
    try Fn(Input, Ctx) of
        Missing when Missing =:= ok; Missing =:= undefined; Missing =:= nil ->
            fail(Ctx, ?EXIT_ERROR, [<<"part ">>, PartS, <<" returned ">>, atom_to_binary(Missing),
                                    <<" (missing result?)">>]);
        Result ->
            adv_emit:finish(Ctx),
            adv_emit:answer(Ctx, adv_emit:to_text(Result)),
            ?EXIT_OK
    catch
        error:{adv_not_implemented, Detail} ->
            fail(Ctx, ?EXIT_NOT_IMPLEMENTED,
                 [<<"part ">>, PartS, <<" is not implemented yet">>, Detail]);
        error:not_implemented ->
            fail(Ctx, ?EXIT_NOT_IMPLEMENTED, [<<"part ">>, PartS, <<" is not implemented yet">>]);
        Class:Reason:Stack ->
            adv_emit:finish(Ctx),
            report_stack(Class, Reason, Stack),
            fail(Ctx, ?EXIT_ERROR, [<<"part ">>, PartS, <<" raised ">>, describe(Class, Reason),
                                    where(Stack)])
    end.

fail(Ctx, Code, Msg) ->
    adv_emit:finish(Ctx),
    adv_emit:error(Ctx, iolist_to_binary(Msg)),
    Code.

%% "error: probe failure", "throw: {oops,1}", or an Elixir exception's message.
describe(Class, Reason) ->
    Text = case Reason of
        #{'__exception__' := true, '__struct__' := Mod} ->
            try
                Name = case atom_to_binary(Mod) of
                    <<"Elixir.", N/binary>> -> N;
                    N -> N
                end,
                [Name, <<": ">>, adv_emit:to_text(Mod:message(Reason))]
            catch
                _:_ -> adv_emit:to_text(Reason)
            end;
        _ ->
            adv_emit:to_text(Reason)
    end,
    [atom_to_binary(Class), <<": ">>, Text].

where([{_M, _F, _A, Info} | _]) ->
    case {proplists:get_value(file, Info), proplists:get_value(line, Info)} of
        {File, Line} when is_list(File), is_integer(Line) ->
            [<<" (at ">>, filename:basename(File), $:, integer_to_binary(Line), $)];
        _ ->
            <<>>
    end;
where(_) ->
    <<>>.

report_stack(Class, Reason, Stack) ->
    try
        Text = erl_error:format_exception(Class, Reason, lists:sublist(Stack, 40)),
        adv_emit:write_err([unicode:characters_to_binary(Text), $\n])
    catch
        _:_ -> ok
    end.

read_stdin() ->
    Data = read_all(standard_io, []),
    case Data of
        <<16#EF, 16#BB, 16#BF, Rest/binary>> -> Rest;     % UTF-8 BOM
        _ -> Data
    end.

read_all(Dev, Acc) ->
    case file:read(Dev, 1 bsl 20) of
        {ok, Chunk} -> read_all(Dev, [Chunk | Acc]);
        eof -> iolist_to_binary(lists:reverse(Acc));
        {error, Reason} ->
            adv_emit:write_err(io_lib:format("adv: reading stdin: ~tp~n", [Reason])),
            iolist_to_binary(lists:reverse(Acc))
    end.

%% ---------------------------------------------------------------------------- ctx

%% @doc Log at info level. `Msg' is a binary, a string, or any term (written as `~0tp').
-spec log(ctx(), term()) -> ok.
log(Ctx, Msg) -> emit_log(Ctx, info, Msg).

%% @doc Log `io_lib:format(Fmt, Args)' at info level: `adv:log(Ctx, "~b lines", [N])'.
-spec log(ctx(), io:format(), [term()]) -> ok.
log(Ctx, Fmt, Args) -> emit_log(Ctx, info, Fmt, Args).

trace(Ctx, Msg) -> emit_log(Ctx, trace, Msg).
trace(Ctx, Fmt, Args) -> emit_log(Ctx, trace, Fmt, Args).
debug(Ctx, Msg) -> emit_log(Ctx, debug, Msg).
debug(Ctx, Fmt, Args) -> emit_log(Ctx, debug, Fmt, Args).
info(Ctx, Msg) -> emit_log(Ctx, info, Msg).
info(Ctx, Fmt, Args) -> emit_log(Ctx, info, Fmt, Args).
warn(Ctx, Msg) -> emit_log(Ctx, warn, Msg).
warn(Ctx, Fmt, Args) -> emit_log(Ctx, warn, Fmt, Args).
error(Ctx, Msg) -> emit_log(Ctx, error, Msg).
error(Ctx, Fmt, Args) -> emit_log(Ctx, error, Fmt, Args).

emit_log(#{log_on := true} = Ctx, Level, Msg) ->
    adv_emit:log(Ctx, Level, adv_emit:to_text(Msg));
emit_log(_, _, _) ->
    ok.

emit_log(#{log_on := true} = Ctx, Level, Fmt, Args) ->
    adv_emit:log(Ctx, Level, unicode:characters_to_binary(io_lib:format(Fmt, Args)));
emit_log(_, _, _, _) ->
    ok.

%% @doc A named watched value. `Value' is any JSON-able term: numbers, binaries (strings),
%% `true'/`false'/`null', other atoms (as strings), lists (arrays) and maps (objects). Terms
%% JSON cannot express (tuples, pids) are sent as their `~p' text. Strings given as charlists
%% are lists of integers: pass binaries for text.
-spec value(ctx(), atom() | binary() | string(), term()) -> ok.
value(#{log_on := true} = Ctx, Name, Value) ->
    adv_emit:value(Ctx, adv_emit:to_text(Name), Value);
value(_, _, _) ->
    ok.

%% @doc Progress: `Done' steps so far (throttled to one message per 20 ms).
progress(Ctx, Done) -> progress(Ctx, Done, undefined, undefined).

%% @doc Progress: `Done' of `Total' (`done >= total' is always sent).
progress(Ctx, Done, Total) -> progress(Ctx, Done, Total, undefined).

%% @doc Progress with a label.
progress(#{log_on := true} = Ctx, Done, Total, Label) ->
    L = case Label of undefined -> undefined; _ -> adv_emit:to_text(Label) end,
    adv_emit:progress(Ctx, Done, Total, L);
progress(_, _, _, _) ->
    ok.

%% @doc Write a raw protocol message map (ndjson only, no gating), e.g.
%% `adv:send(Ctx, #{<<"$adv">> => <<"frame">>})'.
-spec send(ctx(), map()) -> ok.
send(Ctx, Msg) -> adv_emit:send(Ctx, Msg).

%% @doc The verbosity (0 answer only, 1 logs/values/progress, 2 views, 3 every patch).
-spec verbosity(ctx()) -> non_neg_integer().
verbosity(#{verbosity := V}) -> V.

%% @doc The part being run (1 or 2).
-spec part(ctx()) -> non_neg_integer().
part(#{invocation := #{part := P}}) -> P.

%% @doc True when running on the sample input (`--input sample').
-spec is_sample(ctx()) -> boolean().
is_sample(#{invocation := #{input := I}}) -> I =:= sample.

%% @doc The whole invocation map (event, year, day, part, verbosity, format, input).
-spec invocation(ctx()) -> adv_invocation:invocation().
invocation(#{invocation := Inv}) -> Inv.

%% ---------------------------------------------------------------------------- input

%% @doc The input's lines (binaries), with the kit's semantics: split on `\n', strip one
%% trailing `\r' per line, drop trailing empty lines. `<<"a\nb\n">>' and `<<"a\nb">>' both give
%% `[<<"a">>, <<"b">>]'; `<<>>' gives `[]'. Also accepts a string.
-spec lines(binary() | string()) -> [binary()].
lines(Input) when is_list(Input) ->
    lines(unicode:characters_to_binary(Input));
lines(Input) when is_binary(Input) ->
    Ls = [strip_cr(L) || L <- binary:split(Input, <<"\n">>, [global])],
    lists:reverse(drop_empty(lists:reverse(Ls))).

strip_cr(L) ->
    case byte_size(L) of
        0 -> L;
        N ->
            case binary:at(L, N - 1) of
                $\r -> binary:part(L, 0, N - 1);
                _ -> L
            end
    end.

drop_empty([<<>> | T]) -> drop_empty(T);
drop_empty(L) -> L.

%% ---------------------------------------------------------------------------- misc

%% @doc Signal that the current part is not implemented yet (exit code 3).
-spec not_implemented() -> no_return().
not_implemented() ->
    erlang:error({adv_not_implemented, <<>>}).

%% @doc Like {@link not_implemented/0} with a detail message.
-spec not_implemented(term()) -> no_return().
not_implemented(Detail) ->
    erlang:error({adv_not_implemented, [<<": ">>, adv_emit:to_text(Detail)]}).

%% @doc The default name sent in `hello' (`<<"erlang/0.1.0">>').
sdk_name() -> ?SDK_NAME.

%% @doc The SDK version.
version() -> ?VERSION.
