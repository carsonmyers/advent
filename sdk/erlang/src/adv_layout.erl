%% @doc Layout trees for `adv:layout/2'. `h' splits put children side by side, `v' splits stack
%% them. A child is a view handle, a view id (binary, string, atom) or another node.
%% ```
%% adv:layout(Ctx, adv_layout:row([Map, adv_layout:column([<<"regs">>, <<"code">>])], [2, 1])).
%% '''
-module(adv_layout).

-compile({no_auto_import, [node/1]}).
-export([view/1, node/1, hsplit/1, hsplit/2, vsplit/1, vsplit/2, row/1, row/2,
         column/1, column/2]).

%% @doc A leaf showing one view.
view({adv_view, _, Id}) -> #{<<"view">> => Id};
view(Id) -> #{<<"view">> => adv_view:text(Id)}.

%% @doc A layout node from a handle, an id or a node (maps pass through).
node(M) when is_map(M) -> M;
node(V) -> view(V).

%% @doc Children side by side.
hsplit(Children) -> split(<<"h">>, Children, []).
hsplit(Children, Weights) -> split(<<"h">>, Children, Weights).

%% @doc Children stacked top to bottom.
vsplit(Children) -> split(<<"v">>, Children, []).
vsplit(Children, Weights) -> split(<<"v">>, Children, Weights).

row(C) -> hsplit(C).
row(C, W) -> hsplit(C, W).
column(C) -> vsplit(C).
column(C, W) -> vsplit(C, W).

split(Dir, Children, Weights) ->
    N = #{<<"split">> => Dir, <<"children">> => [node(C) || C <- Children]},
    case adv_view:list(Weights) of
        [] -> N;
        Ws -> N#{<<"weights">> => [adv_view:num(W) || W <- Ws]}
    end.
