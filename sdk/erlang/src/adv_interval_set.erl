%% @doc Kit `IntervalSet' (KIT.md §2 "Collections"): a set of integers kept as a sorted list of
%% disjoint, non-adjacent inclusive intervals `[{Lo, Hi}]'. The set *is* that list, so
%% {@link intervals/1} is the identity and `[]' is the empty set.
-module(adv_interval_set).

-export([new/0, new/1, add/2, add/3, remove/2, remove/3, contains/2, total/1, intervals/1]).

-export_type([interval_set/0]).

-type interval_set() :: [adv_interval:interval()].

new() -> [].

%% @doc From a list of intervals (merged).
new(Is) -> adv_interval:merge(Is).

%% @doc Add `{Lo, Hi}' (or `[Lo, Hi]').
add(S, I) -> {Lo, Hi} = adv_interval:new(I), add(S, Lo, Hi).

-spec add(interval_set(), integer(), integer()) -> interval_set().
add(S, Lo, Hi) when Lo > Hi -> S;
add(S, Lo, Hi) -> adv_interval:merge([{Lo, Hi} | S]).

%% @doc Remove `{Lo, Hi}' (or `[Lo, Hi]').
remove(S, I) -> {Lo, Hi} = adv_interval:new(I), remove(S, Lo, Hi).

-spec remove(interval_set(), integer(), integer()) -> interval_set().
remove(S, Lo, Hi) when Lo > Hi -> S;
remove(S, Lo, Hi) ->
    lists:flatmap(fun({A, B}) when B < Lo; A > Hi -> [{A, B}];
                     ({A, B}) -> [I || {X, Y} = I <- [{A, Lo - 1}, {Hi + 1, B}], X =< Y]
                  end, S).

contains(S, X) -> lists:any(fun({A, B}) -> A =< X andalso X =< B end, S).

%% @doc The number of integers in the set.
total(S) -> lists:sum([B - A + 1 || {A, B} <- S]).

intervals(S) -> S.
