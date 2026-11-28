%% conformance.escript: the kit conformance runner (sdk/spec/GUIDE.md).
%%! -noinput
%%
%% Usage (from the repo root): escript sdk/erlang/conformance.escript [-q]
%%
%% Compiles sdk/erlang/src/*.erl in memory (so it always tests the current sources and needs no
%% build step), runs every case of $ADV_SPEC_DIR/*.json (default sdk/spec/kit next to this SDK)
%% through the adapters below, and prints PASS/FAIL per case plus a summary. Exits 1 on any
%% failure, including an unknown adapter. ADV_CONFORMANCE_TRACE=1 prints stack traces.
-module(conformance).
-export([main/1]).

main(Args) ->
    Verbose = not lists:member("-q", Args),
    SdkDir = filename:dirname(filename:absname(escript:script_name())),
    load_sdk(filename:join(SdkDir, "src")),
    Dir = case os:getenv("ADV_SPEC_DIR") of
        D when is_list(D), D =/= "" -> D;
        _ -> filename:join([filename:dirname(SdkDir), "spec", "kit"])
    end,
    Files = lists:sort(filelib:wildcard(filename:join(Dir, "*.json"))),
    Files =:= [] andalso begin
        io:format(standard_error, "no spec files in ~ts~n", [Dir]),
        halt(1)
    end,
    {P, F} = lists:foldl(fun(File, Acc) -> run_file(File, Verbose, Acc) end, {0, 0}, Files),
    io:format("erlang kit conformance: ~b passed, ~b failed~n", [P, F]),
    halt(case F of 0 -> 0; _ -> 1 end).

load_sdk(Src) ->
    lists:foreach(
      fun(File) ->
              case compile:file(File, [binary, return_errors, report_warnings]) of
                  {ok, Mod, Bin} ->
                      {module, Mod} = code:load_binary(Mod, File, Bin);
                  {ok, Mod, Bin, _} ->
                      {module, Mod} = code:load_binary(Mod, File, Bin);
                  {error, Errs, _} ->
                      io:format(standard_error, "compile failed: ~ts~n~p~n", [File, Errs]),
                      halt(1)
              end
      end, lists:sort(filelib:wildcard(filename:join(Src, "*.erl")))).

run_file(File, Verbose, Acc0) ->
    {ok, Bin} = file:read_file(File),
    Suite = json:decode(Bin),
    Name = maps:get(<<"suite">>, Suite, list_to_binary(filename:basename(File))),
    lists:foldl(fun(Case, Acc) -> run_case(Name, Case, Verbose, Acc) end, Acc0,
                maps:get(<<"cases">>, Suite)).

run_case(Suite, Case, Verbose, {P, F}) ->
    Label = [Suite, $/, maps:get(<<"name">>, Case)],
    Expect = maps:get(<<"expect">>, Case, null),
    Fn = maps:get(<<"fn">>, Case),
    Input = maps:get(<<"input">>, Case, <<>>),
    Args = case maps:get(<<"args">>, Case, null) of
        null -> #{};
        A -> A
    end,
    try to_json(adapter(Fn, Input, Args)) of
        Got ->
            case same(Expect, Got) of
                true ->
                    Verbose andalso io:format("PASS ~ts~n", [Label]),
                    {P + 1, F};
                false ->
                    io:format("FAIL ~ts: expected ~ts got ~ts~n", [Label, enc(Expect), enc(Got)]),
                    {P, F + 1}
            end
    catch
        throw:{unknown_adapter, _} ->
            io:format("FAIL ~ts: unknown adapter ~ts~n", [Label, enc(Fn)]),
            {P, F + 1};
        Class:Reason:Stack ->
            io:format("FAIL ~ts: expected ~ts got exception ~p:~0tp~n",
                      [Label, enc(Expect), Class, Reason]),
            os:getenv("ADV_CONFORMANCE_TRACE") =/= false andalso
                io:format(standard_error, "~0tp~n", [Stack]),
            {P, F + 1}
    end.

enc(V) -> iolist_to_binary(json:encode(V)).

%% ---------------------------------------------------------------------------- adapters

adapter(Fn, In, _) when Fn =:= <<"lines">>; Fn =:= <<"blocks">>; Fn =:= <<"words">>;
                        Fn =:= <<"ints">>; Fn =:= <<"uints">>; Fn =:= <<"floats">>;
                        Fn =:= <<"int_rows">>; Fn =:= <<"chars">> ->
    adv_kit:(binary_to_atom(Fn))(In);
adapter(<<"parse">>, In, #{<<"pattern">> := P}) -> adv_kit:parse(P, In);
adapter(<<"parse_lines">>, In, #{<<"pattern">> := P}) -> adv_kit:parse_lines(P, In);
adapter(<<"grid_dims">>, In, _) ->
    G = adv_kit:grid(In),
    [adv_grid2d:width(G), adv_grid2d:height(G)];
adapter(<<"grid_to_string">>, In, _) -> adv_grid2d:to_string(adv_kit:grid(In));
adapter(<<"grid_get">>, In, #{<<"x">> := X, <<"y">> := Y}) ->
    adv_grid2d:get(adv_kit:grid(In), X, Y);
adapter(<<"grid_get_wrap">>, In, #{<<"x">> := X, <<"y">> := Y}) ->
    adv_grid2d:get_wrap(adv_kit:grid(In), X, Y);
adapter(<<"grid_find">>, In, #{<<"v">> := V}) -> adv_grid2d:find(adv_kit:grid(In), V);
adapter(<<"grid_find_all">>, In, #{<<"v">> := V}) -> adv_grid2d:find_all(adv_kit:grid(In), V);
adapter(<<"grid_count">>, In, #{<<"v">> := V}) -> adv_grid2d:count(adv_kit:grid(In), V);
adapter(<<"grid_neighbors4">>, In, #{<<"x">> := X, <<"y">> := Y}) ->
    adv_grid2d:neighbors4(adv_kit:grid(In), X, Y);
adapter(<<"grid_neighbors8">>, In, #{<<"x">> := X, <<"y">> := Y}) ->
    adv_grid2d:neighbors8(adv_kit:grid(In), X, Y);
adapter(<<"grid_transpose">>, In, _) ->
    adv_grid2d:to_string(adv_grid2d:transpose(adv_kit:grid(In)));
adapter(<<"grid_rotate_cw">>, In, _) ->
    adv_grid2d:to_string(adv_grid2d:rotate_cw(adv_kit:grid(In)));
adapter(<<"grid_rotate_ccw">>, In, _) ->
    adv_grid2d:to_string(adv_grid2d:rotate_ccw(adv_kit:grid(In)));
adapter(<<"grid_rows">>, In, _) -> adv_grid2d:rows(adv_kit:grid(In));
adapter(<<"grid_cols">>, In, _) -> adv_grid2d:cols(adv_kit:grid(In));
adapter(<<"grid_set">>, In, #{<<"x">> := X, <<"y">> := Y, <<"v">> := V}) ->
    adv_grid2d:to_string(adv_grid2d:set(adv_kit:grid(In), X, Y, V));
adapter(<<"digit_grid">>, In, _) -> adv_grid2d:rows(adv_kit:digit_grid(In));
adapter(<<"manhattan">>, _, #{<<"a">> := A, <<"b">> := B}) -> adv_point:manhattan(A, B);
adapter(<<"dir_delta">>, _, #{<<"c">> := C}) -> adv_dir:delta(adv_dir:from_char(C));
adapter(<<"dir_turn">>, _, #{<<"c">> := C, <<"turn">> := T}) ->
    D = adv_dir:from_char(C),
    adv_dir:to_char(case T of
                        <<"left">> -> adv_dir:turn_left(D);
                        <<"right">> -> adv_dir:turn_right(D);
                        <<"reverse">> -> adv_dir:reverse(D)
                    end);
adapter(<<"dir_arrow">>, _, #{<<"c">> := C}) -> adv_dir:arrow(adv_dir:from_char(C));
adapter(<<"point_neighbors4">>, _, #{<<"p">> := P}) -> adv_point:neighbors4(P);
adapter(<<"point_sort">>, _, #{<<"points">> := Ps}) -> adv_point:sort(Ps);
adapter(<<"counter_most_common">>, In, _) ->
    adv_counter:most_common(adv_counter:new(adv_kit:words(In)));
adapter(<<"interval_merge">>, _, #{<<"intervals">> := Is}) -> adv_interval:merge(Is);
adapter(<<"interval_total">>, _, #{<<"intervals">> := Is}) ->
    lists:sum([adv_interval:len(I) || I <- adv_interval:merge(Is)]);
adapter(<<"interval_intersect">>, _, #{<<"a">> := A, <<"b">> := B}) ->
    adv_interval:intersect(A, B);
adapter(<<"interval_len">>, _, #{<<"a">> := A}) -> adv_interval:len(A);
adapter(<<"intervalset_ops">>, _, #{<<"ops">> := Ops}) ->
    S = lists:foldl(fun([<<"add">>, Lo, Hi], S0) -> adv_interval_set:add(S0, Lo, Hi);
                       ([<<"remove">>, Lo, Hi], S0) -> adv_interval_set:remove(S0, Lo, Hi)
                    end, adv_interval_set:new(), Ops),
    #{intervals => adv_interval_set:intervals(S), total => adv_interval_set:total(S)};
adapter(<<"union_find">>, _, #{<<"n">> := N, <<"unions">> := Us}) ->
    {MergesRev, UF} = lists:foldl(fun([A, B], {Ms, U0}) ->
                                          {M, U} = adv_union_find:union(U0, A, B),
                                          {[M | Ms], U}
                                  end, {[], adv_union_find:new(N)}, Us),
    #{groups => adv_union_find:groups(UF), sizes => adv_union_find:group_sizes(UF),
      merges => lists:reverse(MergesRev)};
adapter(<<"bfs_grid">>, In, Args) ->
    {_, Start, Goal, Nbrs} = grid_search(In, Args),
    Goal =:= undefined andalso error(no_goal),
    case adv_search:bfs(Start, Nbrs, Goal) of
        #{goal := undefined} -> null;
        #{cost := D, path := Path} -> #{dist => D, path_len => length(Path)}
    end;
adapter(<<"bfs_reachable">>, In, Args) ->
    {_, Start, _, Nbrs} = grid_search(In, Args),
    map_size(maps:get(dist, adv_search:bfs(Start, Nbrs)));
adapter(<<"dfs_order">>, _, #{<<"start">> := S, <<"edges">> := Es}) ->
    Adj = adjacency(Es),
    adv_search:dfs(S, fun(N) -> maps:get(N, Adj, []) end);
adapter(<<"dijkstra_digits">>, In, _) ->
    G = adv_kit:digit_grid(In),
    Goal = {adv_grid2d:width(G) - 1, adv_grid2d:height(G) - 1},
    Nbrs = fun(P) -> [{Q, adv_grid2d:get(G, Q)} || Q <- adv_grid2d:neighbors4(G, P)] end,
    maps:get(cost, adv_search:dijkstra({0, 0}, Nbrs, Goal));
adapter(<<"astar_grid">>, In, Args) ->
    {_, Start, Goal, Nbrs} = grid_search(In, Args),
    case adv_search:astar(Start, fun(P) -> [{Q, 1} || Q <- Nbrs(P)] end,
                          fun(P) -> adv_point:manhattan(P, Goal) end, Goal) of
        undefined -> null;
        #{cost := C} -> C
    end;
adapter(<<"flood_fill_size">>, In, #{<<"x">> := X, <<"y">> := Y}) ->
    length(adv_search:flood_fill(adv_kit:grid(In), {X, Y}));
adapter(<<"regions_sizes">>, In, _) ->
    lists:reverse(lists:sort([length(R) || R <- adv_search:regions(adv_kit:grid(In))]));
adapter(<<"topo_sort">>, _, #{<<"nodes">> := Ns, <<"edges">> := Es}) ->
    adv_search:topo_sort(Ns, Es);
adapter(<<"find_cycle_lcg">>, _, #{<<"start">> := S, <<"mul">> := Mul, <<"add">> := Add,
                                   <<"mod">> := Mod, <<"n">> := N}) ->
    Step = fun(X) -> (X * Mul + Add) rem Mod end,
    {Mu, Lam} = adv_kit:find_cycle(S, Step),
    #{mu => Mu, lambda => Lam, nth => adv_kit:nth_state(S, Step, N)};
adapter(<<"gcd">>, _, #{<<"a">> := A, <<"b">> := B}) -> adv_kit:gcd(A, B);
adapter(<<"lcm">>, _, #{<<"values">> := Vs}) -> adv_kit:lcm(Vs);
adapter(<<"crt">>, _, #{<<"residues">> := Rs, <<"moduli">> := Ms}) -> adv_kit:crt(Rs, Ms);
adapter(<<"shoelace">>, _, #{<<"points">> := Ps}) -> adv_kit:shoelace(Ps);
adapter(<<"lattice_points">>, _, #{<<"points">> := Ps}) -> adv_kit:lattice_points(Ps);
adapter(<<"combinations">>, _, #{<<"items">> := Is, <<"k">> := K}) ->
    adv_kit:combinations(Is, K);
adapter(<<"permutations">>, _, #{<<"items">> := Is}) -> adv_kit:permutations(Is);
adapter(<<"binary_search_square">>, _, #{<<"lo">> := Lo, <<"hi">> := Hi,
                                         <<"threshold">> := T}) ->
    adv_kit:binary_search(Lo, Hi, fun(X) -> X * X >= T end);
adapter(<<"count_paths_dag">>, _, #{<<"from">> := From, <<"to">> := To, <<"edges">> := Es}) ->
    Adj = adjacency(Es),
    Count = adv_kit:memoize(fun(_Self, N) when N =:= To -> 1;
                               (Self, N) -> lists:sum([Self(M) || M <- maps:get(N, Adj, [])])
                            end),
    Count(From);
adapter(Fn, _, _) ->
    throw({unknown_adapter, Fn}).

grid_search(In, #{<<"start">> := S, <<"wall">> := Wall} = Args) ->
    G = adv_kit:grid(In),
    Start = case adv_grid2d:find(G, S) of
        undefined -> error(no_start);
        P -> P
    end,
    Goal = case Args of
        #{<<"goal">> := GV} -> adv_grid2d:find(G, GV);
        _ -> undefined
    end,
    Nbrs = fun(P) -> [Q || Q <- adv_grid2d:neighbors4(G, P), adv_grid2d:get(G, Q) =/= Wall] end,
    {G, Start, Goal, Nbrs}.

adjacency(Edges) ->
    lists:foldl(fun([A, B], M) -> maps:update_with(A, fun(L) -> L ++ [B] end, [B], M) end,
                #{}, Edges).

%% ---------------------------------------------------------------------------- JSON

%% Kit results to JSON terms: tuples become lists, `undefined' null, map keys binaries.
to_json(undefined) -> null;
to_json(null) -> null;
to_json(B) when is_boolean(B) -> B;
to_json(A) when is_atom(A) -> atom_to_binary(A);
to_json(T) when is_tuple(T) -> [to_json(X) || X <- tuple_to_list(T)];
to_json(L) when is_list(L) -> [to_json(X) || X <- L];
to_json(M) when is_map(M) ->
    maps:from_list([{key(K), to_json(V)} || K := V <- M]);
to_json(V) -> V.

key(K) when is_binary(K) -> K;
key(K) when is_atom(K) -> atom_to_binary(K);
key(K) -> iolist_to_binary(io_lib:format("~0tp", [K])).

%% Deep equality: numbers numerically (floats within 1e-9 abs/rel), key order ignored.
same(A, B) when is_boolean(A); is_boolean(B) -> A =:= B;
same(A, B) when is_integer(A), is_integer(B) -> A =:= B;
same(A, B) when is_number(A), is_number(B) ->
    D = abs(A - B),
    D =< 1.0e-9 orelse D =< 1.0e-9 * max(abs(A), abs(B));
same(A, B) when is_list(A), is_list(B) ->
    length(A) =:= length(B) andalso lists:all(fun({X, Y}) -> same(X, Y) end, lists:zip(A, B));
same(A, B) when is_map(A), is_map(B) ->
    lists:sort(maps:keys(A)) =:= lists:sort(maps:keys(B))
        andalso lists:all(fun(K) -> same(maps:get(K, A), maps:get(K, B)) end, maps:keys(A));
same(A, B) -> A =:= B.
