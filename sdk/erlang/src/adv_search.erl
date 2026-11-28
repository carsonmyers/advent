%% @doc Kit graph searches (KIT.md §3, §4): `bfs', `dfs', `dijkstra', `astar', `flood_fill',
%% `regions', `topo_sort'.
%%
%% The searches are generic over the node type (any term; nodes are compared with `=:=' as map
%% keys) and take a neighbors callback: `fun(Node) -> [Node]' (bfs, dfs) or
%% `fun(Node) -> [{Node, Cost}]' (dijkstra, astar). A `Goal' is a node, a `fun(Node) -> boolean()',
%% or `undefined' (no goal: explore everything reachable).
%%
%% `Opts' (the last argument of the longest arity) may hold
%% `viz => {Ctx, ViewId}' or `{Ctx, ViewId, Every}' (and/or `every => N'): draw `frontier',
%% `visited' and finally `path' highlights on that grid view (e.g. one made by
%% `adv_grid2d:show/3'), with one `frame' per BFS layer or per `Every' pops. `ViewId' may also be a
%% view handle or a shown `adv_grid2d'. Nodes are drawn at `{X, Y}' (or `[X, Y]'), or at the first
%% element of a tuple node whose first element is `{X, Y}' (`{Pos, Dir}' states); other nodes
%% are not drawn. Below verbosity 2 the option costs nothing.
-module(adv_search).

-export([bfs/2, bfs/3, bfs/4, dfs/2, dijkstra/2, dijkstra/3, dijkstra/4, astar/4, astar/5,
         flood_fill/2, flood_fill/3, regions/1, topo_sort/2, path_to/2]).

-export_type([result/0]).

-type result() :: #{dist := #{term() => number()}, prev := #{term() => term()},
                    goal := term(), path := [term()] | undefined, cost := number() | undefined,
                    start := term()}.
