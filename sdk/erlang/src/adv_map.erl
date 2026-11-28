%% @doc `map' views: key/value entries (good for registers). Keys are text; values any JSON.
%%
%% `adv:map(Ctx, Id, Entries)', where `Entries' is a map or a list of `{K, V}' / `[K, V]' pairs.
-module(adv_map).

-export([new/2, new/3, new/4]).
-export([title/2, prop/3, sorted/1, sorted/2]).
-export([set/3, delete/2, clear/1, update/2,
         highlight/3, clear_highlight/1, clear_highlight/2, clear_highlights/1, snapshot/2]).

-import(adv_view, [text/1, is_none/1]).

new(Ctx, Id) -> new(Ctx, Id, [], #{}).
new(Ctx, Id, Entries) -> new(Ctx, Id, Entries, #{}).

%% @doc A map view. `Opts' is a title or `#{title => T, props => #{...}}'.
new(Ctx, Id, Entries, Opts) ->
    adv_view:new(Ctx, map, Id, fun() -> data(Entries) end, Opts).

data(Entries) -> #{entries => [[K, V] || {K, V} <- entries(Entries)]}.

entries(M) when is_map(M) -> entries(maps:to_list(M));
entries(L) when is_list(L) ->
    [case E of
         {K, V} -> {text(K), V};
         [K, V] -> {text(K), V}
     end || E <- L];
entries(T) ->
    case is_none(T) of
        true -> [];
        false -> erlang:error({badarg, T})
    end.

title(V, T) -> adv_view:title(V, T).
prop(V, K, X) -> adv_view:prop(V, K, X).

%% @doc Show the entries sorted by key.
sorted(V) -> sorted(V, true).
sorted(V, On) -> adv_view:prop(V, sorted, On =:= true).

set({adv_view, map, Id}, K, V) -> adv_emit:op(Id, #{op => set, k => text(K), v => V});
set(adv_null_view, _, _) -> ok.

delete({adv_view, map, Id}, K) -> adv_emit:op(Id, #{op => del, k => text(K)});
delete(adv_null_view, _) -> ok.

clear({adv_view, map, Id}) -> adv_emit:op(Id, #{op => clear});
clear(adv_null_view) -> ok.

%% @doc `set/3' for every entry of a map or pair list.
update({adv_view, map, _} = V, Entries) ->
    lists:foreach(fun({K, X}) -> set(V, K, X) end, entries(Entries));
update(adv_null_view, _) ->
    ok.

highlight({adv_view, map, Id}, Keys, Style) ->
    adv_emit:op(Id, #{op => highlight, keys => [text(K) || K <- Keys], style => text(Style)});
highlight(adv_null_view, _, _) ->
    ok.

clear_highlight(V) -> adv_view:clear_highlight(V).
clear_highlight(V, Style) -> adv_view:clear_highlight(V, Style).
clear_highlights(V) -> adv_view:clear_highlights(V).

%% @doc Replace all entries.
snapshot({adv_view, map, Id}, Entries) -> adv_emit:replace(Id, data(Entries));
snapshot(adv_null_view, _) -> ok.
