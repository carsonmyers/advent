%% @doc How a solution is invoked: flags with `ADV_*' env fallback.
%%
%% A port of `crates/adv-protocol/src/invocation.rs' (via `sdk/python/adv/_invocation.py'):
%% <ul>
%% <li>`--flag value' or `--flag=value'; the last occurrence wins; a trailing `--flag' with no
%%     value counts as absent; unknown flags are ignored.</li>
%% <li>`ADV_<FLAG>' is the fallback; flags win.</li>
%% <li>`--year'/`--day' default to 0 (unknown, for manual runs), `--part' to 1, `--verbosity'
%%     to 0, `--format' to `plain', `--input' to `real', `--event' to `aoc'.</li>
%% </ul>
%% Arguments may be strings (escript's `main/1') or binaries (Elixir's `System.argv()').
-module(adv_invocation).

-export([parse/1, parse/2, default/0, to_args/1]).

-export_type([invocation/0]).

-type invocation() :: #{
    event := binary(),
    year := non_neg_integer(),
    day := non_neg_integer(),
    part := non_neg_integer(),
    verbosity := non_neg_integer(),
    format := plain | ndjson,
    input := real | sample
}.

%% @doc The invocation used when nothing is given.
-spec default() -> invocation().
default() ->
    #{event => <<"aoc">>, year => 0, day => 0, part => 1, verbosity => 0,
      format => plain, input => real}.

%% @doc Parse `Args' (without the program name) with the process environment as fallback.
%% Returns `{ok, Inv}' or `{error, Message}' (a bad flag value: exit code 2).
-spec parse([string() | binary()]) -> {ok, invocation()} | {error, binary()}.
parse(Args) ->
    parse(Args, fun(Name) ->
        case os:getenv(Name) of
            false -> undefined;
            V -> V
        end
    end).

%% @doc Like {@link parse/1} with an explicit env lookup: `fun(Name) -> string() | undefined'.
-spec parse([string() | binary()], fun((string()) -> string() | binary() | undefined)) ->
    {ok, invocation()} | {error, binary()}.
parse(Args0, Env) ->
    Args = [to_bin(A) || A <- Args0],
    Get = fun(Flag) ->
        case find(Args, <<"--", Flag/binary>>, undefined) of
            undefined ->
                case Env("ADV_" ++ string:uppercase(binary_to_list(Flag))) of
                    undefined -> undefined;
                    V -> to_bin(V)
                end;
            V -> V
        end
    end,
    try
        Inv = lists:foldl(
            fun({Flag, Key, Conv}, Acc) ->
                case Get(Flag) of
                    undefined -> Acc;
                    V -> Acc#{Key => Conv(Flag, V)}
                end
            end,
            default(),
            [{<<"year">>, year, num(0, 16#FFFFFFFF)},
             {<<"day">>, day, num(0, 16#FFFFFFFF)},
             {<<"part">>, part, num(0, 255)},
             {<<"verbosity">>, verbosity, num(0, 255)},
             {<<"format">>, format, enum([<<"plain">>, <<"ndjson">>])},
             {<<"input">>, input, enum([<<"real">>, <<"sample">>])},
             {<<"event">>, event, fun(_, V) -> V end}]),
        {ok, Inv}
    catch
        throw:{bad_flag, Flag, Value} ->
            {error, iolist_to_binary(io_lib:format("invalid value \"~ts\" for --~ts",
                                                   [Value, Flag]))}
    end.

%% @doc The flags that reproduce `Inv'.
-spec to_args(invocation()) -> [binary()].
to_args(#{event := E, year := Y, day := D, part := P, verbosity := V, format := F,
          input := I}) ->
    [<<"--event">>, E, <<"--year">>, integer_to_binary(Y), <<"--day">>, integer_to_binary(D),
     <<"--part">>, integer_to_binary(P), <<"--verbosity">>, integer_to_binary(V),
     <<"--format">>, atom_to_binary(F), <<"--input">>, atom_to_binary(I)].

%% ---------------------------------------------------------------------------- internal

find([], _Long, Found) ->
    Found;
find([Long], Long, _Found) ->
    undefined;                                   % trailing flag without a value: absent
find([Long, V | Rest], Long, _Found) ->
    find(Rest, Long, V);
find([A | Rest], Long, Found) ->
    Size = byte_size(Long),
    case A of
        <<Long:Size/binary, "=", V/binary>> -> find(Rest, Long, V);
        _ -> find(Rest, Long, Found)
    end.

%% Rust's `str::parse::<uN>' on the trimmed value: an optional leading '+', ASCII digits only.
num(Lo, Hi) ->
    fun(Flag, V) ->
        S = string:trim(V),
        Body = case S of
            <<"+", B/binary>> -> B;
            _ -> S
        end,
        case Body =/= <<>> andalso lists:all(fun(C) -> C >= $0 andalso C =< $9 end,
                                            binary_to_list(Body)) of
            true ->
                N = binary_to_integer(Body),
                case N >= Lo andalso N =< Hi of
                    true -> N;
                    false -> throw({bad_flag, Flag, V})
                end;
            false ->
                throw({bad_flag, Flag, V})
        end
    end.

enum(Allowed) ->
    fun(Flag, V) ->
        case lists:member(V, Allowed) of
            true -> binary_to_atom(V);
            false -> throw({bad_flag, Flag, V})
        end
    end.

to_bin(B) when is_binary(B) -> B;
to_bin(L) when is_list(L) ->
    case unicode:characters_to_binary(L) of
        B when is_binary(B) -> B;
        _ -> list_to_binary([C band 255 || C <- L])
    end;
to_bin(A) when is_atom(A) -> atom_to_binary(A).