%% `dist': node => distance for every node reached; `prev': node => predecessor (the start has
%% none); `goal': the goal found or `undefined'; `path': start..goal (both included) or
%% `undefined'; `cost': the goal's distance or `undefined'.

%% ============================================================================ bfs

%% @doc Breadth-first search from `Start', exploring everything reachable.
bfs(Start, Nbrs) -> bfs(Start, Nbrs, undefined, #{}).

%% @doc Breadth-first search, stopping at `Goal' (a node or predicate).
bfs(Start, Nbrs, Goal) -> bfs(Start, Nbrs, Goal, #{}).

-spec bfs(term(), fun((term()) -> [term()]), term(), map()) -> result().
bfs(Start, Nbrs, Goal, Opts) ->
    V = viz_make(Opts),
    viz_hl(V, [Start], frontier),
    viz_tick(V, 1, <<"bfs depth 0">>),
    bfs_layer([Start], 0, Nbrs, goal_fn(Goal), #{Start => 0}, #{}, V, Start).

bfs_layer([], _, _, _, Dist, Prev, V, Start) ->
    finish(V, Start, Dist, Prev, undefined);
bfs_layer(Layer, D, Nbrs, GF, Dist0, Prev0, V, Start) ->
    case bfs_scan(Layer, D + 1, Nbrs, GF, Dist0, Prev0, []) of
        {goal, G, Dist, Prev} ->
            finish(V, Start, Dist, Prev, {goal, G});
        {next, NextRev, Dist, Prev} ->
            Next = lists:reverse(NextRev),
            case V of
                undefined -> ok;
                _ ->
                    viz_clear(V, frontier),
                    viz_hl(V, Layer, visited),
                    viz_hl(V, Next, frontier),
                    viz_tick(V, D + 2, fun() -> <<"bfs depth ", (integer_to_binary(D + 1))/binary>> end)
            end,
            bfs_layer(Next, D + 1, Nbrs, GF, Dist, Prev, V, Start)
    end.

bfs_scan([], _, _, _, Dist, Prev, Next) ->
    {next, Next, Dist, Prev};
bfs_scan([N | T], D1, Nbrs, GF, Dist, Prev, Next) ->
    case GF(N) of
        true ->
            {goal, N, Dist, Prev};
        false ->
            {Dist2, Prev2, Next2} =
                lists:foldl(fun(M, {DA, PA, NA} = Acc) ->
                                    case DA of
                                        #{M := _} -> Acc;
                                        _ -> {DA#{M => D1}, PA#{M => N}, [M | NA]}
                                    end
                            end, {Dist, Prev, Next}, Nbrs(N)),
            bfs_scan(T, D1, Nbrs, GF, Dist2, Prev2, Next2)
    end.

%% ============================================================================ dfs

%% @doc Depth-first preorder from `Start', neighbors visited in the order given.
-spec dfs(term(), fun((term()) -> [term()])) -> [term()].
dfs(Start, Nbrs) -> dfs([Start], Nbrs, #{}, []).

dfs([], _, _, Order) ->
    lists:reverse(Order);
dfs([N | Stack], Nbrs, Seen, Order) ->
    case Seen of
        #{N := _} -> dfs(Stack, Nbrs, Seen, Order);
        _ ->
            Seen2 = Seen#{N => true},
            New = [M || M <- Nbrs(N), not is_map_key(M, Seen2)],
            dfs(New ++ Stack, Nbrs, Seen2, [N | Order])
    end.

%% ============================================================================ dijkstra / astar

%% @doc Dijkstra from `Start' over everything reachable; `Nbrs(N)' returns `[{Node, Cost}]' with
%% non-negative costs.
dijkstra(Start, Nbrs) -> dijkstra(Start, Nbrs, undefined, #{}).

%% @doc Dijkstra, stopping at `Goal' (a node or predicate).
dijkstra(Start, Nbrs, Goal) -> dijkstra(Start, Nbrs, Goal, #{}).

-spec dijkstra(term(), fun((term()) -> [{term(), number()}]), term(), map()) -> result().
dijkstra(Start, Nbrs, Goal, Opts) ->
    best_first(Start, Nbrs, goal_fn(Goal), undefined, viz_make(Opts)).

%% @doc A* search; `H(Node)' must be admissible. `#{cost := C, path := [Node]}' or `undefined'.
astar(Start, Nbrs, H, Goal) -> astar(Start, Nbrs, H, Goal, #{}).

-spec astar(term(), fun((term()) -> [{term(), number()}]), fun((term()) -> number()), term(),
            map()) -> #{cost := number(), path := [term()]} | undefined.
astar(Start, Nbrs, H, Goal, Opts) ->
    case best_first(Start, Nbrs, goal_fn(Goal), H, viz_make(Opts)) of
        #{goal := undefined} -> undefined;
        #{cost := C, path := P} -> #{cost => C, path => P}
    end.

best_first(Start, Nbrs, GF, H, V) ->
    F0 = case H of undefined -> 0; _ -> H(Start) end,
    Heap = gb_sets:singleton({F0, 0, 0, Start}),
    bf_loop(Heap, 1, 0, Nbrs, GF, H, #{Start => 0}, #{}, V, Start).

bf_loop(Heap, Seq, Pops, Nbrs, GF, H, Dist, Prev, V, Start) ->
    case gb_sets:is_empty(Heap) of
        true ->
            finish(V, Start, Dist, Prev, undefined);
        false ->
            {{_, _, G, N}, Heap1} = gb_sets:take_smallest(Heap),
            case G > maps:get(N, Dist) of
                true ->
                    bf_loop(Heap1, Seq, Pops, Nbrs, GF, H, Dist, Prev, V, Start);
                false ->
                    Pops1 = Pops + 1,
                    case V of
                        undefined -> ok;
                        _ ->
                            viz_hl(V, [N], visited),
                            viz_tick(V, Pops1, fun() -> <<"pop ", (integer_to_binary(Pops1))/binary>> end)
                    end,
                    case GF(N) of
                        true ->
                            finish(V, Start, Dist, Prev, {goal, N});
                        false ->
                            {Heap2, Seq2, Dist2, Prev2} =
                                lists:foldl(fun({M, W}, {HA, SA, DA, PA} = Acc) ->
                                                    ND = G + W,
                                                    case DA of
                                                        #{M := OD} when OD =< ND -> Acc;
                                                        _ ->
                                                            Pri = case H of
                                                                undefined -> ND;
                                                                _ -> ND + H(M)
                                                            end,
                                                            viz_hl(V, [M], frontier),
                                                            {gb_sets:add({Pri, SA, ND, M}, HA), SA + 1,
                                                             DA#{M => ND}, PA#{M => N}}
                                                    end
                                            end, {Heap1, Seq, Dist, Prev}, Nbrs(N)),
                            bf_loop(Heap2, Seq2, Pops1, Nbrs, GF, H, Dist2, Prev2, V, Start)
                    end
            end
    end.

%% ============================================================================ grids

%% @doc The 4-connected points of `Grid' reachable from `Start' through cells equal to the start
%% cell, in BFS order (`[]' if `Start' is outside).
flood_fill(Grid, Start) -> flood_fill(Grid, Start, #{}).

%% @doc {@link flood_fill/2} with `Opts': `same => fun(StartCell, Cell) -> boolean()' and `viz'.
-spec flood_fill(adv_grid2d:grid(), adv_point:point(), map()) -> [adv_point:point()].
flood_fill(Grid, Start0, Opts) ->
    Start = adv_point:new(Start0),
    case adv_grid2d:in_bounds(Grid, Start) of
        false ->
            [];
        true ->
            SV = adv_grid2d:get(Grid, Start),
            Ok = case Opts of
                #{same := Same} -> fun(C) -> Same(SV, C) end;
                _ -> fun(C) -> C =:= SV end
            end,
            V = viz_make(Opts),
            Out = ff_layer([Start], Grid, Ok, #{Start => true}, [[Start]], 1, V),
            viz_finish(V, undefined),
            Out
    end.

ff_layer(Layer, Grid, Ok, Seen0, Acc, Total, V) ->
    {NextRev, Seen} =
        lists:foldl(fun(P, A0) ->
                            lists:foldl(fun(Q, {NA, SA} = A) ->
                                                case is_map_key(Q, SA) orelse
                                                     not Ok(adv_grid2d:get(Grid, Q)) of
                                                    true -> A;
                                                    false -> {[Q | NA], SA#{Q => true}}
                                                end
                                        end, A0, adv_grid2d:neighbors4(Grid, P))
                    end, {[], Seen0}, Layer),
    Next = lists:reverse(NextRev),
    Total2 = Total + length(Next),
    case V of
        undefined -> ok;
        _ ->
            viz_clear(V, frontier),
            viz_hl(V, Layer, visited),
            viz_hl(V, Next, frontier),
            viz_tick(V, length(Acc), fun() -> <<"fill ", (integer_to_binary(Total2))/binary>> end)
    end,
    case Next of
        [] -> lists:append(lists:reverse(Acc));
        _ -> ff_layer(Next, Grid, Ok, Seen, [Next | Acc], Total2, V)
    end.

%% @doc All 4-connected groups of equal cells, each in BFS order, ordered by their first cell
%% (row-major).
-spec regions(adv_grid2d:grid()) -> [[adv_point:point()]].
regions(Grid) ->
    {Regions, _} =
        lists:foldl(fun(P, {Acc, Seen}) ->
                            case Seen of
                                #{P := _} -> {Acc, Seen};
                                _ ->
                                    V = adv_grid2d:get(Grid, P),
                                    {Reg, Seen2} = region([P], [], Grid, V, Seen#{P => true}, [P]),
                                    {[Reg | Acc], Seen2}
                            end
                    end, {[], #{}}, adv_grid2d:positions(Grid)),
    lists:reverse(Regions).

%% BFS with a two-list queue: `Queue' (in order) then `NextRev' (reversed).
region([], [], _, _, Seen, Acc) ->
    {lists:reverse(Acc), Seen};
region([], NextRev, Grid, V, Seen, Acc) ->
    region(lists:reverse(NextRev), [], Grid, V, Seen, Acc);
region([P | Queue], NextRev, Grid, V, Seen, Acc) ->
    New = [Q || Q <- adv_grid2d:neighbors4(Grid, P), not is_map_key(Q, Seen),
                adv_grid2d:get(Grid, Q) =:= V],
    Seen2 = lists:foldl(fun(Q, S) -> S#{Q => true} end, Seen, New),
    region(Queue, lists:reverse(New, NextRev), Grid, V, Seen2, lists:reverse(New, Acc)).

%% ============================================================================ topo_sort

%% @doc Kahn's algorithm: an edge `{A, B}' (or `[A, B]') puts `A' before `B'; ties go to the
%% smallest node (Erlang term order). Nodes only in `Edges' are included. `undefined' on a cycle.
-spec topo_sort([term()], [{term(), term()} | [term()]]) -> [term()] | undefined.
topo_sort(Nodes, Edges0) ->
    Edges = [edge(E) || E <- Edges0],
    Indeg0 = maps:from_list([{N, 0} || N <- Nodes]),
    {Indeg, Adj} =
        lists:foldl(fun({A, B}, {I, Ad}) ->
                            I1 = maps:update_with(B, fun(X) -> X + 1 end, 1,
                                                  maps:update_with(A, fun(X) -> X end, 0, I)),
                            {I1, maps:update_with(A, fun(L) -> [B | L] end, [B], Ad)}
                    end, {Indeg0, #{}}, Edges),
    Ready = gb_sets:from_list([N || N := 0 <- Indeg]),
    Adj2 = maps:map(fun(_, L) -> lists:reverse(L) end, Adj),
    kahn(Ready, Indeg, Adj2, [], map_size(Indeg)).

kahn(Ready, Indeg, Adj, Out, Total) ->
    case gb_sets:is_empty(Ready) of
        true when length(Out) =:= Total -> lists:reverse(Out);
        true -> undefined;
        false ->
            {N, R1} = gb_sets:take_smallest(Ready),
            {R2, I2} = lists:foldl(fun(M, {R, I}) ->
                                           D = maps:get(M, I) - 1,
                                           R3 = case D of 0 -> gb_sets:add(M, R); _ -> R end,
                                           {R3, I#{M => D}}
                                   end, {R1, Indeg}, maps:get(N, Adj, [])),
            kahn(R2, I2, Adj, [N | Out], Total)
    end.

edge({A, B}) -> {A, B};
edge([A, B]) -> {A, B}.

%% ============================================================================ results

%% @doc The path from the search's start to `Node' using a {@link bfs/4}/{@link dijkstra/4}
%% result, or `undefined' if `Node' was not reached.
path_to(#{dist := Dist, prev := Prev, start := Start}, Node) ->
    case is_map_key(Node, Dist) of
        true -> path(Prev, Start, Node);
        false -> undefined
    end.

path(Prev, Start, Goal) -> path(Prev, Start, Goal, []).

path(_, Start, Start, Acc) -> [Start | Acc];
path(Prev, Start, N, Acc) -> path(Prev, Start, maps:get(N, Prev), [N | Acc]).

finish(V, Start, Dist, Prev, Found) ->
    {Goal, Path, Cost} = case Found of
        {goal, G} -> {G, path(Prev, Start, G), maps:get(G, Dist)};
        undefined -> {undefined, undefined, undefined}
    end,
    viz_finish(V, Path),
    #{dist => Dist, prev => Prev, goal => Goal, path => Path, cost => Cost, start => Start}.

goal_fn(undefined) -> fun(_) -> false end;
goal_fn(nil) -> fun(_) -> false end;
goal_fn(F) when is_function(F, 1) -> F;
goal_fn(Target) -> fun(N) -> N =:= Target end.

%% ============================================================================ viz (§4)

viz_make(#{viz := Spec} = Opts) -> viz_spec(Spec, maps:get(every, Opts, undefined));
viz_make(_) -> undefined.

viz_spec({Ctx, Id}, Every) -> viz_spec({Ctx, Id, Every}, undefined);
viz_spec({Ctx, Id, Every0}, Every1) when is_map(Ctx) ->
    Every = case {Every0, Every1} of
        {E, _} when is_integer(E) -> E;
        {_, E} when is_integer(E) -> E;
        _ -> 1
    end,
    case adv:viz(Ctx) of
        false -> undefined;
        true ->
            View = case Id of
                {adv_view, _, _} -> Id;
                _ ->
                    case adv_grid2d:is_grid(Id) of
                        true -> adv_grid2d:view(Id);
                        false -> adv:find_view(Ctx, Id)
                    end
            end,
            case View of
                {adv_view, grid, _} -> {View, Ctx, max(1, Every)};
                _ ->
                    adv:warn(Ctx, <<"viz: no grid view ", (adv_emit:to_text(viewid(Id)))/binary,
                                    "; show the grid first (adv_grid2d:show/3)">>),
                    undefined
            end
    end;
viz_spec(_, _) -> undefined.

viewid({adv_view, _, Id}) -> Id;
viewid(Id) ->
    case adv_grid2d:is_grid(Id) of
        true -> <<"(unshown grid)">>;
        false -> Id
    end.

viz_hl(undefined, _, _) -> ok;
viz_hl({View, _, _}, Nodes, Style) ->
    case [P || N <- Nodes, P <- viz_pos(N)] of
        [] -> ok;
        Ps -> adv_grid:highlight(View, Ps, Style)
    end.

viz_clear({View, _, _}, Style) -> adv_grid:clear_highlight(View, Style).

viz_tick(undefined, _, _) -> ok;
viz_tick({_, Ctx, Every}, Tick, Label) ->
    case Tick rem Every of
        0 -> adv:frame(Ctx, Label);
        _ -> ok
    end.

viz_finish(undefined, _) -> ok;
viz_finish({_, Ctx, _} = V, Path) ->
    viz_clear(V, frontier),
    case Path of
        [_ | _] ->
            viz_hl(V, Path, path),
            adv:frame(Ctx, <<"path">>);
        _ ->
            adv:frame(Ctx, <<"done">>)
    end.

viz_pos({X, Y} = P) when is_integer(X), is_integer(Y) -> [P];
viz_pos([X, Y]) when is_integer(X), is_integer(Y) -> [{X, Y}];
viz_pos(T) when is_tuple(T), tuple_size(T) > 0 ->
    case element(1, T) of
        {X, Y} = P when is_integer(X), is_integer(Y) -> [P];
        _ -> []
    end;
viz_pos(_) -> [].
