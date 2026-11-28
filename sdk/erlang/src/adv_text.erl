%% @doc `text' views: a block of text.
-module(adv_text).

-export([new/2, new/3, new/4]).
-export([title/2, prop/3]).
-export([set/2, append/2, snapshot/2]).

-import(adv_view, [text/1]).

new(Ctx, Id) -> new(Ctx, Id, <<>>, #{}).
new(Ctx, Id, Text) -> new(Ctx, Id, Text, #{}).

%% @doc A text view. `Opts' is a title or `#{title => T, props => #{...}}'.
new(Ctx, Id, Text, Opts) ->
    adv_view:new(Ctx, text, Id, fun() -> #{text => text(Text)} end, Opts).

title(V, T) -> adv_view:title(V, T).
prop(V, K, X) -> adv_view:prop(V, K, X).

set({adv_view, text, Id}, Text) -> adv_emit:op(Id, #{op => set, text => text(Text)});
set(adv_null_view, _) -> ok.

append({adv_view, text, Id}, Text) -> adv_emit:op(Id, #{op => append, text => text(Text)});
append(adv_null_view, _) -> ok.

snapshot({adv_view, text, Id}, Text) -> adv_emit:replace(Id, #{text => text(Text)});
snapshot(adv_null_view, _) -> ok.
