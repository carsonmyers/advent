%% @doc `tree' views: labelled nodes with parents.
%%
%% `adv:tree(Ctx, Id, Nodes)', where a node is a map `#{id => .., label => .., parent => ..}'
%% (atom or binary keys; `label' defaults to the id, `parent' is optional) or a tuple
%% `{Id, Label}' / `{Id, Label, Parent}'.
-module(adv_tree).

-export([new/2, new/3, new/4]).
-export([title/2, prop/3]).
-export([add_node/2, add_node/3, add_node/4, set_label/3, remove/2,
         highlight/3, clear_highlight/1, clear_highlight/2, clear_highlights/1, snapshot/2]).

-import(adv_view, [text/1, is_none/1, list/1]).

new(Ctx, Id) -> new(Ctx, Id, [], #{}).
new(Ctx, Id, Nodes) -> new(Ctx, Id, Nodes, #{}).

%% @doc A tree view. `Opts' is a title or `#{title => T, props => #{...}}'.
new(Ctx, Id, Nodes, Opts) ->
    adv_view:new(Ctx, tree, Id, fun() -> data(Nodes) end, Opts).

data(Nodes) -> #{nodes => [mk_node(N) || N <- list(Nodes)]}.

mk_node(M) when is_map(M) ->
    Id = adv_view:get(M, id),
    mk_node(Id, adv_view:get(M, label, Id), adv_view:get(M, parent));
mk_node({Id, Label}) -> mk_node(Id, Label, undefined);
mk_node({Id, Label, Parent}) -> mk_node(Id, Label, Parent).

mk_node(Id, Label, Parent) ->
    N = #{id => text(Id), label => text(Label)},
    case is_none(Parent) of
        true -> N;
        false -> N#{parent => text(Parent)}
    end.

title(V, T) -> adv_view:title(V, T).
prop(V, K, X) -> adv_view:prop(V, K, X).

add_node(V, Id) -> add_node(V, Id, Id, undefined).
add_node(V, Id, Label) -> add_node(V, Id, Label, undefined).

%% @doc Add a node (a root when `Parent' is `undefined'/`nil').
add_node({adv_view, tree, VId}, Id, Label, Parent) ->
    adv_emit:op(VId, maps:merge(#{op => add_node}, mk_node(Id, Label, Parent)));
add_node(adv_null_view, _, _, _) ->
    ok.

set_label({adv_view, tree, VId}, Id, Label) ->
    adv_emit:op(VId, #{op => set_label, id => text(Id), label => text(Label)});
set_label(adv_null_view, _, _) ->
    ok.

%% @doc Remove the node and its subtree.
remove({adv_view, tree, VId}, Id) -> adv_emit:op(VId, #{op => remove, id => text(Id)});
remove(adv_null_view, _) -> ok.

highlight({adv_view, tree, VId}, Ids, Style) ->
    adv_emit:op(VId, #{op => highlight, ids => [text(I) || I <- Ids], style => text(Style)});
highlight(adv_null_view, _, _) ->
    ok.

clear_highlight(V) -> adv_view:clear_highlight(V).
clear_highlight(V, Style) -> adv_view:clear_highlight(V, Style).
clear_highlights(V) -> adv_view:clear_highlights(V).

%% @doc Replace all nodes.
snapshot({adv_view, tree, VId}, Nodes) -> adv_emit:replace(VId, data(Nodes));
snapshot(adv_null_view, _) -> ok.
