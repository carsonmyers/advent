%% @doc View handles: what every view kind shares, plus the argument helpers the `adv_<kind>'
%% modules use.
%%
%% A handle is `{adv_view, Kind, Id}' (`Kind' an atom such as `grid', or a binary for a custom
%% kind; `Id' a binary). Below verbosity 2, or in `plain' format, every constructor returns the
%% inert handle `adv_null_view', and every function accepts it and does nothing, so solutions can
%% call view functions unconditionally.
%%
%% Builders (`title/2', `prop/3' and the per-kind ones such as `adv_grid:palette/2') return the
%% handle, so they chain (and pipe in Elixir); ops return `ok'.
%%
%% Text arguments (ids, titles, labels, styles, cell values) may be binaries (Elixir strings),
%% strings (charlists), atoms or numbers. Points are `{X, Y}' or `[X, Y]'.
-module(adv_view).

-export([new/5, id/1, kind/1, enabled/1, title/2, prop/3,
         clear_highlight/1, clear_highlight/2, clear_highlights/1, find/2, handle/2]).
%% helpers for the adv_<kind> modules
-export([text/1, opt_text/1, is_none/1, point/1, int/1, num/1, list/1, get/2, get/3]).

-type view() :: {adv_view, atom() | binary(), binary()} | adv_null_view.
-export_type([view/0]).

%% @doc Create a view (used by `adv:grid/3' etc.). `DataFun' builds the initial snapshot data
%% (only called when views are on; `none' means no snapshot). `Opts' is a title, or a map with
%% `title' and `props' (plus kind-specific keys the caller has already consumed).
-spec new(map(), atom() | binary(), term(), fun(() -> term()), term()) -> view().
new(#{views_on := true}, Kind, Id0, DataFun, Opts) ->
    Id = text(Id0),
    {Title, Props} = case Opts of
        M when is_map(M) ->
            {opt_text(maps:get(title, M, undefined)), props(maps:get(props, M, #{}))};
        T ->
            {opt_text(T), #{}}
    end,
    case adv_emit:declare(Id, Kind, DataFun(), Title, Props) of
        ok -> {adv_view, Kind, Id};
        ignored -> adv_null_view
    end;
new(_, _, _, _, _) ->
    adv_null_view.

props(M) when is_map(M) ->
    maps:from_list([{text(K), V} || {K, V} <- maps:to_list(M)]);
props(L) when is_list(L) ->
    props(maps:from_list(L)).

%% @doc The view's id (a binary), or `undefined' for the null view.
id({adv_view, _, Id}) -> Id;
id(adv_null_view) -> undefined.

%% @doc The view's kind, or `undefined' for the null view.
kind({adv_view, Kind, _}) -> Kind;
kind(adv_null_view) -> undefined.

%% @doc True for a live view (false for `adv_null_view').
enabled({adv_view, _, _}) -> true;
enabled(adv_null_view) -> false.

%% @doc Set the title. Free right after creating the view (before any other output).
-spec title(view(), term()) -> view().
title({adv_view, _, Id} = V, Title) ->
    adv_emit:set_meta(Id, title, text(Title)),
    V;
title(adv_null_view = V, _) ->
    V.

%% @doc Set one prop of the `view' message (`palette', `sorted', `directed', ...).
-spec prop(view(), term(), term()) -> view().
prop({adv_view, _, Id} = V, Key, Value) ->
    adv_emit:set_meta(Id, {prop, text(Key)}, Value),
    V;
prop(adv_null_view = V, _, _) ->
    V.

%% @doc Clear every highlight.
clear_highlight(V) -> clear_highlights(V).

%% @doc Clear the highlights of one style (`undefined'/`nil': all of them).
clear_highlight({adv_view, _, Id}, Style) ->
    case is_none(Style) of
        true -> adv_emit:op(Id, #{op => clear_highlight});
        false -> adv_emit:op(Id, #{op => clear_highlight, style => text(Style)})
    end;
clear_highlight(adv_null_view, _) ->
    ok.

%% @doc Clear every highlight.
clear_highlights({adv_view, _, Id}) -> adv_emit:op(Id, #{op => clear_highlight});
clear_highlights(adv_null_view) -> ok.

%% @doc The handle of a view declared earlier in this run, or `undefined'. When views are off
%% this is `adv_null_view' (so the result can be used unconditionally).
find(Ctx, Id0) ->
    case Ctx of
        #{views_on := true} ->
            Id = text(Id0),
            case adv_emit:find(Id) of
                {ok, Kind} -> {adv_view, Kind, Id};
                error -> undefined
            end;
        _ ->
            adv_null_view
    end.

%% @doc A handle for `Id' of `Kind' (no declaration; for wrappers).
handle(Kind, Id) -> {adv_view, Kind, text(Id)}.

%% ---------------------------------------------------------------------------- helpers

%% @doc Text as a UTF-8 binary.
text(T) -> adv_emit:to_text(T).

%% @doc Text, or `undefined' for `undefined'/`nil'/`null'.
opt_text(T) ->
    case is_none(T) of
        true -> undefined;
        false -> text(T)
    end.

%% @doc `undefined', `nil' (Elixir) and `null' all mean "no value".
is_none(undefined) -> true;
is_none(nil) -> true;
is_none(null) -> true;
is_none(_) -> false.

%% @doc A point `{X, Y}' or `[X, Y]' as the JSON pair `[X, Y]'.
point({X, Y}) -> [int(X), int(Y)];
point([X, Y]) -> [int(X), int(Y)].

int(I) when is_integer(I) -> I;
int(F) when is_float(F) -> trunc(F);
int(B) when is_binary(B) -> binary_to_integer(B);
int(L) when is_list(L) -> list_to_integer(L).

num(N) when is_number(N) -> float(N);
num(B) when is_binary(B) -> num(binary_to_list(B));
num(L) when is_list(L) ->
    try list_to_float(L) catch error:badarg -> float(list_to_integer(L)) end.

%% @doc A list argument; `undefined'/`nil' count as the empty list.
list(L) when is_list(L) -> L;
list(T) ->
    case is_none(T) of
        true -> [];
        false -> erlang:error({badarg, T})
    end.

%% @doc Field `K' (an atom) of a map with atom or binary keys.
get(M, K) -> get(M, K, undefined).

get(M, K, Default) ->
    case M of
        #{K := V} -> V;
        _ ->
            case maps:find(atom_to_binary(K), M) of
                {ok, V} -> V;
                error -> Default
            end
    end.
