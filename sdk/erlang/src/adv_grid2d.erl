%% @doc Kit `Grid' (KIT.md §2 and §4): an immutable rectangular grid, stored as a tuple of row
%% tuples (O(1) `get'; `set' copies one row). Named `adv_grid2d' because `adv_grid' is the
%% grid *view* module.
%%
%% Points are `{X, Y}' (column, row; origin top-left) or `[X, Y]'; functions taking a point
%% also have an `X, Y' form. The grid is always the first argument, and functions that change
%% it return the new grid. Cells are any terms; {@link from_text/1} (= `adv_kit:grid/1') makes
%% one-character binaries (`<<"#">>', Elixir `"#"'). "No cell" is `undefined'.
%%
%% `show(G, Ctx, Id)' declares a grid view and returns a grid linked to it: from then on
%% `set'/`fill' on that grid (and the grids derived from it by `set'/`fill') also patch the view.
%% Below verbosity 2 `show' links nothing and costs nothing.
-module(adv_grid2d).
-compile({no_auto_import, [size/1]}).

-export([new/3, from_rows/1, from_rows/2, from_text/1, from_text/2, from_map/2, from_map/3]).
-export([width/1, height/1, size/1, get/2, get/3, at/2, at/3, get_wrap/2, get_wrap/3,
         in_bounds/2, in_bounds/3, set/3, set/4, fill/2, update/3, update/4]).
-export([find/2, find_all/2, count/2, neighbors4/2, neighbors4/3, neighbors8/2, neighbors8/3,
         positions/1, to_list/1, to_map/1, fold/3, rows/1, cols/1, row/2, col/2, transpose/1,
         rotate_cw/1, rotate_ccw/1, flip_h/1, flip_v/1, map/2, to_string/1]).
-export([show/3, show/4, view/1, unlink/1, is_grid/1]).

-export_type([grid/0]).

-record(adv_grid2d, {w = 0 :: non_neg_integer(), h = 0 :: non_neg_integer(),
                     rows = {} :: tuple(), view = undefined :: undefined | tuple()}).
-opaque grid() :: #adv_grid2d{}.

-define(G(W, H, Rows), #adv_grid2d{w = W, h = H, rows = Rows}).

%% ============================================================================ construction

%% @doc A `W' x `H' grid filled with `Fill'.
-spec new(non_neg_integer(), non_neg_integer(), term()) -> grid().
new(W, H, Fill) ->
    ?G(W, H, erlang:make_tuple(H, erlang:make_tuple(W, Fill))).

%% @doc From a list of rows: a row is a binary or string (one cell per character, as binaries)
%% or a list of cells. Short rows are padded with `<<" ">>'.
from_rows(Rows) -> from_rows(Rows, <<" ">>).

%% @doc {@link from_rows/1} with a padding cell.
from_rows(Rows0, Pad) ->
    Rows = [row_cells(R) || R <- Rows0],
    W = lists:max([0 | [length(R) || R <- Rows]]),
    Ts = [list_to_tuple(R ++ lists:duplicate(W - length(R), Pad)) || R <- Rows],
    ?G(W, length(Ts), list_to_tuple(Ts)).

row_cells(B) when is_binary(B) -> adv_kit:chars(B);
row_cells(L) when is_list(L) ->
    case io_lib:printable_unicode_list(L) andalso L =/= [] of
        true -> adv_kit:chars(L);
        false -> L
    end.

%% @doc A char grid from `adv_kit:lines(Text)': one-character binaries, padded with `<<" ">>'.
-spec from_text(binary() | string()) -> grid().
from_text(Text) -> from_rows([adv_kit:chars(L) || L <- adv_kit:lines(Text)]).

%% @doc Like {@link from_text/1}, mapping every character (padding included) through `F'.
from_text(Text, F) -> map(from_text(Text), F).

%% @doc From a map `#{{X, Y} => Cell}': the bounding box from `{0, 0}' to the largest
%% coordinates, missing cells `Fill' (default `<<".">>').
from_map(M, Fill) ->
    Ks = maps:keys(M),
    W = lists:max([0 | [X + 1 || {X, _} <- Ks]]),
    H = lists:max([0 | [Y + 1 || {_, Y} <- Ks]]),
    from_map(M, Fill, {W, H}).

%% @doc From a map, with an explicit `{W, H}'; keys outside are ignored.
from_map(M, Fill, {W, H}) ->
    Rows = [list_to_tuple([maps:get({X, Y}, M, Fill) || X <- seq(W)]) || Y <- seq(H)],
    ?G(W, H, list_to_tuple(Rows)).

%% ============================================================================ access

width(#adv_grid2d{w = W}) -> W.
height(#adv_grid2d{h = H}) -> H.
%% @doc `{Width, Height}'.
size(#adv_grid2d{w = W, h = H}) -> {W, H}.

is_grid(G) -> is_record(G, adv_grid2d).

%% @doc The cell at a point, or `undefined' outside.
get(G, P) -> {X, Y} = pt(P), get(G, X, Y).

%% @doc The cell at `(X, Y)', or `undefined' outside.
get(#adv_grid2d{w = W, h = H, rows = R}, X, Y)
  when is_integer(X), is_integer(Y), X >= 0, Y >= 0, X < W, Y < H ->
    element(X + 1, element(Y + 1, R));
get(#adv_grid2d{}, X, Y) when is_integer(X), is_integer(Y) ->
    undefined.

%% @doc The cell at a point; errors with `{out_of_bounds, {X, Y}}' outside.
at(G, P) -> {X, Y} = pt(P), at(G, X, Y).

at(G, X, Y) ->
    case in_bounds(G, X, Y) of
        true -> get(G, X, Y);
        false -> erlang:error({out_of_bounds, {X, Y}})
    end.

%% @doc The cell with both coordinates wrapped modulo the size (negatives too).
get_wrap(G, P) -> {X, Y} = pt(P), get_wrap(G, X, Y).

get_wrap(#adv_grid2d{w = W, h = H, rows = R}, X, Y) ->
    element(mod(X, W) + 1, element(mod(Y, H) + 1, R)).

in_bounds(G, P) -> {X, Y} = pt(P), in_bounds(G, X, Y).

in_bounds(#adv_grid2d{w = W, h = H}, X, Y) ->
    X >= 0 andalso Y >= 0 andalso X < W andalso Y < H.

%% @doc A grid with the cell at a point set to `V' (and the shown view patched).
set(G, P, V) -> {X, Y} = pt(P), set(G, X, Y, V).

-spec set(grid(), integer(), integer(), term()) -> grid().
set(#adv_grid2d{w = W, h = H, rows = R, view = View} = G, X, Y, V)
  when is_integer(X), is_integer(Y), X >= 0, Y >= 0, X < W, Y < H ->
    Row = element(Y + 1, R),
    View =:= undefined orelse adv_grid:set(View, X, Y, cell_text(V)),
    G#adv_grid2d{rows = setelement(Y + 1, R, setelement(X + 1, Row, V))};
set(#adv_grid2d{}, X, Y, _) ->
    erlang:error({out_of_bounds, {X, Y}}).

%% @doc `set(G, P, F(get(G, P)))'.
update(G, P, F) -> {X, Y} = pt(P), update(G, X, Y, F).

update(G, X, Y, F) -> set(G, X, Y, F(at(G, X, Y))).

%% @doc Every cell set to `V'.
fill(#adv_grid2d{w = W, h = H, view = View} = G, V) ->
    View =:= undefined orelse adv_grid:fill(View, cell_text(V)),
    G#adv_grid2d{rows = erlang:make_tuple(H, erlang:make_tuple(W, V))}.

%% ============================================================================ queries

%% @doc The first point (row-major) whose cell equals `V' (or satisfies `V' if it is a
%% `fun/1'), or `undefined'.
find(G, V) ->
    P = pred(V),
    find(G, P, 0, 0).

find(#adv_grid2d{h = H}, _, _, H) -> undefined;
find(#adv_grid2d{w = W} = G, P, W, Y) -> find(G, P, 0, Y + 1);
find(#adv_grid2d{rows = R} = G, P, X, Y) ->
    case P(element(X + 1, element(Y + 1, R))) of
        true -> {X, Y};
        false -> find(G, P, X + 1, Y)
    end.

%% @doc All matching points, row-major (`V' a value or a `fun/1').
find_all(G, V) ->
    P = pred(V),
    lists:reverse(fold(G, fun(Pos, C, Acc) ->
                                  case P(C) of true -> [Pos | Acc]; false -> Acc end
                          end, [])).

%% @doc The number of matching cells (`V' a value or a `fun/1').
count(G, V) ->
    P = pred(V),
    fold(G, fun(_, C, N) -> case P(C) of true -> N + 1; false -> N end end, 0).

pred(F) when is_function(F, 1) -> F;
pred(V) -> fun(C) -> C =:= V end.

%% @doc In-bounds 4-neighbors, in the order N, E, S, W.
neighbors4(G, P) -> {X, Y} = pt(P), neighbors4(G, X, Y).

neighbors4(G, X, Y) ->
    [Q || {QX, QY} = Q <- [{X, Y - 1}, {X + 1, Y}, {X, Y + 1}, {X - 1, Y}],
          in_bounds(G, QX, QY)].

%% @doc In-bounds 8-neighbors, in the order N, NE, E, SE, S, SW, W, NW.
neighbors8(G, P) -> {X, Y} = pt(P), neighbors8(G, X, Y).

neighbors8(G, X, Y) ->
    [Q || {QX, QY} = Q <- adv_point:neighbors8({X, Y}), in_bounds(G, QX, QY)].

%% @doc All points, row-major.
positions(#adv_grid2d{w = W, h = H}) -> [{X, Y} || Y <- seq(H), X <- seq(W)].

%% @doc `[{{X, Y}, Cell}]', row-major.
to_list(G) -> lists:reverse(fold(G, fun(P, C, Acc) -> [{P, C} | Acc] end, [])).

%% @doc `#{{X, Y} => Cell}'.
to_map(G) -> maps:from_list(to_list(G)).

%% @doc Fold `F({X, Y}, Cell, Acc)' over the cells, row-major.
fold(#adv_grid2d{w = W, h = H, rows = R}, F, Acc0) ->
    lists:foldl(fun(Y, Acc1) ->
                        Row = element(Y + 1, R),
                        lists:foldl(fun(X, Acc) -> F({X, Y}, element(X + 1, Row), Acc) end,
                                    Acc1, seq(W))
                end, Acc0, seq(H)).

%% @doc The rows as lists of cells.
rows(#adv_grid2d{rows = R}) -> [tuple_to_list(Row) || Row <- tuple_to_list(R)].

%% @doc The columns as lists of cells.
cols(G) -> rows(transpose(G)).

row(#adv_grid2d{rows = R}, Y) -> tuple_to_list(element(Y + 1, R)).

col(#adv_grid2d{h = H, rows = R}, X) -> [element(X + 1, element(Y + 1, R)) || Y <- seq(H)].

%% @doc Rows become columns (unlinked from any view, like every derived shape).
transpose(#adv_grid2d{w = W, h = H} = G) ->
    ?G(H, W, list_to_tuple([list_to_tuple(col(G, X)) || X <- seq(W)])).

%% @doc Rotated 90 degrees clockwise.
rotate_cw(G) -> flip_h(transpose(G)).

%% @doc Rotated 90 degrees counter-clockwise.
rotate_ccw(G) -> flip_v(transpose(G)).

%% @doc Mirrored left-right.
flip_h(#adv_grid2d{w = W, h = H, rows = R}) ->
    ?G(W, H, list_to_tuple([list_to_tuple(lists:reverse(tuple_to_list(Row)))
                            || Row <- tuple_to_list(R)])).

%% @doc Mirrored top-bottom.
flip_v(#adv_grid2d{w = W, h = H, rows = R}) ->
    ?G(W, H, list_to_tuple(lists:reverse(tuple_to_list(R)))).

%% @doc A new grid with `F(Cell)' (or `F({X, Y}, Cell)' for a `fun/2') in every cell.
map(#adv_grid2d{w = W, h = H, rows = R}, F) when is_function(F, 1) ->
    ?G(W, H, list_to_tuple([list_to_tuple([F(C) || C <- tuple_to_list(Row)])
                            || Row <- tuple_to_list(R)]));
map(#adv_grid2d{w = W, h = H, rows = R}, F) when is_function(F, 2) ->
    ?G(W, H, list_to_tuple([list_to_tuple([F({X, Y}, element(X + 1, element(Y + 1, R)))
                                           || X <- seq(W)])
                            || Y <- seq(H)])).

%% @doc Rows joined with `\n', each row its cells' text concatenated (binaries as they are,
%% integers in decimal).
-spec to_string(grid()) -> binary().
to_string(G) ->
    iolist_to_binary(lists:join(<<"\n">>, [[cell_text(C) || C <- Row] || Row <- rows(G)])).

%% ============================================================================ views (§4)

%% @doc Declare grid view `Id' showing `G' and return `G' linked to it.
show(G, Ctx, Id) -> show(G, Ctx, Id, #{}).

%% @doc {@link show/3} with a title or `#{title => .., props => ..}' (as `adv:grid/4'), plus
%% `palette => #{Cell => Style}'.
show(#adv_grid2d{} = G, Ctx, Id, Opts0) ->
    case adv:viz(Ctx) of
        false ->
            G#adv_grid2d{view = undefined};
        true ->
            {Palette, Opts} = case Opts0 of
                #{palette := P} -> {P, maps:remove(palette, Opts0)};
                _ -> {undefined, Opts0}
            end,
            Rows = [[cell_text(C) || C <- Row] || Row <- rows(G)],
            V = adv:grid(Ctx, Id, Rows, Opts),
            Palette =:= undefined orelse
                adv_grid:palette(V, maps:from_list([{cell_text(K), S}
                                                    || {K, S} <- maps:to_list(Palette)])),
            G#adv_grid2d{view = V}
    end.

%% @doc The linked view handle (for `adv_grid:highlight/3', markers...), or `adv_null_view'.
view(#adv_grid2d{view = undefined}) -> adv_null_view;
view(#adv_grid2d{view = V}) -> V.

%% @doc The same grid, no longer patching its view.
unlink(G) -> G#adv_grid2d{view = undefined}.

%% ============================================================================ helpers

cell_text(B) when is_binary(B) -> B;
cell_text(I) when is_integer(I) -> integer_to_binary(I);
cell_text(T) -> adv_emit:to_text(T).

pt({X, Y}) -> {X, Y};
pt([X, Y]) -> {X, Y}.

seq(0) -> [];
seq(N) -> lists:seq(0, N - 1).

mod(_, 0) -> erlang:error(badarith);
mod(A, M) ->
    case A rem M of
        R when R < 0 -> R + M;
        R -> R
    end.
