%% @doc The emitter: compact JSON encoding, verbosity gating, output buffering, patch coalescing
%% and lazy view declaration.
%%
%% Every message is one line of compact JSON (OTP's `json' module: control characters escaped,
%% non-ASCII written as UTF-8). stdout and stderr are switched to raw bytes (`latin1' device
%% encoding) by {@link setup_streams/0}, and every write is already-encoded UTF-8, so the output is
%% UTF-8 whatever the console or locale says.
%%
%% Output rules (the Python SDK's `_emit.py', in its T2-lite form):
%% <ul>
%% <li>Lines are buffered and written at most every 50 ms when a message completes (or when the
%%     buffer passes 1 MiB), and always at the end (`answer'/`error') or on {@link flush/0}.</li>
%% <li>Consecutive patch ops for the same view are coalesced into one `patch' line (up to 1024
%%     ops). Any other message closes the open line first, so the order is exact.</li>
%% <li>Gating: `log', `progress' and `value' at verbosity >= 1 (in `plain' format logs go to
%%     stderr, progress and values are dropped); `view', `snapshot', `patch', `frame' and
%%     `layout' at verbosity >= 2, ndjson only. <b>T2-lite:</b> there are no per-view mirrors
%%     (shadows), so at verbosity 2 every patch is sent, exactly as at verbosity 3.</li>
%% <li>Views are declared lazily: the `view' + initial `snapshot' lines are written right before
%%     the next output, so builder calls (`title', `palette') right after creating a view are
%%     free.</li>
%% <li>`progress' is throttled to one message per 20 ms per process; `done >= total' always goes
%%     out, and a held-back one is sent by {@link finish/1}.</li>
%% <li>Write errors (the companion closed the pipe) are swallowed and output stops.</li>
%% </ul>
%%
%% State: the emitter context is the map built by {@link new/4} (merged into the solution's
%% `Ctx'); the mutable state (buffer, open patch line, declared views, progress throttle) lives
%% in the process dictionary of the process that runs the part. Logs, values and progress from
%% other processes are written directly (unbuffered); view calls from other processes are
%% ignored.
-module(adv_emit).

-export([new/4, setup_streams/0, encode/1, to_text/1,
         hello/1, log/3, progress/4, value/3, send/2, finish/1, answer/2, error/2,
         write_out/1, write_err/1]).
%% views (used by adv_view and the adv_<kind> modules)
-export([declare/5, find/1, op/2, op_json/2, replace/2, set_meta/3,
         frame/2, layout/2, flush/0, flush/1]).

-define(PROTOCOL_VERSION, 1).
-define(PROGRESS_INTERVAL_MS, 20).
-define(FLUSH_INTERVAL_MS, 50).
-define(MAX_OPS_PER_LINE, 1024).
-define(MAX_BUFFER, 1048576).
-define(K(X), {?MODULE, X}).

-type emitter() :: #{verbosity := non_neg_integer(), ndjson := boolean(), sdk := binary(),
                     atom() => term()}.
-export_type([emitter/0]).

%% @doc A new emitter (merged into the solution's context map by `adv'), and fresh output state
%% in the calling process. `Extra' may hold `out' (an io device; default `standard_io').
-spec new(non_neg_integer(), boolean(), binary(), map()) -> emitter().
new(Verbosity, Ndjson, Sdk, Extra) ->
    reset(maps:get(out, Extra, standard_io)),
    Views = Ndjson andalso Verbosity >= 2,
    maps:remove(out, Extra#{verbosity => Verbosity, ndjson => Ndjson, sdk => Sdk,
                            log_on => Verbosity >= 1,
                            views_on => Views, patches_on => Views}).

reset(Out) ->
    erase(?K(last_progress)),
    erase(?K(pending_progress)),
    put(?K(out), Out),
    put(?K(buf), []),
    put(?K(bytes), 0),
    put(?K(last_flush), now_ms()),
    put(?K(broken), false),
    put(?K(open), undefined),
    put(?K(ops), []),
    put(?K(nops), 0),
    put(?K(pending), false),
    put(?K(slots), #{}),
    put(?K(order), []),
    ok.

now_ms() -> erlang:monotonic_time(millisecond).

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
%% Terms JSON has no form for (tuples, pids, ...) are written as their `~p' text. The atoms
%% `null', `undefined' and `nil' (Elixir) are all written as `null'.
-spec encode(term()) -> binary().
encode(Term) ->
    iolist_to_binary(json:encode(Term, fun encode_value/2)).

encode_value(undefined, _E) -> <<"null">>;
encode_value(nil, _E) -> <<"null">>;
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

%% @doc Write raw bytes to stdout, after anything still buffered.
write_out(Data) ->
    case get(?K(buf)) of
        undefined -> raw_write(standard_io, Data);
        _ -> out(Data), flush_now()
    end.

%% @doc Write raw bytes to stderr.
write_err(Data) ->
    _ = file:write(standard_error, Data),
    ok.

raw_write(Dev, Data) ->
    try file:write(Dev, Data) of
        ok -> ok;
        _ -> put(?K(broken), true), ok
    catch
        _:_ -> put(?K(broken), true), ok
    end.

%% Append to the buffer (the owning process), or write directly (any other process).
out(Data) ->
    case get(?K(buf)) of
        undefined ->
            raw_write(standard_io, Data);
        Buf ->
            case get(?K(broken)) of
                true -> ok;
                _ ->
                    put(?K(buf), [Data | Buf]),
                    Bytes = get(?K(bytes)) + iolist_size(Data),
                    case Bytes >= ?MAX_BUFFER of
                        true -> flush_now();
                        false -> put(?K(bytes), Bytes), ok
                    end
            end
    end.

flush_now() ->
    case get(?K(buf)) of
        undefined -> ok;
        Buf ->
            put(?K(buf), []),
            put(?K(bytes), 0),
            put(?K(last_flush), now_ms()),
            case Buf =/= [] andalso get(?K(broken)) =/= true of
                true -> raw_write(get(?K(out)), lists:reverse(Buf));
                false -> ok
            end
    end.

maybe_flush() ->
    case get(?K(last_flush)) of
        T when is_integer(T) ->
            case now_ms() - T >= ?FLUSH_INTERVAL_MS of
                true -> flush_now();
                false -> ok
            end;
        _ ->
            ok
    end.

write_msg(Msg) ->
    write_line(encode(Msg)).

write_line(Line) ->
    case get(?K(buf)) of
        undefined ->
            raw_write(standard_io, [Line, $\n]);
        _ ->
            start(),
            out([Line, $\n]),
            maybe_flush()
    end.

%% Close the open patch line and declare pending views: done before any other output.
start() ->
    close_patch(),
    case get(?K(pending)) of
        true -> declare_pending();
        _ -> ok
    end.

close_patch() ->
    case get(?K(open)) of
        undefined ->
            ok;
        Id ->
            put(?K(open), undefined),
            Ops = lists:reverse(get(?K(ops))),
            put(?K(ops), []),
            put(?K(nops), 0),
            Slots = get(?K(slots)),
            case Slots of
                #{Id := Slot} ->
                    put(?K(slots), Slots#{Id := Slot#{dirty := true}}),
                    out([patch_prefix(Slot), lists:join($,, Ops), <<"]}\n">>]);
                _ ->
                    ok
            end
    end.

patch_prefix(#{id_json := IdJson}) ->
    [<<"{\"$adv\":\"patch\",\"id\":">>, IdJson, <<",\"ops\":[">>].

%% ---------------------------------------------------------------------------- messages

hello(#{ndjson := true, sdk := Sdk}) ->
    write_msg(#{<<"$adv">> => <<"hello">>, <<"protocol">> => ?PROTOCOL_VERSION,
                <<"sdk">> => Sdk}),
    flush_now();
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
    Now = now_ms(),
    Last = Total =/= undefined andalso Done >= Total,
    case get(?K(last_progress)) of
        T when not Last, is_integer(T), Now - T < ?PROGRESS_INTERVAL_MS ->
            put(?K(pending_progress), M),
            ok;
        _ ->
            put(?K(last_progress), Now),
            erase(?K(pending_progress)),
            write_msg(M)
    end;
progress(_, _, _, _) ->
    ok.

value(#{log_on := true, ndjson := true}, Name, Value) ->
    write_msg(#{<<"$adv">> => <<"value">>, <<"name">> => Name, <<"value">> => Value});
value(_, _, _) ->
    ok.

%% @doc End of the part: declare pending views, close the open patch line and send a held-back
%% progress message.
finish(_Em) ->
    case get(?K(buf)) of
        undefined -> ok;
        _ -> start()
    end,
    case erase(?K(pending_progress)) of
        undefined -> ok;
        M -> write_msg(M)
    end.

answer(#{ndjson := true}, Value) ->
    write_msg(#{<<"$adv">> => <<"answer">>, <<"value">> => Value}),
    flush_now();
answer(_, Value) ->
    write_out([Value, $\n]).

error(#{ndjson := Ndjson}, Msg) ->
    case Ndjson of
        true -> write_msg(#{<<"$adv">> => <<"error">>, <<"msg">> => Msg});
        false -> ok
    end,
    flush_now(),
    write_err([<<"error: ">>, Msg, $\n]).

%% @doc A timeline step boundary (verbosity >= 2, ndjson). `Label' is a binary or `undefined'.
frame(#{views_on := true}, Label) ->
    case Label of
        undefined -> write_msg(#{<<"$adv">> => <<"frame">>});
        _ -> write_msg(#{<<"$adv">> => <<"frame">>, <<"label">> => Label})
    end;
frame(_, _) ->
    ok.

%% @doc Arrange views (verbosity >= 2, ndjson). `Root' is a layout node map.
layout(#{views_on := true}, Root) ->
    write_msg(#{<<"$adv">> => <<"layout">>, <<"root">> => Root});
layout(_, _) ->
    ok.

%% @doc Write everything buffered now.
flush() ->
    case get(?K(buf)) of
        undefined -> ok;
        _ -> start(), flush_now()
    end.

%% @doc Like {@link flush/0}; takes the context for symmetry with the other calls.
flush(_Em) -> flush().

%% ---------------------------------------------------------------------------- views

%% @doc Declare (or re-declare) view `Id' (a binary) of `Kind' (an atom for the built-in kinds,
%% a binary for custom kinds) with its initial snapshot `Data' (`none': no snapshot), `Title'
%% (binary or `undefined') and `Props' (map). The `view' line is written lazily, before the
%% next output. Returns `ok', or `ignored' when this process has no emitter.
declare(Id, Kind, Data, Title, Props) ->
    case get(?K(slots)) of
        undefined ->
            ignored;
        Slots ->
            case get(?K(open)) of
                Id -> close_patch();
                _ -> ok
            end,
            Slot = #{kind => Kind, title => Title, props => Props, data => Data,
                     declared => false, dirty => false, stale => false,
                     id_json => json:encode_binary(Id)},
            Slots1 = get(?K(slots)),
            case Slots of
                #{Id := _} -> ok;
                _ -> put(?K(order), [Id | get(?K(order))])
            end,
            put(?K(slots), Slots1#{Id => Slot}),
            put(?K(pending), true),
            ok
    end.

%% @doc The kind of a declared view: `{ok, Kind}' or `error'.
find(Id) ->
    case get(?K(slots)) of
        #{Id := #{kind := Kind}} -> {ok, Kind};
        _ -> error
    end.

declare_pending() ->
    put(?K(pending), false),
    Slots = lists:foldl(fun(Id, Acc) ->
                                case Acc of
                                    #{Id := #{declared := false} = S} ->
                                        write_decl(Id, S),
                                        Acc#{Id := S#{declared := true, dirty := false,
                                                      stale := false}};
                                    _ ->
                                        Acc
                                end
                        end, get(?K(slots)), lists:reverse(get(?K(order)))),
    put(?K(slots), Slots).

write_decl(Id, #{kind := Kind, title := Title, props := Props} = S) ->
    M0 = #{<<"$adv">> => <<"view">>, <<"id">> => Id, <<"kind">> => Kind},
    M1 = case Title of undefined -> M0; _ -> M0#{<<"title">> => Title} end,
    M = case map_size(Props) of 0 -> M1; _ -> M1#{<<"props">> => Props} end,
    out([encode(M), $\n]),
    write_snapshot(S).

write_snapshot(#{data := none}) ->
    ok;
write_snapshot(#{data := Data, id_json := IdJson}) ->
    out([<<"{\"$adv\":\"snapshot\",\"id\":">>, IdJson, <<",\"data\":">>, encode(Data),
         <<"}\n">>]).

%% @doc Send one op (a map) for view `Id'.
op(Id, Op) ->
    case get(?K(slots)) of
        #{Id := _} -> op_json(Id, encode(Op));
        _ -> ok
    end.

%% @doc Send one op, already encoded as JSON (iodata), for view `Id'. Consecutive ops for the
%% same view share one `patch' line (up to 1024 ops).
op_json(Id, Json) ->
    case get(?K(slots)) of
        #{Id := _} ->
            case get(?K(pending)) of
                true -> start();
                _ -> ok
            end,
            case get(?K(open)) of
                Id -> ok;
                _ -> start(), put(?K(open), Id)
            end,
            put(?K(ops), [Json | get(?K(ops))]),
            N = get(?K(nops)) + 1,
            case N >= ?MAX_OPS_PER_LINE of
                true ->
                    put(?K(nops), N),
                    close_patch(),
                    maybe_flush();
                false ->
                    put(?K(nops), N),
                    ok
            end;
        _ ->
            ok
    end.

%% @doc Replace view `Id''s whole state with `Data' (an explicit snapshot). Before the view is
%% declared, the pending declaration carries the new data.
replace(Id, Data) ->
    case get(?K(slots)) of
        #{Id := S0} ->
            case get(?K(open)) of
                Id -> close_patch();
                _ -> ok
            end,
            Slots = get(?K(slots)),
            S = (maps:get(Id, Slots))#{data := Data},
            case S0 of
                #{declared := true, stale := false} ->
                    put(?K(slots), Slots#{Id := S#{dirty := false}}),
                    start(),
                    write_snapshot(S),
                    maybe_flush();
                #{declared := true} ->
                    %% a title/props change is waiting: re-declare with the new data
                    put(?K(slots), Slots#{Id := S#{declared := false}}),
                    put(?K(pending), true);
                _ ->
                    put(?K(slots), Slots#{Id := S})
            end;
        _ ->
            ok
    end.

%% @doc Change view `Id''s `title' (binary) or one prop (`{prop, Key, Value}'). Before the view
%% is declared this is free. After, the view is re-declared (`view' + its last snapshot) if no
%% patch was sent since that snapshot; otherwise (T2-lite has no mirror of the current state) the
%% change is kept and takes effect at the view's next explicit snapshot.
set_meta(Id, What, Value) ->
    case get(?K(slots)) of
        #{Id := _} ->
            case get(?K(open)) of
                Id -> close_patch();
                _ -> ok
            end,
            Slots = get(?K(slots)),
            S0 = maps:get(Id, Slots),
            S1 = case What of
                title -> S0#{title := Value};
                {prop, Key} -> S0#{props := (maps:get(props, S0))#{Key => Value}}
            end,
            S = case S1 of
                #{declared := false} -> S1;
                #{dirty := false} -> put(?K(pending), true), S1#{declared := false};
                _ -> S1#{stale := true}
            end,
            put(?K(slots), Slots#{Id := S}),
            ok;
        _ ->
            ok
    end.
