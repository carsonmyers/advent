%% @doc The kit (sdk/spec/KIT.md): input shaping, `parse', number theory, combinatorics,
%% cycles, binary search and `memoize'. The data structures and searches live in their own
%% modules: `adv_grid2d' (Grid), `adv_point', `adv_dir', `adv_counter', `adv_interval',
%% `adv_interval_set', `adv_union_find' and `adv_search'.
%%
%% Text arguments are UTF-8 binaries (or charlists, converted); text results are binaries.
%% "No result" is `undefined'.
-module(adv_kit).

-export([lines/1, blocks/1, sections/1, words/1, chars/1, ints/1, uints/1, floats/1,
         int_rows/1, grid/1, digit_grid/1, parse/2, parse_lines/2, pattern/1]).
-export([gcd/2, lcm/1, lcm/2, crt/2, shoelace/1, lattice_points/1, combinations/2,
         permutations/1, binary_search/3, find_cycle/2, nth_state/3, memoize/1]).

-export_type([pattern/0]).

-opaque pattern() :: {adv_pattern, term(), [d | f | s], [atom()] | undefined}.

%% ============================================================================ input shaping

%% @doc Split on `\n', strip one trailing `\r' per line, drop trailing empty lines.
-spec lines(iodata() | string()) -> [binary()].
lines(Text) -> adv:lines(bin(Text)).

%% @doc Blocks separated by runs of blank lines, each its lines joined with `\n'.
-spec blocks(binary() | string()) -> [binary()].
blocks(Text) ->
    Ls = [strip_cr(L) || L <- binary:split(bin(Text), <<"\n">>, [global])],
    blocks(Ls, [], []).

blocks([], [], Acc) -> lists:reverse(Acc);
blocks([], Cur, Acc) -> lists:reverse([join(Cur) | Acc]);
blocks([<<>> | T], [], Acc) -> blocks(T, [], Acc);
blocks([<<>> | T], Cur, Acc) -> blocks(T, [], [join(Cur) | Acc]);
blocks([L | T], Cur, Acc) -> blocks(T, [L | Cur], Acc).

join(RevLines) -> iolist_to_binary(lists:join(<<"\n">>, lists:reverse(RevLines))).

%% @doc Alias of {@link blocks/1}.
sections(Text) -> blocks(Text).

%% @doc Split on any (Unicode) whitespace; no empty strings.
-spec words(binary() | string()) -> [binary()].
words(Text) ->
    [W || W <- re:split(bin(Text), re_mp(words), [{return, binary}]), W =/= <<>>].

%% @doc The Unicode scalar values of `S', each as a binary.
-spec chars(binary() | string()) -> [binary()].
chars(S) -> [<<C/utf8>> || <<C/utf8>> <= bin(S)].

%% @doc Every integer; a `-' is a sign only after a non-alphanumeric character (or at the start).
-spec ints(binary() | string()) -> [integer()].
ints(Text) -> [binary_to_integer(M) || M <- matches(bin(Text), int)].

%% @doc Every run of digits (signs ignored).
-spec uints(binary() | string()) -> [non_neg_integer()].
uints(Text) -> [binary_to_integer(M) || M <- matches(bin(Text), uint)].

%% @doc Like {@link ints/1}, matching `\d+(\.\d+)?'.
-spec floats(binary() | string()) -> [float()].
floats(Text) -> [to_float(M) || M <- matches(bin(Text), float)].

