%% @doc Kit `Interval' (KIT.md §2 "Collections"): `{Lo, Hi}', inclusive on both ends.
%% Functions accept `{Lo, Hi}' or `[Lo, Hi]' and return tuples. See also `adv_interval_set'.
-module(adv_interval).

-export([new/1, new/2, len/1, contains/2, intersect/2, overlaps/2, merge/1]).

-export_type([interval/0]).

-type interval() :: {integer(), integer()}.

new({Lo, Hi} = I) when is_integer(Lo), is_integer(Hi) -> I;
new([Lo, Hi]) when is_integer(Lo), is_integer(Hi) -> {Lo, Hi}.

new(Lo, Hi) when is_integer(Lo), is_integer(Hi) -> {Lo, Hi}.

%% @doc `Hi - Lo + 1' (0 if empty).
-spec len(interval()) -> non_neg_integer().
len(I) -> {Lo, Hi} = new(I), max(0, Hi - Lo + 1).

contains(I, X) -> {Lo, Hi} = new(I), Lo =< X andalso X =< Hi.

%% @doc The overlap, or `undefined'.
-spec intersect(interval(), interval()) -> interval() | undefined.
intersect(A, B) ->
    {ALo, AHi} = new(A),
    {BLo, BHi} = new(B),
    Lo = max(ALo, BLo),
    Hi = min(AHi, BHi),
    case Lo =< Hi of
        true -> {Lo, Hi};
        false -> undefined
    end.

overlaps(A, B) -> intersect(A, B) =/= undefined.

%% @doc Sort and coalesce overlapping or adjacent intervals.
-spec merge([interval()]) -> [interval()].
merge(Is) ->
    case lists:sort([new(I) || I <- Is]) of
        [] -> [];
        [H | T] -> merge(T, H, [])
    end.

merge([{Lo, Hi} | T], {CLo, CHi}, Acc) when Lo =< CHi + 1 -> merge(T, {CLo, max(Hi, CHi)}, Acc);
merge([I | T], Cur, Acc) -> merge(T, I, [Cur | Acc]);
merge([], Cur, Acc) -> lists:reverse([Cur | Acc]).
