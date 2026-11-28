defmodule Adv do
  @moduledoc """
  The Elixir SDK for adv puzzle solutions (Elixir 1.20, standard library only).

  A thin layer over the Erlang SDK (`:adv`, in `sdk/erlang`), which speaks the protocol of
  `crates/adv-protocol/GUIDE.md`: it parses the flags and `ADV_*` env, reads all of stdin, calls
  the requested part with `(input, ctx)` and prints the result as the answer. This module adds
  Elixir conventions on top: `nil` for "absent", `inspect/1` for terms, keyword options, and a
  `hello` that names Elixir.

  A solution is a script, `main.exs`:

      import Adv.Input

      defmodule Main do
        def part1(input, ctx) do
          lines = lines(input)
          Adv.log(ctx, "\#{length(lines)} lines")
          length(lines)
        end

        def part2(_input, _ctx), do: Adv.not_implemented()
      end

      Adv.run(&Main.part1/2, &Main.part2/2)

  Exit codes: 0 ok; 1 the part raised, threw or exited, or returned `nil`/`:ok` (a missing
  result); 2 bad flags or an unknown part; 3 not implemented (`Adv.not_implemented/0`, or a part
  given as `nil`).
  """

  @version "0.1.0"
  @sdk_name "elixir/" <> @version

  @typedoc "The context passed to a part (opaque: use the functions of this module)."
  @type ctx :: map()

  @typedoc "A part: `fn input, ctx -> result end`, `fn input -> result end`, or `nil`."
  @type part :: (String.t(), ctx() -> term()) | (String.t() -> term()) | nil

  # ------------------------------------------------------------------------- run

  @doc """
  Run the solution: parse `System.argv()` and the `ADV_*` env, read stdin, call the requested
  part, emit its answer and halt with the exit code. Never returns.

  `part2` defaults to `nil` (not implemented). Options:
    * `:argv` - the arguments to parse instead of `System.argv()`.
  """
  @spec run(part(), part(), keyword()) :: no_return()
  def run(part1, part2 \\ nil, opts \\ []) do
    ensure_host!()
    argv = Keyword.get(opts, :argv, System.argv())
    :adv.run(argv, wrap(part1), wrap(part2), %{sdk: @sdk_name})
  end

  defp ensure_host! do
    unless Code.ensure_loaded?(:adv) do
      IO.puts(:stderr, """
      adv: the Erlang SDK (module :adv) is not on the code path.
      Run the solution's [build] step first (see adv.toml), e.g. from the solution directory:
        elixir <repo>/sdk/elixir/build.exs
      and start the script with the -pa flags of adv.toml's [run] command.\
      """)

      System.halt(1)
    end
  end

  defp wrap(nil), do: :undefined
  defp wrap(fun) when is_function(fun, 2), do: fn input, ctx -> answer(fun.(input, ctx)) end
  defp wrap(fun) when is_function(fun, 1), do: fn input, _ctx -> answer(fun.(input)) end
  # Anything else is reported by the host ("part N is not a fun/2").
  defp wrap(other), do: other

  # The host turns binaries, numbers and atoms into text itself (and reports nil/:ok as a missing
  # result). Other terms get Elixir's notation rather than Erlang's.
  defp answer(r) when is_binary(r) or is_number(r) or is_atom(r), do: r
  defp answer(%_{} = r), do: if(String.Chars.impl_for(r), do: to_string(r), else: inspect(r))
  defp answer(r), do: inspect(r)

  # ------------------------------------------------------------------------- reporting

  @doc """
  Log `msg` at info level (sent at verbosity >= 1). A string is sent as it is; any other term
  as `inspect(term)`.
  """
  @spec log(ctx(), term()) :: :ok
  def log(ctx, msg), do: emit_log(ctx, :info, msg)

  for level <- [:trace, :debug, :info, :warn, :error] do
    @doc "Log `msg` at #{level} level (see `log/2`)."
    @spec unquote(level)(ctx(), term()) :: :ok
    def unquote(level)(ctx, msg), do: emit_log(ctx, unquote(level), msg)
  end

  defp emit_log(ctx, level, msg) do
    if :adv.verbosity(ctx) >= 1 do
      apply(:adv, level, [ctx, text(msg)])
    end

    :ok
  end

  @doc """
  Report a watched value (sent at verbosity >= 1). `name` is an atom or a string. `value` is
  sent as JSON: numbers, strings, booleans, `nil` (null), atoms (as strings), lists and maps;
  other terms (tuples, structs, pids) as their `inspect/1` text.
  """
  @spec value(ctx(), atom() | String.t(), term()) :: :ok
  def value(ctx, name, value) do
    if :adv.verbosity(ctx) >= 1 do
      :adv.value(ctx, text(name), json(value))
    end

    :ok
  end

  @doc """
  Report progress: `done` steps, optionally of `total`, with a `label` (sent at verbosity >= 1,
  throttled to one message per 20 ms; `done >= total` always goes out).
  """
  @spec progress(ctx(), number(), number() | nil, String.t() | nil) :: :ok
  def progress(ctx, done, total \\ nil, label \\ nil) do
    :adv.progress(ctx, done, undef(total), if(label == nil, do: :undefined, else: text(label)))
  end

  @doc """
  Write a raw protocol message (ndjson format only, not gated), e.g.
  `Adv.send(ctx, %{"$adv" => "frame"})`.
  """
  @spec send(ctx(), map()) :: :ok
  def send(ctx, msg), do: :adv.send(ctx, msg)

  # ------------------------------------------------------------------------- invocation

  @doc "The verbosity: 0 answer only, 1 logs/values/progress, 2 views, 3 every patch."
  @spec verbosity(ctx()) :: non_neg_integer()
  def verbosity(ctx), do: :adv.verbosity(ctx)

  @doc "The part being run (1 or 2)."
  @spec part(ctx()) :: non_neg_integer()
  def part(ctx), do: :adv.part(ctx)

  @doc "True when running on the sample input (`--input sample`)."
  @spec sample?(ctx()) :: boolean()
  def sample?(ctx), do: :adv.is_sample(ctx)

  @doc """
  The whole invocation: a map with `:event` (string), `:year`, `:day`, `:part`, `:verbosity`
  (integers), `:format` (`:plain` or `:ndjson`) and `:input` (`:real`, `:sample`, ...).
  """
  @spec invocation(ctx()) :: map()
  def invocation(ctx), do: :adv.invocation(ctx)

  # ------------------------------------------------------------------------- misc

  @doc "End the current part as not implemented (exit code 3), optionally with a detail."
  @spec not_implemented(term()) :: no_return()
  def not_implemented(detail \\ nil)
  def not_implemented(nil), do: :adv.not_implemented()
  def not_implemented(detail), do: :adv.not_implemented(text(detail))

  @doc "The name sent in `hello` (`\"elixir/0.1.0\"`)."
  @spec sdk_name() :: String.t()
  def sdk_name, do: @sdk_name

  @doc "The SDK version."
  @spec version() :: String.t()
  def version, do: @version

  # ------------------------------------------------------------------------- helpers

  defp text(s) when is_binary(s), do: s
  defp text(a) when is_atom(a), do: Atom.to_string(a)
  defp text(t), do: inspect(t)

  defp undef(nil), do: :undefined
  defp undef(x), do: x

  # Terms the host's JSON encoder writes the Elixir way: nil is null, maps with string keys.
  defp json(nil), do: :null
  defp json(x) when is_binary(x) or is_number(x) or is_boolean(x) or is_atom(x), do: x
  defp json(%_{} = s), do: inspect(s)
  defp json(m) when is_map(m), do: Map.new(m, fn {k, v} -> {text(k), json(v)} end)

  defp json(l) when is_list(l) do
    if List.improper?(l), do: inspect(l), else: Enum.map(l, &json/1)
  end

  defp json(t), do: inspect(t)
end
