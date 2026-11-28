%% @doc Kit directions (KIT.md §2 "Geometry"): the atoms `n', `e', `s', `w'.
%%
%% Functions taking a direction also accept anything {@link from_char/1} does (`$^', `<<"R">>',
%% `"w"', `'N''...).
-module(adv_dir).

-export([all/0, from_char/1, to_char/1, arrow/1, delta/1, turn_left/1, turn_right/1,
         reverse/1]).

-export_type([dir/0]).

-type dir() :: n | e | s | w.

%% @doc `[n, e, s, w]'.
all() -> [n, e, s, w].

%% @doc Parse `^>v<', `URDL' or `NESW' (letters case-insensitive): an integer char, a binary,
%% a charlist or an atom. Errors with `{bad_dir, C}' otherwise.
-spec from_char(term()) -> dir().
from_char(D) when D =:= n; D =:= e; D =:= s; D =:= w -> D;
from_char(C) when is_integer(C) ->
    case C of
        $^ -> n; $> -> e; $v -> s; $< -> w;
        _ when C =:= $N; C =:= $n; C =:= $U; C =:= $u -> n;
        _ when C =:= $E; C =:= $e; C =:= $R; C =:= $r -> e;
        _ when C =:= $S; C =:= $s; C =:= $D; C =:= $d -> s;
        _ when C =:= $W; C =:= $w; C =:= $L; C =:= $l -> w;
        _ -> erlang:error({bad_dir, C})
    end;
from_char(<<C/utf8>>) -> from_char(C);
from_char([C]) when is_integer(C) -> from_char(C);
from_char(A) when is_atom(A) ->
    case atom_to_binary(A) of
        <<_/utf8>> = B when byte_size(B) =< 4 -> from_char(B);
        _ -> erlang:error({bad_dir, A})
    end;
from_char(Other) -> erlang:error({bad_dir, Other}).

%% @doc `<<"N">>', `<<"E">>', `<<"S">>' or `<<"W">>'.
to_char(D) ->
    case from_char(D) of
        n -> <<"N">>; e -> <<"E">>; s -> <<"S">>; w -> <<"W">>
    end.

%% @doc `<<"^">>', `<<">">>', `<<"v">>' or `<<"<">>'.
arrow(D) ->
    case from_char(D) of
        n -> <<"^">>; e -> <<">">>; s -> <<"v">>; w -> <<"<">>
    end.

%% @doc `{DX, DY}': N = {0, -1}, E = {1, 0}, S = {0, 1}, W = {-1, 0}.
delta(D) ->
    case from_char(D) of
        n -> {0, -1}; e -> {1, 0}; s -> {0, 1}; w -> {-1, 0}
    end.

turn_left(D) ->
    case from_char(D) of
        n -> w; e -> n; s -> e; w -> s
    end.

turn_right(D) ->
    case from_char(D) of
        n -> e; e -> s; s -> w; w -> n
    end.

reverse(D) ->
    case from_char(D) of
        n -> s; e -> w; s -> n; w -> e
    end.
