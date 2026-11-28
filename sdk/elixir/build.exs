# build.exs: compile the SDKs an Elixir solution needs into the shared beam caches.
#
# Usage: elixir <root>/sdk/elixir/build.exs [--quiet]
#
# <root> is the directory two levels above this script (the repo, or an installed ADV_ROOT).
#
#   1. Runs `escript <root>/sdk/erlang/build.escript`: the Erlang SDK (module :adv, which speaks
#      the protocol) into <root>/.adv/erlang/lib/adv/ebin (and lib/erlang into .../user/ebin).
#   2. Compiles this SDK (sdk/elixir/lib/**/*.ex: Adv, Adv.Kit, ...) into <root>/.adv/elixir/sdk/ebin.
#   3. Compiles your library (lib/elixir/**/*.ex) into <root>/.adv/elixir/user/ebin.
#
# A solution's [run] command puts those three ebin dirs on the code path with `elixir -pa`.
#
# Incremental: a directory is recompiled (as a whole, so modules may depend on each other) only
# when one of its sources, or this script, is newer than its `.built` marker, when its list of
# sources changed, or when the Elixir/OTP version differs from the one recorded in the marker.
# Beams are compiled into a temp dir and renamed into place, and beams of deleted modules are
# removed. Solutions serialize builds with `lock = "erlang"` in adv.toml (shared with the Erlang
# and other BEAM solutions, since step 1 writes the Erlang cache).

defmodule AdvElixirBuild do
  def main(args) do
    quiet = "--quiet" in args
    self = Path.expand(__ENV__.file)
    root = self |> Path.dirname() |> Path.join("../..") |> Path.expand()
    cache = Path.join([root, ".adv", "elixir"])

    build_erlang(root, quiet)
    Code.prepend_path(Path.join([root, ".adv", "erlang", "lib", "adv", "ebin"]))

    ok_sdk =
      compile_dir(Path.join([root, "sdk", "elixir", "lib"]), Path.join(cache, "sdk/ebin"), self)

    Code.prepend_path(Path.join(cache, "sdk/ebin"))
    ok_user = compile_dir(Path.join([root, "lib", "elixir"]), Path.join(cache, "user/ebin"), self)

    System.halt(if ok_sdk and ok_user, do: 0, else: 1)
  end

  defp build_erlang(root, quiet) do
    script = Path.join([root, "sdk", "erlang", "build.escript"])

    escript =
      System.find_executable("escript") ||
        fail("build: `escript` (Erlang/OTP) is not on PATH")

    args = [script | if(quiet, do: ["--quiet"], else: [])]

    case System.cmd(escript, args, into: IO.stream(:stdio, :line), stderr_to_stdout: true) do
      {_, 0} -> :ok
      {_, code} -> fail("build: the Erlang SDK build failed (exit #{code})", code)
    end
  end

  defp compile_dir(src, out, self) do
    sources =
      if File.dir?(src), do: Path.wildcard(Path.join(src, "**/*.ex")) |> Enum.sort(), else: []

    marker = Path.join(out, ".built")

    stamp =
      Enum.join(
        [System.version(), System.otp_release() | Enum.map(sources, &Path.relative_to(&1, src))],
        "\n"
      )

    if up_to_date?(marker, stamp, [self | sources]) do
      true
    else
      rebuild(sources, out, marker, stamp)
    end
  end

  defp up_to_date?(marker, stamp, files) do
    case File.read(marker) do
      {:ok, ^stamp} ->
        built = mtime(marker)
        Enum.all?(files, &(mtime(&1) < built))

      _ ->
        false
    end
  end

  defp rebuild(sources, out, marker, stamp) do
    File.mkdir_p!(out)
    tmp = out <> ".tmp" <> System.pid()
    File.rm_rf!(tmp)
    File.mkdir_p!(tmp)

    result =
      if sources == [] do
        {:ok, [], []}
      else
        Kernel.ParallelCompiler.compile_to_path(sources, tmp, return_diagnostics: true)
      end

    case result do
      {:ok, _modules, _diagnostics} ->
        new = File.ls!(tmp) |> Enum.filter(&String.ends_with?(&1, ".beam"))

        for old <- File.ls!(out), String.ends_with?(old, ".beam"), old not in new do
          File.rm(Path.join(out, old))
        end

        for beam <- new, do: File.rename!(Path.join(tmp, beam), Path.join(out, beam))
        File.rm_rf(tmp)
        File.write!(marker, stamp)
        true

      {:error, _errors, _diagnostics} ->
        # The compiler has already printed the errors.
        File.rm_rf(tmp)
        false
    end
  end

  defp mtime(path) do
    case File.stat(path, time: :posix) do
      {:ok, %File.Stat{mtime: t}} -> t
      _ -> 0
    end
  end

  defp fail(msg, code \\ 1) do
    IO.puts(:stderr, msg)
    System.halt(code)
  end
end

AdvElixirBuild.main(System.argv())
