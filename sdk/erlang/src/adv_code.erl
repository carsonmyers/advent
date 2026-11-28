%% @doc `code' views: a listing plus the current line (`pc'), for assembly-style puzzles.
%%
%% `adv:code(Ctx, Id, Lines)' or `adv:code(Ctx, Id, Lines, #{title => .., pc => 0})'. `Lines' is
%% a list of text or a binary with newlines. Line numbers are 0-based.
-module(adv_code).

-export([new/2, new/3, new/4]).
-export([title/2, prop/3]).
-export([pc/2, edit_line/3, insert_line/3, delete_line/2, annotate/3,
         highlight/3, clear_highlight/1, clear_highlight/2, clear_highlights/1,
         snapshot/2, snapshot/3]).

-import(adv_view, [text/1, is_none/1, int/1]).

new(Ctx, Id) -> new(Ctx, Id, [], #{}).
new(Ctx, Id, Lines) -> new(Ctx, Id, Lines, #{}).

%% @doc A code view. `Opts' is a title or a map with `title', `props' and `pc'.
new(Ctx, Id, Lines, Opts) ->
    Pc = case Opts of
        #{pc := P} -> P;
        _ -> undefined
    end,
    adv_view:new(Ctx, code, Id, fun() -> data(Lines, Pc) end, Opts).

data(Lines, Pc) ->
    D = #{lines => lines(Lines)},
    case is_none(Pc) of
        true -> D;
        false -> D#{pc => int(Pc)}
    end.

lines(B) when is_binary(B) -> adv:lines(B);
lines(L) when is_list(L) ->
    case L =/= [] andalso io_lib:printable_unicode_list(L) of
        true -> adv:lines(L);
        false -> [text(X) || X <- L]
    end;
lines(T) ->
    case is_none(T) of
        true -> [];
        false -> erlang:error({badarg, T})
    end.

title(V, T) -> adv_view:title(V, T).
prop(V, K, X) -> adv_view:prop(V, K, X).

%% @doc Move the current-line marker.
pc({adv_view, code, Id}, Line) -> adv_emit:op(Id, #{op => pc, line => int(Line)});
pc(adv_null_view, _) -> ok.

edit_line({adv_view, code, Id}, Line, Text) ->
    adv_emit:op(Id, #{op => edit_line, line => int(Line), text => text(Text)});
edit_line(adv_null_view, _, _) ->
    ok.

insert_line({adv_view, code, Id}, Line, Text) ->
    adv_emit:op(Id, #{op => insert_line, line => int(Line), text => text(Text)});
insert_line(adv_null_view, _, _) ->
    ok.

delete_line({adv_view, code, Id}, Line) -> adv_emit:op(Id, #{op => delete_line, line => int(Line)});
delete_line(adv_null_view, _) -> ok.

%% @doc A side annotation on `Line'; empty text removes it.
annotate({adv_view, code, Id}, Line, Text) ->
    adv_emit:op(Id, #{op => annotate, line => int(Line), text => text(Text)});
annotate(adv_null_view, _, _) ->
    ok.

highlight({adv_view, code, Id}, Lines, Style) ->
    adv_emit:op(Id, #{op => highlight, lines => [int(L) || L <- Lines], style => text(Style)});
highlight(adv_null_view, _, _) ->
    ok.

clear_highlight(V) -> adv_view:clear_highlight(V).
clear_highlight(V, Style) -> adv_view:clear_highlight(V, Style).
clear_highlights(V) -> adv_view:clear_highlights(V).

%% @doc Replace the listing (and clear the pc).
snapshot(V, Lines) -> snapshot(V, Lines, undefined).

%% @doc Replace the listing and the pc.
snapshot({adv_view, code, Id}, Lines, Pc) -> adv_emit:replace(Id, data(Lines, Pc));
snapshot(adv_null_view, _, _) -> ok.
