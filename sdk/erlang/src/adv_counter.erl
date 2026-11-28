%% @doc Kit `Counter' (KIT.md §2 "Collections"). A counter is a plain map `#{Key => Count}', so
%% `maps' functions work on it too.
-module(adv_counter).

-export([new/0, new/1, add/2, add/3, get/2, most_common/1, most_common/2, total/1]).

-export_type([counter/0]).

-type counter() :: #{term() => integer()}.

%% @doc An empty counter.
new() -> #{}.

%% @doc Count the items of a list.
-spec new(list()) -> counter().
new(Items) when is_list(Items) -> lists:foldl(fun(K, C) -> add(C, K, 1) end, #{}, Items).

%% @doc Add 1 to `K'.
add(C, K) -> add(C, K, 1).

%% @doc Add `N' to `K'.
-spec add(counter(), term(), integer()) -> counter().
add(C, K, N) -> maps:update_with(K, fun(V) -> V + N end, N, C).

%% @doc The count of `K' (0 if absent).
get(C, K) -> maps:get(K, C, 0).

%% @doc `[{Key, Count}]' by count descending, then key ascending (Erlang term order).
-spec most_common(counter()) -> [{term(), integer()}].
most_common(C) ->
    [{K, N} || {_, K, N} <- lists:sort([{-N, K, N} || K := N <- C])].

%% @doc The first `N' of {@link most_common/1}.
most_common(C, N) -> lists:sublist(most_common(C), N).

%% @doc The sum of all counts.
total(C) -> lists:sum(maps:values(C)).
