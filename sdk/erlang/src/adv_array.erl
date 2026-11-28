%% @doc `array' views: a list of values with named index pointers.
%%
%% `adv:array(Ctx, Id, Items)'. Items are any JSON-able terms (numbers, binaries, atoms, lists,
%% maps); a string given as a charlist is a list of integers, so pass binaries for text.
-module(adv_array).

-export([new/2, new/3, new/4]).
-export([title/2, prop/3]).
-export([set/3, push/2, pop/1, insert/3, remove/2, swap/3, pointer/3,
         highlight/3, clear_highlight/1, clear_highlight/2, clear_highlights/1, snapshot/2]).

-import(adv_view, [text/1, is_none/1, int/1, list/1]).

new(Ctx, Id) -> new(Ctx, Id, [], #{}).
new(Ctx, Id, Items) -> new(Ctx, Id, Items, #{}).

%% @doc An array view. `Opts' is a title or `#{title => T, props => #{...}}'.
new(Ctx, Id, Items, Opts) ->
    adv_view:new(Ctx, array, Id, fun() -> data(Items) end, Opts).

data(Items) -> #{items => list(Items)}.

title(V, T) -> adv_view:title(V, T).
prop(V, K, X) -> adv_view:prop(V, K, X).

set({adv_view, array, Id}, I, V) -> adv_emit:op(Id, #{op => set, i => int(I), v => V});
set(adv_null_view, _, _) -> ok.

push({adv_view, array, Id}, V) -> adv_emit:op(Id, #{op => push, v => V});
push(adv_null_view, _) -> ok.

pop({adv_view, array, Id}) -> adv_emit:op(Id, #{op => pop});
pop(adv_null_view) -> ok.

insert({adv_view, array, Id}, I, V) -> adv_emit:op(Id, #{op => insert, i => int(I), v => V});
insert(adv_null_view, _, _) -> ok.

remove({adv_view, array, Id}, I) -> adv_emit:op(Id, #{op => remove, i => int(I)});
remove(adv_null_view, _) -> ok.

swap({adv_view, array, Id}, I, J) -> adv_emit:op(Id, #{op => swap, i => int(I), j => int(J)});
swap(adv_null_view, _, _) -> ok.

%% @doc A named index pointer (`lo', `hi'); `I = undefined' (or `nil') removes it.
pointer({adv_view, array, Id}, Name, I) ->
    adv_emit:op(Id, #{op => pointer, name => text(Name),
                      i => case is_none(I) of true -> null; false -> int(I) end});
pointer(adv_null_view, _, _) ->
    ok.

highlight({adv_view, array, Id}, Indices, Style) ->
    adv_emit:op(Id, #{op => highlight, indices => [int(I) || I <- Indices],
                      style => text(Style)});
highlight(adv_null_view, _, _) ->
    ok.

clear_highlight(V) -> adv_view:clear_highlight(V).
clear_highlight(V, Style) -> adv_view:clear_highlight(V, Style).
clear_highlights(V) -> adv_view:clear_highlights(V).

%% @doc Replace all items.
snapshot({adv_view, array, Id}, Items) -> adv_emit:replace(Id, data(Items));
snapshot(adv_null_view, _) -> ok.
