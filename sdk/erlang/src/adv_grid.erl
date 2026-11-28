%% @doc `grid' views: a 2D board of single-character (or short text) cells.
%%
%% Coordinates are `X' = column, `Y' = row; points may be `{X, Y}' or `[X, Y]'. Create one with
%% `adv:grid(Ctx, Id, Rows)' (or {@link new/3}):
%% ```
%% G = adv_grid:palette(adv:grid(Ctx, map, adv:lines(Input), <<"Map">>), #{$# => <<"#666666">>}),
%% adv_grid:set(G, 1, 0, $@),
%% adv_grid:highlight(G, [{1, 0}], frontier),
%% adv:frame(Ctx, <<"step 1">>).
%% '''
%% `Rows' may be a binary with newlines, a list of rows, or `[]'. A row is a binary or string
%% (one cell per character) or a list of cells (each cell a binary, string, atom or number).
%% Shorter rows are padded with spaces.
%%
%% Cell values: binaries and strings as they are; an integer >= 32 that is a printable character
%% is that character (`$@', or a byte from `binary:at(Row, X)'), and smaller integers are their
%% digits (`0'..`9' give `"0"'..`"9"', handy for height maps). Use `integer_to_binary(N)' to
%% show a larger number.
-module(adv_grid).

-export([new/2, new/3, new/4, rows/1, data/1]).
-export([title/2, prop/3, palette/2, cell_width/2, rulers/1, rulers/2]).
-export([set/3, set/4, set_many/2, fill/2, resize/3, resize/4,
         highlight/3, clear_highlight/1, clear_highlight/2, clear_highlights/1,
         marker/3, marker/4, marker/5, clear_markers/1, snapshot/2]).

-import(adv_view, [text/1, is_none/1, point/1, int/1]).

%% @equiv new(Ctx, Id, [], #{})
new(Ctx, Id) -> new(Ctx, Id, [], #{}).
%% @equiv new(Ctx, Id, Rows, #{})
new(Ctx, Id, Rows) -> new(Ctx, Id, Rows, #{}).

%% @doc A grid view. `Opts' is a title or `#{title => T, props => #{...}}'.
new(Ctx, Id, Rows, Opts) ->
    adv_view:new(Ctx, grid, Id, fun() -> data(rows(Rows)) end, Opts).

%% @doc Normalize `Rows' to a list of rows of cell binaries, padded to the same width.
rows(B) when is_binary(B) ->
    pad([row(L) || L <- adv:lines(B)]);
rows(L) when is_list(L) ->
    case L =/= [] andalso io_lib:printable_unicode_list(L) of
        true -> rows(unicode:characters_to_binary(L));
        false -> pad([row(R) || R <- L])
    end;
rows(T) ->
    case is_none(T) of
        true -> [];
        false -> erlang:error({badarg, T})
    end.

row(B) when is_binary(B) ->
    case unicode:characters_to_list(B) of
        Cs when is_list(Cs) -> [<<C/utf8>> || C <- Cs];
        _ -> [unicode:characters_to_binary([C], latin1) || <<C>> <= B]
    end;
row(L) when is_list(L) ->
    case L =/= [] andalso io_lib:printable_unicode_list(L) of
        true -> [<<C/utf8>> || C <- L];
        false -> [cell(V) || V <- L]
    end.

pad(Rows) ->
    W = lists:foldl(fun(R, M) -> max(length(R), M) end, 0, Rows),
    [case length(R) of
         W -> R;
         N -> R ++ lists:duplicate(W - N, <<" ">>)
     end || R <- Rows].

%% @doc Snapshot data for normalized rows: `#{rows => [...]}' when every cell is one character,
%% else `#{cells => [[...]]}'.
data(Rows) ->
    case lists:all(fun(R) -> lists:all(fun is_char/1, R) end, Rows) of
        true -> #{rows => [iolist_to_binary(R) || R <- Rows]};
        false -> #{cells => Rows}
    end.

is_char(<<_/utf8>>) -> true;
is_char(_) -> false.

cell(C) when is_integer(C), C >= 32 ->
    case io_lib:printable_unicode_list([C]) of
        true -> <<C/utf8>>;
        false -> integer_to_binary(C)
    end;
cell(V) -> text(V).

%% ---------------------------------------------------------------------------- builders

title(V, T) -> adv_view:title(V, T).
prop(V, K, X) -> adv_view:prop(V, K, X).

%% @doc Cell value -> style or `#rrggbb': `#{<<"#">> => <<"#555555">>, $O => good}'.
palette(V, Palette) when is_map(Palette) ->
    palette(V, maps:to_list(Palette));
palette(V, Palette) when is_list(Palette) ->
    adv_view:prop(V, palette, maps:from_list([{cell(K), text(S)} || {K, S} <- Palette])).

cell_width(V, W) -> adv_view:prop(V, cell_width, int(W)).

rulers(V) -> rulers(V, true).
rulers(V, On) -> adv_view:prop(V, rulers, On =:= true).

%% ---------------------------------------------------------------------------- ops

%% @doc `set(G, {X, Y}, V)'.
set(G, P, V) ->
    [X, Y] = point(P),
    set(G, X, Y, V).

%% @doc Set cell `(X, Y)' to `V'.
set({adv_view, grid, Id}, X, Y, V) when is_integer(X), is_integer(Y) ->
    adv_emit:op_json(Id, [<<"{\"op\":\"set\",\"x\":">>, integer_to_binary(X),
                          <<",\"y\":">>, integer_to_binary(Y),
                          <<",\"v\":">>, json:encode_binary(cell(V)), $}]);
set({adv_view, grid, _} = G, X, Y, V) ->
    set(G, int(X), int(Y), V);
set(adv_null_view, _, _, _) ->
    ok.

%% @doc Set many cells: `[{X, Y, V}]' triples or `[{{X, Y}, V}]' pairs (lists work too).
set_many({adv_view, grid, Id}, Cells) ->
    adv_emit:op(Id, #{op => set_many, cells => [triple(C) || C <- Cells]});
set_many(adv_null_view, _) ->
    ok.

triple({P, V}) -> point(P) ++ [cell(V)];
triple([P, V]) when is_tuple(P); is_list(P) -> point(P) ++ [cell(V)];
triple({X, Y, V}) -> [int(X), int(Y), cell(V)];
triple([X, Y, V]) -> [int(X), int(Y), cell(V)].

%% @doc Set every cell to `V'.
fill({adv_view, grid, Id}, V) -> adv_emit:op(Id, #{op => fill, v => cell(V)});
fill(adv_null_view, _) -> ok.

%% @doc Resize (new cells are spaces).
resize(G, W, H) -> resize(G, W, H, undefined).

%% @doc Resize, filling new cells with `Fill'.
resize({adv_view, grid, Id}, W, H, Fill) ->
    Op = #{op => resize, width => int(W), height => int(H)},
    adv_emit:op(Id, case is_none(Fill) of
                        true -> Op;
                        false -> Op#{fill => cell(Fill)}
                    end);
resize(adv_null_view, _, _, _) ->
    ok.

%% @doc Highlight `Cells' (points) with `Style' until cleared.
highlight({adv_view, grid, Id}, Cells, Style) ->
    adv_emit:op(Id, #{op => highlight, cells => [point(P) || P <- Cells], style => text(Style)});
highlight(adv_null_view, _, _) ->
    ok.

clear_highlight(V) -> adv_view:clear_highlight(V).
clear_highlight(V, Style) -> adv_view:clear_highlight(V, Style).
clear_highlights(V) -> adv_view:clear_highlights(V).

%% @doc `marker(G, {X, Y}, Label)'.
marker(G, P, Label) ->
    [X, Y] = point(P),
    marker(G, X, Y, Label, undefined).

%% @doc `marker(G, X, Y, Label)' or `marker(G, {X, Y}, Label, Style)'.
marker(G, P, Label, Style) when is_tuple(P); is_list(P) ->
    [X, Y] = point(P),
    marker(G, X, Y, Label, Style);
marker(G, X, Y, Label) ->
    marker(G, X, Y, Label, undefined).

%% @doc A labelled marker at `(X, Y)' with an optional style.
marker({adv_view, grid, Id}, X, Y, Label, Style) ->
    Op = #{op => marker, x => int(X), y => int(Y), label => text(Label)},
    adv_emit:op(Id, case is_none(Style) of
                        true -> Op;
                        false -> Op#{style => text(Style)}
                    end);
marker(adv_null_view, _, _, _, _) ->
    ok.

clear_markers({adv_view, grid, Id}) -> adv_emit:op(Id, #{op => clear_markers});
clear_markers(adv_null_view) -> ok.

%% @doc Replace the whole grid (same `Rows' shapes as {@link new/3}).
snapshot({adv_view, grid, Id}, Rows) -> adv_emit:replace(Id, data(rows(Rows)));
snapshot(adv_null_view, _) -> ok.
