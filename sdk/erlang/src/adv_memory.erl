%% @doc `memory' views: integer cells from a base address, with named pointers.
%%
%% `adv:memory(Ctx, Id, Cells)' or `adv:memory(Ctx, Id, Cells, #{title => .., base => 0})'.
-module(adv_memory).

-export([new/2, new/3, new/4]).
-export([title/2, prop/3, radix/2, width/2]).
-export([set/3, pointer/3, highlight/3, clear_highlight/1, clear_highlight/2,
         clear_highlights/1, snapshot/2, snapshot/3]).

-import(adv_view, [text/1, is_none/1, int/1, list/1]).

new(Ctx, Id) -> new(Ctx, Id, [], #{}).
new(Ctx, Id, Cells) -> new(Ctx, Id, Cells, #{}).

%% @doc A memory view. `Opts' is a title or a map with `title', `props' and `base'.
new(Ctx, Id, Cells, Opts) ->
    Base = case Opts of
        #{base := B} -> B;
        _ -> 0
    end,
    adv_view:new(Ctx, memory, Id, fun() -> data(Cells, Base) end, Opts).

data(Cells, Base) -> #{cells => [int(C) || C <- list(Cells)], base => int(Base)}.

title(V, T) -> adv_view:title(V, T).
prop(V, K, X) -> adv_view:prop(V, K, X).

%% @doc Display radix (2, 8, 10, 16).
radix(V, R) -> adv_view:prop(V, radix, int(R)).

%% @doc Cells per row.
width(V, W) -> adv_view:prop(V, width, int(W)).

set({adv_view, memory, Id}, Addr, V) ->
    adv_emit:op(Id, #{op => set, addr => int(Addr), v => int(V)});
set(adv_null_view, _, _) ->
    ok.

%% @doc A named address pointer (`ip', `sp'); `undefined'/`nil' removes it.
pointer({adv_view, memory, Id}, Name, Addr) ->
    adv_emit:op(Id, #{op => pointer, name => text(Name),
                      addr => case is_none(Addr) of true -> null; false -> int(Addr) end});
pointer(adv_null_view, _, _) ->
    ok.

highlight({adv_view, memory, Id}, Addrs, Style) ->
    adv_emit:op(Id, #{op => highlight, addrs => [int(A) || A <- Addrs], style => text(Style)});
highlight(adv_null_view, _, _) ->
    ok.

clear_highlight(V) -> adv_view:clear_highlight(V).
clear_highlight(V, Style) -> adv_view:clear_highlight(V, Style).
clear_highlights(V) -> adv_view:clear_highlights(V).

snapshot(V, Cells) -> snapshot(V, Cells, 0).

snapshot({adv_view, memory, Id}, Cells, Base) -> adv_emit:replace(Id, data(Cells, Base));
snapshot(adv_null_view, _, _) -> ok.