%% @doc {@link ints/1} of each of {@link lines/1}; empty lines give `[]'.
-spec int_rows(binary() | string()) -> [[integer()]].
int_rows(Text) -> [ints(L) || L <- lines(Text)].

%% @doc A char grid (`adv_grid2d'): each cell a one-character binary, short rows padded with
%% `<<" ">>'.
grid(Text) -> adv_grid2d:from_text(Text).

%% @doc A grid of digit values; non-digits (and padding) become -1.
digit_grid(Text) ->
    adv_grid2d:from_text(Text, fun(<<C>>) when C >= $0, C =< $9 -> C - $0;
                                  (_) -> -1
                               end).

matches(Text, Which) ->
    case re:run(Text, re_mp(Which), [global, {capture, first, binary}]) of
        {match, Ms} -> [M || [M] <- Ms];
        nomatch -> []
    end.

to_float(B) ->
    case binary:match(B, <<".">>) of
        nomatch -> float(binary_to_integer(B));
        _ -> binary_to_float(B)
    end.

%% Compiled regexes, compiled once per node and kept in persistent_term.
re_mp(Which) ->
    Key = {?MODULE, re, Which},
    case persistent_term:get(Key, undefined) of
        undefined ->
            Src = case Which of
                words -> <<"\\s+">>;
                int -> <<"(?<![^\\W_])-[0-9]+|[0-9]+">>;
                uint -> <<"[0-9]+">>;
                float -> <<"(?<![^\\W_])-[0-9]+(?:\\.[0-9]+)?|[0-9]+(?:\\.[0-9]+)?">>
            end,
            {ok, MP} = re:compile(Src, [unicode, ucp]),
            persistent_term:put(Key, MP),
            MP;
        MP ->
            MP
    end.

%% ---------------------------------------------------------------------------- parse

%% @doc scanf-style parse of the whole string `S'. Placeholders: `{}' (lazy text), `{:d}'
%% integer, `{:f}' float, `{:w}' non-space word; `{{'/`}}' are literal braces. Unnamed
%% placeholders give a list, named ones (`{x:d}') a map with atom keys. `undefined' if `S' does
%% not match. `Pattern' may also be a compiled {@link pattern/1}.
-spec parse(binary() | string() | pattern(), binary() | string()) ->
    list() | #{atom() => term()} | undefined.
parse(Pattern, S) -> run_pattern(cached(Pattern), bin(S)).

%% @doc {@link parse/2} applied to each of {@link lines/1}.
parse_lines(Pattern, Text) ->
    P = cached(Pattern),
    [run_pattern(P, L) || L <- lines(Text)].

%% @doc Compile a `parse' pattern (for reuse in hot loops). Errors with
%% `{bad_pattern, Reason, Pattern}' on an invalid pattern.
-spec pattern(binary() | string()) -> pattern().
pattern(Src0) ->
    Src = bin(Src0),
    {Re, Convs, Names} = compile_pattern(Src, Src, [], [], [], []),
    Named = [N || N <- Names, N =/= undefined],
    NameList = case Named of
        [] -> undefined;
        _ when length(Named) =:= length(Names) -> Named;
        _ -> erlang:error({bad_pattern, mixes_named_and_unnamed, Src})
    end,
    {ok, MP} = re:compile(iolist_to_binary([<<"\\A(?:">>, Re, <<")\\z">>]), [unicode, dotall]),
    {adv_pattern, MP, Convs, NameList}.

cached({adv_pattern, _, _, _} = P) -> P;
cached(Src0) ->
    Src = bin(Src0),
    Key = {?MODULE, pattern, Src},
    case get(Key) of
        undefined ->
            P = pattern(Src),
            put(Key, P),
            P;
        P ->
            P
    end.

compile_pattern(<<"{{", T/binary>>, Src, Re, Lit, Cs, Ns) ->
    compile_pattern(T, Src, Re, [${, $\\ | Lit], Cs, Ns);
compile_pattern(<<"}}", T/binary>>, Src, Re, Lit, Cs, Ns) ->
    compile_pattern(T, Src, Re, [$}, $\\ | Lit], Cs, Ns);
compile_pattern(<<"}", _/binary>>, Src, _, _, _, _) ->
    erlang:error({bad_pattern, unmatched_close_brace, Src});
compile_pattern(<<"{", T/binary>>, Src, Re, Lit, Cs, Ns) ->
    case binary:split(T, <<"}">>) of
        [Spec, Rest] ->
            {Name, Ty} = case binary:split(Spec, <<":">>) of
                [N, K] -> {N, K};
                [N] -> {N, <<>>}
            end,
            {Rx, Conv} = case Ty of
                <<>> -> {<<"(.*?)">>, s};
                <<"d">> -> {<<"(-?[0-9]+)">>, d};
                <<"f">> -> {<<"(-?[0-9]+(?:\\.[0-9]+)?)">>, f};
                <<"w">> -> {<<"(\\S+)">>, s};
                _ -> erlang:error({bad_pattern, {unknown_type, Ty}, Src})
            end,
            valid_name(Name) orelse erlang:error({bad_pattern, {bad_name, Name}, Src}),
            NameAtom = case Name of
                <<>> -> undefined;
                _ -> binary_to_atom(Name, utf8)
            end,
            compile_pattern(Rest, Src, [Rx, lists:reverse(Lit) | Re], [], [Conv | Cs],
                            [NameAtom | Ns]);
        [_] ->
            erlang:error({bad_pattern, unclosed_brace, Src})
    end;
compile_pattern(<<C, T/binary>>, Src, Re, Lit, Cs, Ns) ->
    Esc = case C < 128 andalso not is_alnum(C) of
        true -> [C, $\\];
        false -> [C]
    end,
    compile_pattern(T, Src, Re, Esc ++ Lit, Cs, Ns);
compile_pattern(<<>>, _Src, Re, Lit, Cs, Ns) ->
    {lists:reverse([lists:reverse(Lit) | Re]), lists:reverse(Cs), lists:reverse(Ns)}.

is_alnum(C) -> (C >= $a andalso C =< $z) orelse (C >= $A andalso C =< $Z)
                   orelse (C >= $0 andalso C =< $9).

valid_name(N) -> lists:all(fun(C) -> is_alnum(C) orelse C =:= $_ orelse C >= 128 end,
                           binary_to_list(N)).

run_pattern({adv_pattern, MP, Convs, Names}, S) ->
    case re:run(S, MP, [{capture, all_but_first, binary}]) of
        {match, Groups} ->
            Vals = lists:zipwith(fun conv/2, Convs, Groups),
            case Names of
                undefined -> Vals;
                _ -> maps:from_list(lists:zip(Names, Vals))
            end;
        match ->
            [];
        nomatch ->
            undefined
    end.

conv(s, B) -> B;
conv(d, B) -> binary_to_integer(B);
conv(f, B) -> to_float(B).

%% ============================================================================ math

%% @doc Greatest common divisor (non-negative).
-spec gcd(integer(), integer()) -> non_neg_integer().
gcd(A, 0) -> abs(A);
gcd(A, B) -> gcd(B, A rem B).

%% @doc Least common multiple of a list (1 for `[]'), non-negative.
-spec lcm([integer()]) -> non_neg_integer().
lcm(Values) -> lists:foldl(fun(V, Acc) -> lcm(Acc, V) end, 1, Values).

%% @doc Least common multiple of two integers.
lcm(0, _) -> 0;
lcm(_, 0) -> 0;
lcm(A, B) -> abs(A div gcd(A, B) * B).

%% @doc Generalized CRT: `{X, M}' with `X' the smallest non-negative solution of
%% `X = R_i (mod M_i)' and `M' the combined modulus, or `undefined' if there is none.
%% Moduli need not be coprime.
-spec crt([integer()], [pos_integer()]) -> {non_neg_integer(), pos_integer()} | undefined.
crt(Residues, Moduli) when length(Residues) =:= length(Moduli) ->
    crt(lists:zip(Residues, Moduli), 0, 1).

crt([], X, M) -> {X, M};
crt([{R, N} | T], X, M) ->
    {G, P, _} = ext_gcd(M, N),
    D = R - X,
    case D rem G of
        0 ->
            L = M div G * N,
            K = mod(D div G * P, N div G),
            crt(T, mod(X + M * K, L), L);
        _ ->
            undefined
    end.

ext_gcd(A, 0) -> {abs(A), sign(A), 0};
ext_gcd(A, B) ->
    {G, X, Y} = ext_gcd(B, A rem B),
    {G, Y, X - (A div B) * Y}.

sign(A) when A < 0 -> -1;
sign(_) -> 1.

mod(A, M) ->
    case A rem M of
        R when R < 0 -> R + M;
        R -> R
    end.

%% @doc Absolute polygon area of vertices given in order (points `{X, Y}' or `[X, Y]').
-spec shoelace([adv_point:point()]) -> float().
shoelace(Points) -> abs(twice_area(pts(Points))) / 2.

%% @doc Pick's theorem: `#{interior := I, boundary := B}' for a lattice polygon.
-spec lattice_points([adv_point:point()]) -> #{interior := integer(), boundary := integer()}.
lattice_points(Points0) ->
    Points = pts(Points0),
    A2 = abs(twice_area(Points)),
    B = lists:sum([gcd(abs(X2 - X1), abs(Y2 - Y1))
                   || {{X1, Y1}, {X2, Y2}} <- edges(Points)]),
    #{interior => (A2 - B + 2) div 2, boundary => B}.

twice_area(Points) ->
    lists:sum([X1 * Y2 - X2 * Y1 || {{X1, Y1}, {X2, Y2}} <- edges(Points)]).

edges([]) -> [];
edges([H | _] = Ps) -> lists:zip(Ps, tl(Ps) ++ [H]).

pts(Ps) -> [adv_point:new(P) || P <- Ps].

%% ============================================================================ combinatorics

%% @doc The `K'-element combinations of `Items', in itertools order.
-spec combinations(list(), non_neg_integer()) -> [list()].
combinations(_, 0) -> [[]];
combinations([], _) -> [];
combinations([H | T], K) -> [[H | C] || C <- combinations(T, K - 1)] ++ combinations(T, K).

%% @doc All orderings of `Items' (by position, so duplicates repeat), in itertools order.
-spec permutations(list()) -> [list()].
permutations([]) -> [[]];
permutations(Items) -> [[H | P] || {H, Rest} <- picks(Items, []), P <- permutations(Rest)].

picks([], _) -> [];
picks([H | T], Before) -> [{H, lists:reverse(Before, T)} | picks(T, [H | Before])].

%% @doc The first `X' in `[Lo, Hi)' with `Pred(X)' true (`Pred' monotone), or `Hi'.
-spec binary_search(integer(), integer(), fun((integer()) -> boolean())) -> integer().
binary_search(Lo, Hi, Pred) when Lo < Hi ->
    Mid = Lo + (Hi - Lo) div 2,
    case Pred(Mid) of
        true -> binary_search(Lo, Mid, Pred);
        false -> binary_search(Mid + 1, Hi, Pred)
    end;
binary_search(Lo, _, _) ->
    Lo.

%% ============================================================================ cycles

%% @doc `{Mu, Lambda}': the index of the first repeated state and the cycle length of the
%% sequence `Start, Step(Start), ...'. States are compared exactly (`=:=' via map keys).
-spec find_cycle(T, fun((T) -> T)) -> {non_neg_integer(), pos_integer()}.
find_cycle(Start, Step) -> find_cycle(Start, Step, 0, #{}).

find_cycle(S, Step, I, Seen) ->
    case Seen of
        #{S := Mu} -> {Mu, I - Mu};
        _ -> find_cycle(Step(S), Step, I + 1, Seen#{S => I})
    end.

%% @doc The state after `N' steps, skipping ahead once the cycle is found.
-spec nth_state(T, fun((T) -> T), non_neg_integer()) -> T.
nth_state(Start, Step, N) -> nth_state(Start, Step, N, 0, #{}, #{}).

nth_state(S, _, N, N, _, _) -> S;
nth_state(S, Step, N, I, Seen, ByIdx) ->
    case Seen of
        #{S := Mu} -> maps:get(Mu + (N - Mu) rem (I - Mu), ByIdx);
        _ -> nth_state(Step(S), Step, N, I + 1, Seen#{S => I}, ByIdx#{I => S})
    end.

%% ============================================================================ memoize

%% @doc A memoized version of `F'. `F' is a `fun/1', or a `fun/2' taking the memoized function
%% itself first, for recursion:
%% ```
%% Count = adv_kit:memoize(fun(Self, N) -> ... Self(M) ... end),
%% Count(Start)
%% '''
%% Pass a tuple for several arguments. The cache lives in the calling process's dictionary
%% (one per `memoize' call) until the process ends.
-spec memoize(fun((A) -> R) | fun((fun((A) -> R), A) -> R)) -> fun((A) -> R).
memoize(F) when is_function(F, 1) ->
    memoize(fun(_Self, A) -> F(A) end);
memoize(F) when is_function(F, 2) ->
    Ref = make_ref(),
    memo_fun(Ref, F).

memo_fun(Ref, F) ->
    fun Self(A) ->
        Key = {adv_memo, Ref, A},
        case get(Key) of
            undefined ->
                V = F(Self, A),
                put(Key, {ok, V}),
                V;
            {ok, V} ->
                V
        end
    end.

%% ============================================================================ helpers

bin(B) when is_binary(B) -> B;
bin(L) when is_list(L) -> unicode:characters_to_binary(L).

strip_cr(L) ->
    case byte_size(L) of
        0 -> L;
        N ->
            case binary:at(L, N - 1) of
                $\r -> binary:part(L, 0, N - 1);
                _ -> L
            end
    end.
