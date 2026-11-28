%% @doc user_lib: your personal shared utility library.
%%
%% Helpers you write while solving go here (or in more `.erl' files next to this one) and are
%% callable from every Erlang solution as `user_lib:chunks(...)'. Every solution's `[build]'
%% step (sdk/erlang/build.escript) compiles all of `lib/erlang/*.erl' into
%% `.adv/erlang/lib/user/ebin', which the `%%!' line at the top of each `main.erl' puts on the
%% code path. Erlang module names are global, so pick names that won't clash with OTP or the SDK
%% (avoid `user', `lists', `adv_*'). Unlike the SDK, this library is yours to change freely.
-module(user_lib).

-export([chunks/2]).

%% @doc Split `List' into consecutive lists of length `N' (the last may be shorter).
%%
%% `chunks([1, 2, 3, 4, 5], 2)' returns `[[1, 2], [3, 4], [5]]'.
-spec chunks([T], pos_integer()) -> [[T]].
chunks([], _N) ->
    [];
chunks(List, N) when length(List) =< N ->
    [List];
chunks(List, N) ->
    {Chunk, Rest} = lists:split(N, List),
    [Chunk | chunks(Rest, N)].
