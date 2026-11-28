%% @doc `graph' views: nodes (optionally positioned) and edges.
%%
%% `adv:graph(Ctx, Id)' or `adv:graph(Ctx, Id, {Nodes, Edges})' (also `#{nodes => .., edges =>
%% ..}'). A node is an id, `{Id, Label}', `{Id, Label, X, Y}' or a map with `id', `label', `x',
%% `y' (atom or binary keys). An edge is `{From, To}', `{From, To, Label}' (lists work too) or a
%% map with `from', `to', `label'.
-module(adv_graph).

-export([new/2, new/3, new/4]).
-export([title/2, prop/3, directed/1, directed/2]).
-export([add_node/2, add_node/3, add_node/5, add_edge/3, add_edge/4,
         remove_node/2, remove_edge/3, set_label/3,
         highlight/4, highlight_nodes/3, highlight_edges/3,
         clear_highlight/1, clear_highlight/2, clear_highlights/1, snapshot/2, snapshot/3]).

-import(adv_view, [text/1, is_none/1, num/1, list/1]).

new(Ctx, Id) -> new(Ctx, Id, {[], []}, #{}).
new(Ctx, Id, Data) -> new(Ctx, Id, Data, #{}).

%% @doc A graph view. `Opts' is a title or `#{title => T, props => #{...}}'.
new(Ctx, Id, Data, Opts) ->
    adv_view:new(Ctx, graph, Id, fun() -> data(Data) end, Opts).

data({Nodes, Edges}) -> data(Nodes, Edges);
data(M) when is_map(M) -> data(adv_view:get(M, nodes, []), adv_view:get(M, edges, []));
data(T) ->
    case is_none(T) orelse T =:= [] of
        true -> data([], []);
        false -> erlang:error({badarg, T})
    end.

data(Nodes, Edges) ->
    #{nodes => [mk_node(N) || N <- list(Nodes)], edges => [edge(E) || E <- list(Edges)]}.

mk_node(M) when is_map(M) ->
    mk_node(adv_view:get(M, id), adv_view:get(M, label), adv_view:get(M, x), adv_view:get(M, y));
mk_node({Id, Label}) -> mk_node(Id, Label, undefined, undefined);
mk_node({Id, Label, X, Y}) -> mk_node(Id, Label, X, Y);
mk_node(Id) -> mk_node(Id, undefined, undefined, undefined).

mk_node(Id, Label, X, Y) ->
    N = opt(label, Label, fun adv_view:text/1, #{id => text(Id)}),
    opt(y, Y, fun adv_view:num/1, opt(x, X, fun adv_view:num/1, N)).

edge(M) when is_map(M) ->
    edge(adv_view:get(M, from), adv_view:get(M, to), adv_view:get(M, label));
edge({F, T}) -> edge(F, T, undefined);
edge({F, T, L}) -> edge(F, T, L);
edge([F, T]) -> edge(F, T, undefined);
edge([F, T, L]) -> edge(F, T, L).

edge(F, T, Label) ->
    opt(label, Label, fun adv_view:text/1, #{from => text(F), to => text(T)}).

opt(K, V, Conv, M) ->
    case is_none(V) of
        true -> M;
        false -> M#{K => Conv(V)}
    end.

pair({A, B}) -> [text(A), text(B)];
pair([A, B]) -> [text(A), text(B)].

title(V, T) -> adv_view:title(V, T).
prop(V, K, X) -> adv_view:prop(V, K, X).

%% @doc Draw edges as arrows.
directed(V) -> directed(V, true).
directed(V, On) -> adv_view:prop(V, directed, On =:= true).

add_node(V, Id) -> add_node(V, Id, undefined, undefined, undefined).
add_node(V, Id, Label) -> add_node(V, Id, Label, undefined, undefined).

%% @doc Add a node with an optional label and position.
add_node({adv_view, graph, VId}, Id, Label, X, Y) ->
    adv_emit:op(VId, #{op => add_node, node => mk_node(Id, Label, X, Y)});
add_node(adv_null_view, _, _, _, _) ->
    ok.

add_edge(V, From, To) -> add_edge(V, From, To, undefined).

add_edge({adv_view, graph, VId}, From, To, Label) ->
    adv_emit:op(VId, #{op => add_edge, edge => edge(From, To, Label)});
add_edge(adv_null_view, _, _, _) ->
    ok.

%% @doc Remove a node and its incident edges.
remove_node({adv_view, graph, VId}, Id) -> adv_emit:op(VId, #{op => remove_node, id => text(Id)});
remove_node(adv_null_view, _) -> ok.

remove_edge({adv_view, graph, VId}, From, To) ->
    adv_emit:op(VId, #{op => remove_edge, from => text(From), to => text(To)});
remove_edge(adv_null_view, _, _) ->
    ok.

set_label({adv_view, graph, VId}, Id, Label) ->
    adv_emit:op(VId, #{op => set_label, id => text(Id), label => text(Label)});
set_label(adv_null_view, _, _) ->
    ok.

%% @doc Highlight node ids and `{From, To}' edges with `Style'.
highlight({adv_view, graph, VId}, Nodes, Edges, Style) ->
    adv_emit:op(VId, #{op => highlight, nodes => [text(N) || N <- list(Nodes)],
                       edges => [pair(E) || E <- list(Edges)], style => text(Style)});
highlight(adv_null_view, _, _, _) ->
    ok.

highlight_nodes(V, Nodes, Style) -> highlight(V, Nodes, [], Style).
highlight_edges(V, Edges, Style) -> highlight(V, [], Edges, Style).

clear_highlight(V) -> adv_view:clear_highlight(V).
clear_highlight(V, Style) -> adv_view:clear_highlight(V, Style).
clear_highlights(V) -> adv_view:clear_highlights(V).

%% @doc Replace the graph: `snapshot(G, {Nodes, Edges})'.
snapshot({adv_view, graph, VId}, Data) -> adv_emit:replace(VId, data(Data));
snapshot(adv_null_view, _) -> ok.

snapshot(V, Nodes, Edges) -> snapshot(V, {Nodes, Edges}).
