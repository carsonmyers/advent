%% @doc `series' views: named numeric series plotted against their index.
%%
%% `adv:series(Ctx, Id)' or `adv:series(Ctx, Id, #{<<"cost">> => [1, 2.5]})' (a map or
%% `{Name, Values}' list).
-module(adv_series).

-export([new/2, new/3, new/4]).
-export([title/2, prop/3]).
-export([push/3, clear/1, clear/2, clear_all/1, snapshot/2]).

-import(adv_view, [text/1, is_none/1, num/1, list/1]).

new(Ctx, Id) -> new(Ctx, Id, #{}, #{}).
new(Ctx, Id, Series) -> new(Ctx, Id, Series, #{}).

%% @doc A series view. `Opts' is a title or `#{title => T, props => #{...}}'.
new(Ctx, Id, Series, Opts) ->
    adv_view:new(Ctx, series, Id, fun() -> data(Series) end, Opts).

data(M) when is_map(M) -> data(maps:to_list(M));
data(L) ->
    #{series => maps:from_list([{text(K), [num(X) || X <- list(Vs)]} || {K, Vs} <- list(L)])}.

title(V, T) -> adv_view:title(V, T).
prop(V, K, X) -> adv_view:prop(V, K, X).

%% @doc Append `V' to series `Name'.
push({adv_view, series, Id}, Name, V) ->
    adv_emit:op(Id, #{op => push, name => text(Name), v => num(V)});
push(adv_null_view, _, _) ->
    ok.

%% @doc Clear every series.
clear({adv_view, series, Id}) -> adv_emit:op(Id, #{op => clear});
clear(adv_null_view) -> ok.

%% @doc Clear one series (`undefined'/`nil': all).
clear({adv_view, series, Id} = V, Name) ->
    case is_none(Name) of
        true -> clear(V);
        false -> adv_emit:op(Id, #{op => clear, name => text(Name)})
    end;
clear(adv_null_view, _) ->
    ok.

clear_all(V) -> clear(V).

snapshot({adv_view, series, Id}, Series) -> adv_emit:replace(Id, data(Series));
snapshot(adv_null_view, _) -> ok.
