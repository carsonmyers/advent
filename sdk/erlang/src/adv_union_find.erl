%% @doc Kit `UnionFind' (KIT.md §2 "Collections"), functional: operations return the new
%% structure. Union by size without path compression, so `find' is O(log n) and pure.
%%
%% Elements are `0..N-1' for {@link new/1} with an integer, or any terms (`new(List)'); an
%% unknown element passed to `union'/`join' is added as its own group.
-module(adv_union_find).

-export([new/1, find/2, union/3, join/3, same/3, size/2, groups/1, group_sizes/1, members/1]).

-export_type([union_find/0]).

-record(adv_union_find, {parent = #{} :: map(), size = #{} :: map(), groups = 0 :: integer()}).
-opaque union_find() :: #adv_union_find{}.

%% @doc Elements `0..N-1' (an integer), or the given list of elements.
-spec new(non_neg_integer() | list()) -> union_find().
new(N) when is_integer(N) -> new(lists:seq(0, N - 1));
new(Elems) when is_list(Elems) -> lists:foldl(fun(E, U) -> ensure(U, E) end,
                                               #adv_union_find{}, Elems).

%% @doc The representative of `X''s group (`X' itself if unknown).
find(#adv_union_find{parent = P}, X) -> root(P, X).

root(P, X) ->
    case P of
        #{X := X} -> X;
        #{X := Y} -> root(P, Y);
        _ -> X
    end.

%% @doc Merge the groups of `A' and `B': `{Merged, UF}', `Merged' true if they were separate.
-spec union(union_find(), term(), term()) -> {boolean(), union_find()}.
union(U0, A, B) ->
    U = ensure(ensure(U0, A), B),
    #adv_union_find{parent = P, size = S, groups = G} = U,
    RA = root(P, A),
    RB = root(P, B),
    case RA =:= RB of
        true ->
            {false, U};
        false ->
            #{RA := SA, RB := SB} = S,
            {Big, Small} = if SA >= SB -> {RA, RB}; true -> {RB, RA} end,
            {true, U#adv_union_find{parent = P#{Small => Big},
                                    size = maps:remove(Small, S#{Big => SA + SB}),
                                    groups = G - 1}}
    end.

%% @doc {@link union/3} returning only the structure (pipe-friendly).
join(U, A, B) -> element(2, union(U, A, B)).

same(U, A, B) -> find(U, A) =:= find(U, B).

%% @doc The size of `X''s group.
size(#adv_union_find{parent = P, size = S}, X) -> maps:get(root(P, X), S, 1).

%% @doc The number of groups.
groups(#adv_union_find{groups = G}) -> G.

%% @doc Group sizes, descending.
group_sizes(#adv_union_find{size = S}) -> lists:reverse(lists:sort(maps:values(S))).

%% @doc The groups as lists of elements (each sorted; groups ordered by their smallest element).
members(#adv_union_find{parent = P}) ->
    M = maps:fold(fun(X, _, Acc) -> maps:update_with(root(P, X), fun(L) -> [X | L] end, [X], Acc)
                  end, #{}, P),
    lists:sort([lists:sort(L) || L <- maps:values(M)]).

ensure(#adv_union_find{parent = P} = U, X) ->
    case P of
        #{X := _} -> U;
        _ -> U#adv_union_find{parent = P#{X => X}, size = (U#adv_union_find.size)#{X => 1},
                              groups = U#adv_union_find.groups + 1}
    end.
