%% build.escript: compile the Erlang SDK and lib/erlang into the shared beam cache.
%%! -noinput
%%
%% Usage: escript <root>/sdk/erlang/build.escript [--quiet]
%%
%% <root> is the directory two levels above this script (the repo, or an installed ADV_ROOT).
%% Layout (an OTP "lib dir", so ERL_LIBS=<root>/.adv/erlang/lib finds both):
%%
%%   <root>/.adv/erlang/lib/adv/ebin/    the SDK:  adv, adv_invocation, adv_emit (sdk/erlang/src)
%%   <root>/.adv/erlang/lib/user/ebin/   your own library: every lib/erlang/*.erl
%%
%% Incremental: a module is recompiled only when its source is newer than its .beam (or when this
%% script or an SDK header changed, or the OTP release differs from the one recorded in
%% <root>/.adv/erlang/lib/OTP_RELEASE). Beams whose source was deleted are removed from user/ebin.
%% Each .beam is written to a temp file and renamed into place, so a solution starting while
%% another one builds never loads a half-written file. Solutions serialize builds with
%% `lock = "erlang"' in adv.toml anyway.
-module(build).
-export([main/1]).
-include_lib("kernel/include/file.hrl").

main(Args) ->
    Quiet = lists:member("--quiet", Args),
    Self = filename:absname(escript:script_name()),
    SdkDir = filename:dirname(Self),
    Root = filename:dirname(filename:dirname(SdkDir)),
    Cache = filename:join([Root, ".adv", "erlang", "lib"]),
    %% Beams from another OTP release may not load: switching OTP rebuilds everything.
    Release = list_to_binary(erlang:system_info(otp_release)),
    ReleaseFile = filename:join(Cache, "OTP_RELEASE"),
    Stamp = case file:read_file(ReleaseFile) of
        {ok, Release} -> mtime(Self);
        _ -> erlang:system_time(second) + 1
    end,
    R1 = compile_dir(filename:join(SdkDir, "src"), filename:join([Cache, "adv", "ebin"]),
                     Stamp, false, Quiet),
    R2 = compile_dir(filename:join(Root, "lib/erlang"), filename:join([Cache, "user", "ebin"]),
                     Stamp, true, Quiet),
    case R1 andalso R2 of
        true ->
            _ = file:write_file(ReleaseFile, Release),
            halt(0);
        false ->
            halt(1)
    end.

compile_dir(Src, Out, Stamp, Prune, Quiet) ->
    case filelib:is_dir(Src) of
        false ->
            true;
        true ->
            ok = filelib:ensure_path(Out),
            Files = lists:sort(filelib:wildcard("*.erl", Src)),
            Newest = lists:max([Stamp | [mtime(filename:join(Src, H))
                                         || H <- filelib:wildcard("*.hrl", Src)]]),
            Prune andalso prune(Files, Out),
            lists:foldl(fun(F, Ok) -> compile_one(Src, Out, F, Newest, Quiet) andalso Ok end,
                        true, Files)
    end.

compile_one(Src, Out, File, Newest, Quiet) ->
    Path = filename:join(Src, File),
    Beam = filename:join(Out, filename:rootname(File) ++ ".beam"),
    BeamTime = mtime(Beam),
    case BeamTime =/= 0 andalso BeamTime > mtime(Path) andalso BeamTime > Newest of
        true ->
            true;
        false ->
            Opts = [binary, return_errors, return_warnings, debug_info, {i, Src}],
            case compile:file(Path, Opts) of
                {ok, _Mod, Bin, Warnings} ->
                    Quiet orelse report(Warnings, "warning: "),
                    Tmp = Beam ++ ".tmp" ++ os:getpid(),
                    ok = file:write_file(Tmp, Bin),
                    case file:rename(Tmp, Beam) of
                        ok -> true;
                        {error, Reason} ->
                            _ = file:delete(Tmp),
                            io:format(standard_error, "build: cannot write ~ts: ~p~n",
                                      [Beam, Reason]),
                            false
                    end;
                {error, Errors, Warnings} ->
                    report(Errors, ""),
                    Quiet orelse report(Warnings, "warning: "),
                    false
            end
    end.

prune(Files, Out) ->
    Keep = [filename:rootname(F) ++ ".beam" || F <- Files],
    [file:delete(filename:join(Out, B))
     || B <- filelib:wildcard("*.beam", Out), not lists:member(B, Keep)],
    true.

report(Groups, Prefix) ->
    [io:format(standard_error, "~ts:~ts: ~ts~ts~n",
               [File, loc(Loc), Prefix, Mod:format_error(Desc)])
     || {File, Items} <- Groups, {Loc, Mod, Desc} <- Items],
    ok.

loc({Line, Col}) -> io_lib:format("~b:~b", [Line, Col]);
loc(Line) when is_integer(Line) -> integer_to_list(Line);
loc(_) -> "".

mtime(Path) ->
    case file:read_file_info(Path, [{time, posix}]) of
        {ok, #file_info{mtime = T}} -> T;
        _ -> 0
    end.
