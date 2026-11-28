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

  Views (sent at verbosity >= 2, free otherwise) are created with `grid/4`, `array/4`, ...,
  `custom/5` and changed with `Adv.Grid`, `Adv.Array`, ... (see `Adv.View`); `frame/2` ends a
  timeline step and `layout/2` arranges them.

  Exit codes: 0 ok; 1 the part raised, threw or exited, or returned `nil`/`:ok` (a missing
  result); 2 bad flags or an unknown part; 3 not implemented (`Adv.not_implemented/0`, or a part
  given as `nil`).
  """

  alias Adv.Internal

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
      apply(:adv, level, [ctx, to_text(msg)])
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
      :adv.value(ctx, to_text(name), json(value))
    end

    :ok
  end

  @doc """
  Report progress: `done` steps, optionally of `total`, with a `label` (sent at verbosity >= 1,
  throttled to one message per 20 ms; `done >= total` always goes out).
  """
  @spec progress(ctx(), number(), number() | nil, String.t() | nil) :: :ok
  def progress(ctx, done, total \\ nil, label \\ nil) do
    :adv.progress(ctx, done, undef(total), if(label == nil, do: :undefined, else: to_text(label)))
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

  # ------------------------------------------------------------------------- views

  @typedoc """
  Constructor options: a title (string or atom), or a keyword list with `:title`, `:props` (a
  map or keyword list of extra `view` props) and the kind's builders (`grid: :palette,
  :cell_width, :rulers`; `map: :sorted`; `graph: :directed`; `code: :pc`; `memory: :base,
  :radix, :width`).
  """
  @type view_opts :: String.t() | atom() | keyword()

  @doc """
  True when views are emitted (ndjson and verbosity >= 2). View calls are free otherwise, so use
  this only to skip expensive preparation.
  """
  @spec viz?(ctx()) :: boolean()
  def viz?(ctx), do: :adv.viz(ctx)

  @doc """
  A grid view (see `Adv.Grid`). `rows`: a string with newlines, or a list of rows (strings, one
  cell per character, or lists of cell values). Options: `:title`, `:props`, `:palette`,
  `:cell_width`, `:rulers`.

      Adv.grid(ctx, :map, lines(input), title: "Map", palette: %{"#" => "#666666"})
  """
  @spec grid(ctx(), term(), String.t() | list(), view_opts()) :: Adv.View.t()
  def grid(ctx, id, rows \\ [], opts \\ []) do
    {host, builders} = Internal.view_opts(opts, [], [:palette, :cell_width, :rulers])
    ctx |> :adv.grid(id, rows, host) |> Internal.build(Adv.Grid, builders)
  end

  @doc "An array view (see `Adv.Array`). Items are JSON values. Options: `:title`, `:props`."
  @spec array(ctx(), term(), Enumerable.t(), view_opts()) :: Adv.View.t()
  def array(ctx, id, items \\ [], opts \\ []) do
    {host, _} = Internal.view_opts(opts, [], [])
    :adv.array(ctx, id, Adv.Array.items(items), host)
  end

  @doc """
  A map view (see `Adv.Map`): a map or a list of `{key, value}`. Options: `:title`, `:props`,
  `:sorted`.
  """
  @spec map(ctx(), term(), map() | list(), view_opts()) :: Adv.View.t()
  def map(ctx, id, entries \\ [], opts \\ []) do
    {host, builders} = Internal.view_opts(opts, [], [:sorted])
    ctx |> :adv.map(id, Internal.entries(entries), host) |> Internal.build(Adv.Map, builders)
  end

  @doc "A tree view (see `Adv.Tree`). Options: `:title`, `:props`."
  @spec tree(ctx(), term(), list(), view_opts()) :: Adv.View.t()
  def tree(ctx, id, nodes \\ [], opts \\ []) do
    {host, _} = Internal.view_opts(opts, [], [])
    :adv.tree(ctx, id, nodes, host)
  end

  @doc """
  A graph view (see `Adv.Graph`): `{nodes, edges}` or `%{nodes: .., edges: ..}`. Options:
  `:title`, `:props`, `:directed`.
  """
  @spec graph(ctx(), term(), {list(), list()} | map(), view_opts()) :: Adv.View.t()
  def graph(ctx, id, graph \\ {[], []}, opts \\ []) do
    {host, builders} = Internal.view_opts(opts, [], [:directed])
    ctx |> :adv.graph(id, graph, host) |> Internal.build(Adv.Graph, builders)
  end

  @doc """
  A code view (see `Adv.Code`): a list of lines, or a string with newlines. Options: `:title`,
  `:props`, `:pc` (the initial program counter).
  """
  @spec code(ctx(), term(), [String.t()] | String.t(), view_opts()) :: Adv.View.t()
  def code(ctx, id, lines \\ [], opts \\ []) do
    {host, _} = Internal.view_opts(opts, [:pc], [])
    :adv.code(ctx, id, lines, host)
  end

  @doc """
  A memory view (see `Adv.Memory`): a list of integers. Options: `:title`, `:props`, `:base`
  (the first cell's address), `:radix`, `:width`.
  """
  @spec memory(ctx(), term(), Enumerable.t(), view_opts()) :: Adv.View.t()
  def memory(ctx, id, cells \\ [], opts \\ []) do
    {host, builders} = Internal.view_opts(opts, [:base], [:radix, :width])
    ctx |> :adv.memory(id, Enum.to_list(cells), host) |> Internal.build(Adv.Memory, builders)
  end

  @doc """
  A series view (see `Adv.Series`): a map from a name to a list of numbers. Options: `:title`,
  `:props`.
  """
  @spec series(ctx(), term(), map() | list(), view_opts()) :: Adv.View.t()
  def series(ctx, id, series \\ %{}, opts \\ []) do
    {host, _} = Internal.view_opts(opts, [], [])
    :adv.series(ctx, id, series, host)
  end

  @doc "A text view (see `Adv.Text`). Options: `:title`, `:props`."
  @spec text(ctx(), term(), String.t(), view_opts()) :: Adv.View.t()
  def text(ctx, id, text \\ "", opts \\ []) do
    {host, _} = Internal.view_opts(opts, [], [])
    :adv.text(ctx, id, text, host)
  end

  @doc """
  A view of a custom `kind`, rendered by a viewer plugin (see `Adv.Custom`). `data`, unless
  `nil`, is the first snapshot (JSON). Options: `:title`, `:props`.
  """
  @spec custom(ctx(), String.t() | atom(), term(), term(), view_opts()) :: Adv.View.t()
  def custom(ctx, kind, id, data \\ nil, opts \\ []) do
    {host, _} = Internal.view_opts(opts, [], [])
    data = if data == nil, do: nil, else: json(data)
    :adv.custom(ctx, kind, id, data, host)
  end

  @doc """
  End a timeline step, with an optional label: text, or a 0-arity function returning text (only
  called when views are on).
  """
  @spec frame(ctx(), term()) :: :ok
  def frame(ctx, label \\ nil), do: :adv.frame(ctx, label)

  @doc """
  Arrange the views: a view handle or id, or a node from `Adv.Layout`
  (`Adv.Layout.row([grid, :regs], [3, 1])`).
  """
  @spec layout(ctx(), term()) :: :ok
  def layout(ctx, root), do: :adv.layout(ctx, root)

  @doc "Write buffered output now (it is otherwise written at most every 50 ms, and at the end)."
  @spec flush(ctx()) :: :ok
  def flush(ctx), do: :adv.flush(ctx)

  @doc """
  The handle of a view declared earlier in this run, or `nil`. When views are off this is the
  null view, so the result can be used unconditionally.
  """
  @spec find_view(ctx(), term()) :: Adv.View.t() | nil
  def find_view(ctx, id) do
    case :adv.find_view(ctx, id) do
      :undefined -> nil
      view -> view
    end
  end

  # ------------------------------------------------------------------------- misc

  @doc "End the current part as not implemented (exit code 3), optionally with a detail."
  @spec not_implemented(term()) :: no_return()
  def not_implemented(detail \\ nil)
  def not_implemented(nil), do: :adv.not_implemented()
  def not_implemented(detail), do: :adv.not_implemented(to_text(detail))

  @doc "The name sent in `hello` (`\"elixir/0.1.0\"`)."
  @spec sdk_name() :: String.t()
  def sdk_name, do: @sdk_name

  @doc "The SDK version."
  @spec version() :: String.t()
  def version, do: @version

  defp to_text(t), do: Internal.text(t)
  defp undef(x), do: Internal.undef(x)
  defp json(x), do: Internal.json(x)
end
