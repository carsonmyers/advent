%% @doc The emitter: compact JSON encoding, verbosity gating and writing protocol messages.
%%
%% Every message is one line of compact JSON (OTP's `json' module: control characters escaped,
%% non-ASCII written as UTF-8). stdout and stderr are switched to raw bytes (`latin1' device
%% encoding) by {@link setup_streams/0}, and every write is already-encoded UTF-8, so the output is
%% UTF-8 whatever the console or locale says.
%%
%% Gating: `log', `progress' and `value' at verbosity >= 1 (in `plain' format logs go to stderr,
%% progress and values are dropped). `progress' is throttled to one message per 20 ms per process;
%% a final `done >= total' always goes out, and a held-back one is sent by {@link finish/1}.
%%
%% The emitter is the context map built by {@link new/4}; the throttle keeps its state in the
%% process dictionary.
-module(adv_emit).

-export([new/4, setup_streams/0, encode/1, to_text/1,
         hello/1, log/3, progress/4, value/3, send/2, finish/1, answer/2, error/2,
         write_out/1, write_err/1]).

-define(PROTOCOL_VERSION, 1).
-define(PROGRESS_INTERVAL_MS, 20).

-type emitter() :: #{verbosity := non_neg_integer(), ndjson := boolean(), sdk := binary(),
                     atom() => term()}.
-export_type([emitter/0]).

%% @doc A new emitter (merged into the solution's context map by `adv').
-spec new(non_neg_integer(), boolean(), binary(), map()) -> emitter().
new(Verbosity, Ndjson, Sdk, Extra) ->
    erase({?MODULE, last_progress}),
    erase({?MODULE, pending_progress}),
    Extra#{verbosity => Verbosity, ndjson => Ndjson, sdk => Sdk,
           log_on => Verbosity >= 1}.

%% @doc Put stdout and stderr in raw-byte mode (every write is pre-encoded UTF-8).
-spec setup_streams() -> ok.
setup_streams() ->
    setopts(standard_io, [binary, {encoding, latin1}]),
    setopts(standard_error, [{encoding, latin1}]).

setopts(Dev, Opts) ->
    try io:setopts(Dev, Opts) of
        _ -> ok
    catch
        _:_ -> ok
    end.

%% @doc Compact one-line JSON for a protocol message (a map), as a binary.
%% Terms JSON has no form for (tuples, pids, ...) are written as their `~p' text.
-spec encode(term()) -> binary().
encode(Term) ->
    iolist_to_binary(json:encode(Term, fun encode_value/2)).

encode_value(B, _E) when is_binary(B) ->
    json:encode_binary(utf8(B));
encode_value(T, _E) when is_tuple(T); is_pid(T); is_reference(T); is_port(T);
                        is_function(T); is_bitstring(T) andalso not is_binary(T) ->
    json:encode_binary(to_text(T));
encode_value(T, E) ->
    json:encode_value(T, E).

%% @doc Text for logs and answers: binaries as they are (UTF-8), printable strings and iodata as
%% text, numbers and atoms in their usual form, anything else as `~0tp'.
-spec to_text(term()) -> binary().
to_text(B) when is_binary(B) -> utf8(B);
to_text(I) when is_integer(I) -> integer_to_binary(I);
to_text(F) when is_float(F) -> float_to_binary(F, [short]);
to_text(A) when is_atom(A) -> atom_to_binary(A);
to_text(L) when is_list(L) ->
    case io_lib:printable_unicode_list(L) of
        true -> unicode:characters_to_binary(L);
        false ->
            try unicode:characters_to_binary(L) of
                B when is_binary(B), L =/= [] -> B;
                _ -> pretty(L)
            catch
                _:_ -> pretty(L)
            end
    end;
to_text(T) -> pretty(T).

pretty(T) ->
    unicode:characters_to_binary(io_lib:format("~0tp", [T])).

%% A binary that is not valid UTF-8 is read as Latin-1 so it still encodes.
utf8(B) ->
    case unicode:characters_to_binary(B) of
        R when is_binary(R) -> B;
        _ -> unicode:characters_to_binary(B, latin1, utf8)
    end.

%% ---------------------------------------------------------------------------- output

%% @doc Write raw bytes to stdout.
write_out(Data) ->
    _ = file:write(standard_io, Data),
    ok.

%% @doc Write raw bytes to stderr.
write_err(Data) ->
    _ = file:write(standard_error, Data),
    ok.

write_msg(Msg) ->
    write_out([encode(Msg), $\n]).

%% ---------------------------------------------------------------------------- messages

hello(#{ndjson := true, sdk := Sdk}) ->
    write_msg(#{<<"$adv">> => <<"hello">>, <<"protocol">> => ?PROTOCOL_VERSION,
                <<"sdk">> => Sdk});
hello(_) ->
    ok.

%% @doc Write a raw protocol message map (ndjson only, no gating).
send(#{ndjson := true}, Msg) -> write_msg(Msg);
send(_, _) -> ok.

log(#{log_on := false}, _Level, _Msg) ->
    ok;
log(#{ndjson := true}, Level, Msg) ->
    write_msg(#{<<"$adv">> => <<"log">>, <<"level">> => atom_to_binary(Level),
                <<"msg">> => Msg});
log(_, Level, Msg) ->
    write_err([prefix(Level), Msg, $\n]).

prefix(trace) -> <<"trace: ">>;
prefix(debug) -> <<"debug: ">>;
prefix(warn) -> <<"warn: ">>;
prefix(error) -> <<"error: ">>;
prefix(_) -> <<>>.

progress(#{log_on := true, ndjson := true}, Done, Total, Label) ->
    M0 = #{<<"$adv">> => <<"progress">>, <<"done">> => Done},
    M1 = case Total of undefined -> M0; _ -> M0#{<<"total">> => Total} end,
    M = case Label of undefined -> M1; _ -> M1#{<<"label">> => Label} end,
    Now = erlang:monotonic_time(millisecond),
    Last = Total =/= undefined andalso Done >= Total,
    case get({?MODULE, last_progress}) of
        T when not Last, is_integer(T), Now - T < ?PROGRESS_INTERVAL_MS ->
            put({?MODULE, pending_progress}, M),
            ok;
        _ ->
            put({?MODULE, last_progress}, Now),
            erase({?MODULE, pending_progress}),
            write_msg(M)
    end;
progress(_, _, _, _) ->
    ok.

value(#{log_on := true, ndjson := true}, Name, Value) ->
    write_msg(#{<<"$adv">> => <<"value">>, <<"name">> => Name, <<"value">> => Value});
value(_, _, _) ->
    ok.

%% @doc End of the part: send a held-back progress message.
finish(_Em) ->
    case erase({?MODULE, pending_progress}) of
        undefined -> ok;
        M -> write_msg(M)
    end.

answer(#{ndjson := true}, Value) ->
    write_msg(#{<<"$adv">> => <<"answer">>, <<"value">> => Value});
answer(_, Value) ->
    write_out([Value, $\n]).

error(#{ndjson := Ndjson}, Msg) ->
    case Ndjson of
        true -> write_msg(#{<<"$adv">> => <<"error">>, <<"msg">> => Msg});
        false -> ok
    end,
    write_err([<<"error: ">>, Msg, $\n]).
