%% @doc Custom-kind views (rendered by a plugin, JSON fallback otherwise). Data and ops are
%% opaque JSON terms (maps, lists, numbers, binaries).
%%
%% `adv:custom(Ctx, Kind, Id)', `adv:custom(Ctx, Kind, Id, Data)' (`Data' is the first
%% snapshot) or `adv:custom(Ctx, Kind, Id, Data, Opts)'.
-module(adv_custom).

-export([new/3, new/4, new/5]).
-export([title/2, prop/3]).
-export([op/2, patch/2, snapshot/2]).

-import(adv_view, [text/1, is_none/1]).

new(Ctx, Kind, Id) -> new(Ctx, Kind, Id, undefined, #{}).
new(Ctx, Kind, Id, Data) -> new(Ctx, Kind, Id, Data, #{}).

%% @doc A custom view of kind `Kind'. `Opts' is a title or `#{title => T, props => #{...}}'.
new(Ctx, Kind, Id, Data, Opts) ->
    D = case is_none(Data) of
        true -> none;
        false -> Data
    end,
    adv_view:new(Ctx, text(Kind), Id, fun() -> D end, Opts).

title(V, T) -> adv_view:title(V, T).
prop(V, K, X) -> adv_view:prop(V, K, X).

%% @doc Send one op (a map such as `#{op => <<"push">>, v => 1}').
op({adv_view, _, Id}, Op) -> adv_emit:op(Id, Op);
op(adv_null_view, _) -> ok.

patch(V, Op) -> op(V, Op).

%% @doc Replace the view's data.
snapshot({adv_view, _, Id}, Data) -> adv_emit:replace(Id, Data);
snapshot(adv_null_view, _) -> ok.
