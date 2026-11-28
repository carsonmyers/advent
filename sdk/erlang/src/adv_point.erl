%% @doc Kit points (KIT.md §2 "Geometry"): `{X, Y}' integer tuples, `X' the column and `Y' the
%% row (growing downward). Functions accept `{X, Y}' or `[X, Y]' and return tuples.
%%
%% Erlang's own term order compares tuples by `X' first; use {@link sort/1}, {@link compare/2}
%% or {@link le/2} for the kit's row-major `(Y, X)' order.
-module(adv_point).

-export([new/1, new/2, x/1, y/1, add/2, sub/2, mul/2, neg/1, manhattan/2, neighbors4/1,
         neighbors8/1, move/2, move/3, compare/2, le/2, sort/1]).

-export_type([point/0]).

-type point() :: {integer(), integer()}.

%% @doc Normalize `{X, Y}' / `[X, Y]' to a tuple.
-spec new({integer(), integer()} | [integer()]) -> point().
new({X, Y} = P) when is_integer(X), is_integer(Y) -> P;
new([X, Y]) when is_integer(X), is_integer(Y) -> {X, Y}.

new(X, Y) when is_integer(X), is_integer(Y) -> {X, Y}.

x(P) -> element(1, new(P)).
y(P) -> element(2, new(P)).

add(A, B) -> {AX, AY} = new(A), {BX, BY} = new(B), {AX + BX, AY + BY}.
sub(A, B) -> {AX, AY} = new(A), {BX, BY} = new(B), {AX - BX, AY - BY}.
%% @doc Scale by an integer.
mul(P, K) -> {X, Y} = new(P), {X * K, Y * K}.
neg(P) -> {X, Y} = new(P), {-X, -Y}.

%% @doc `|dx| + |dy|'.
-spec manhattan(point(), point()) -> non_neg_integer().
manhattan(A, B) -> {AX, AY} = new(A), {BX, BY} = new(B), abs(AX - BX) + abs(AY - BY).

%% @doc The 4 neighbors, in the order N, E, S, W.
neighbors4(P) ->
    {X, Y} = new(P),
    [{X, Y - 1}, {X + 1, Y}, {X, Y + 1}, {X - 1, Y}].

%% @doc The 8 neighbors, in the order N, NE, E, SE, S, SW, W, NW.
neighbors8(P) ->
    {X, Y} = new(P),
    [{X, Y - 1}, {X + 1, Y - 1}, {X + 1, Y}, {X + 1, Y + 1},
     {X, Y + 1}, {X - 1, Y + 1}, {X - 1, Y}, {X - 1, Y - 1}].

%% @doc One step in direction `Dir' (an `adv_dir' atom or char).
move(P, Dir) -> move(P, Dir, 1).

%% @doc `N' steps in direction `Dir'.
move(P, Dir, N) -> add(P, mul(adv_dir:delta(Dir), N)).

%% @doc Row-major comparison: `lt', `eq' or `gt'.
-spec compare(point(), point()) -> lt | eq | gt.
compare(A, B) ->
    {AX, AY} = new(A),
    {BX, BY} = new(B),
    if
        {AY, AX} < {BY, BX} -> lt;
        {AY, AX} > {BY, BX} -> gt;
        true -> eq
    end.

%% @doc Row-major "less or equal" (for `lists:sort/2').
le(A, B) -> compare(A, B) =/= gt.

%% @doc Sort points row-major (by `Y', then `X').
-spec sort([point()]) -> [point()].
sort(Points) -> [{X, Y} || {Y, X} <- lists:sort([{Y, X} || {X, Y} <- [new(P) || P <- Points]])].
