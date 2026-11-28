# conformance.exs: the Elixir kit conformance runner (sdk/spec/GUIDE.md).
#
# Usage (from the repo root): elixir sdk/elixir/conformance.exs [-q]
#
# Compiles the host SDK (sdk/erlang/src/*.erl) and this SDK (sdk/elixir/lib/**/*.ex) in memory,
# so it always tests the current sources and needs no build step. Runs every case of
# $ADV_SPEC_DIR/*.json (default sdk/spec/kit next to this SDK) through the adapters below, which
# call the kit the way solutions do (`Adv.Kit`, `Adv.Grid2D`, ...), and prints PASS/FAIL per case
# plus a summary. Exits 1 on any failure, including an unknown adapter.
# ADV_CONFORMANCE_TRACE=1 prints stack traces.

# The SDK must be loaded before `Conformance` is compiled (it imports `Adv.Kit`).
defmodule Conformance.Loader do
  def load do
    sdk = Path.dirname(Path.expand(__ENV__.file))
    load_host(Path.expand(Path.join([sdk, "..", "erlang", "src"])))
    load_sdk(Path.join(sdk, "lib"))
  end

  def load_host(src) do
    for file <- Path.wildcard(Path.join(src, "*.erl")) |> Enum.sort() do
      case :compile.file(String.to_charlist(file), [:binary, :return_errors]) do
        {:ok, mod, bin} -> {:module, ^mod} = :code.load_binary(mod, ~c"#{file}", bin)
        {:ok, mod, bin, _} -> {:module, ^mod} = :code.load_binary(mod, ~c"#{file}", bin)
        {:error, errs, _} -> fail("compile failed: #{file}\n#{inspect(errs)}")
      end
    end
  end

  def load_sdk(lib) do
    files = Path.wildcard(Path.join(lib, "**/*.ex")) |> Enum.sort()

    case Kernel.ParallelCompiler.compile(files, return_diagnostics: true) do
      {:ok, _, _} -> :ok
      {:error, _, _} -> fail("compile failed: #{lib}")
    end
  end

  defp fail(msg) do
    IO.puts(:stderr, msg)
    System.halt(1)
  end
end

Conformance.Loader.load()

defmodule Conformance do
  alias Adv.{Counter, Dir, Grid2D, Interval, IntervalSet, Point, Search, UnionFind}
  import Adv.Kit

  def main(args) do
    verbose = "-q" not in args
    sdk = Path.dirname(Path.expand(__ENV__.file))

    dir =
      case System.get_env("ADV_SPEC_DIR") do
        d when is_binary(d) and d != "" -> d
        _ -> Path.expand(Path.join([sdk, "..", "spec", "kit"]))
      end

    files = Path.wildcard(Path.join(dir, "*.json")) |> Enum.sort()

    if files == [] do
      IO.puts(:stderr, "no spec files in #{dir}")
      System.halt(1)
    end

    {p, f} = Enum.reduce(files, {0, 0}, &run_file(&1, verbose, &2))
    IO.puts("elixir kit conformance: #{p} passed, #{f} failed")
    System.halt(if f == 0, do: 0, else: 1)
  end

  defp run_file(file, verbose, acc) do
    suite = file |> File.read!() |> JSON.decode!()
    name = Map.get(suite, "suite", Path.basename(file))
    Enum.reduce(suite["cases"], acc, &run_case(name, &1, verbose, &2))
  end

  defp run_case(suite, c, verbose, {p, f}) do
    label = "#{suite}/#{c["name"]}"
    expect = c["expect"]
    fun = c["fn"]

    try do
      to_json(adapter(fun, c["input"] || "", c["args"] || %{}))
    catch
      :throw, {:unknown_adapter, _} ->
        IO.puts("FAIL #{label}: unknown adapter #{enc(fun)}")
        {p, f + 1}

      kind, reason ->
        IO.puts("FAIL #{label}: expected #{enc(expect)} got #{Exception.format_banner(kind, reason)}")

        if System.get_env("ADV_CONFORMANCE_TRACE"),
          do: IO.puts(:stderr, Exception.format_stacktrace(__STACKTRACE__))

        {p, f + 1}
    else
      got ->
        if same?(expect, got) do
          if verbose, do: IO.puts("PASS #{label}")
          {p + 1, f}
        else
          IO.puts("FAIL #{label}: expected #{enc(expect)} got #{enc(got)}")
          {p, f + 1}
        end
    end
  end

  defp enc(v), do: JSON.encode!(v)

  # ------------------------------------------------------------------------------ adapters

  @text_fns ~w(lines blocks words ints uints floats int_rows chars)

  defp adapter(fun, input, _) when fun in @text_fns,
    do: apply(Adv.Kit, String.to_existing_atom(fun), [input])

  defp adapter("parse", input, %{"pattern" => pat}), do: input |> parse(pat)
  defp adapter("parse_lines", input, %{"pattern" => pat}), do: input |> parse_lines(pat)

  defp adapter("grid_dims", input, _) do
    g = grid(input)
    [Grid2D.width(g), Grid2D.height(g)]
  end

  defp adapter("grid_to_string", input, _), do: input |> grid() |> Grid2D.to_string()
  defp adapter("grid_get", input, %{"x" => x, "y" => y}), do: input |> grid() |> Grid2D.get(x, y)

  defp adapter("grid_get_wrap", input, %{"x" => x, "y" => y}),
    do: input |> grid() |> Grid2D.get_wrap(x, y)

  defp adapter("grid_find", input, %{"v" => v}), do: input |> grid() |> Grid2D.find(v)
  defp adapter("grid_find_all", input, %{"v" => v}), do: input |> grid() |> Grid2D.find_all(v)
  defp adapter("grid_count", input, %{"v" => v}), do: input |> grid() |> Grid2D.count(v)

  defp adapter("grid_neighbors4", input, %{"x" => x, "y" => y}),
    do: input |> grid() |> Grid2D.neighbors4(x, y)

  defp adapter("grid_neighbors8", input, %{"x" => x, "y" => y}),
    do: input |> grid() |> Grid2D.neighbors8({x, y})

  defp adapter("grid_transpose", input, _),
    do: input |> grid() |> Grid2D.transpose() |> Grid2D.to_string()

  defp adapter("grid_rotate_cw", input, _),
    do: input |> grid() |> Grid2D.rotate_cw() |> Grid2D.to_string()

  defp adapter("grid_rotate_ccw", input, _),
    do: input |> grid() |> Grid2D.rotate_ccw() |> Grid2D.to_string()

  defp adapter("grid_rows", input, _), do: input |> grid() |> Grid2D.rows()
  defp adapter("grid_cols", input, _), do: input |> grid() |> Grid2D.cols()

  defp adapter("grid_set", input, %{"x" => x, "y" => y, "v" => v}),
    do: input |> grid() |> Grid2D.set({x, y}, v) |> Grid2D.to_string()

  defp adapter("digit_grid", input, _), do: input |> digit_grid() |> Grid2D.rows()
  defp adapter("manhattan", _, %{"a" => a, "b" => b}), do: Point.manhattan(a, b)
  defp adapter("dir_delta", _, %{"c" => c}), do: c |> Dir.from_char() |> Dir.delta()

  defp adapter("dir_turn", _, %{"c" => c, "turn" => turn}) do
    d = Dir.from_char(c)

    case turn do
      "left" -> Dir.turn_left(d)
      "right" -> Dir.turn_right(d)
      "reverse" -> Dir.reverse(d)
    end
    |> Dir.to_char()
  end

  defp adapter("dir_arrow", _, %{"c" => c}), do: c |> Dir.from_char() |> Dir.arrow()
  defp adapter("point_neighbors4", _, %{"p" => p}), do: Point.neighbors4(p)
  defp adapter("point_sort", _, %{"points" => ps}), do: Enum.sort(Enum.map(ps, &Point.new/1), Point)

  defp adapter("counter_most_common", input, _),
    do: input |> words() |> Counter.new() |> Counter.most_common()

  defp adapter("interval_merge", _, %{"intervals" => is}), do: Interval.merge(is)

  defp adapter("interval_total", _, %{"intervals" => is}),
    do: is |> Interval.merge() |> Enum.map(&Interval.len/1) |> Enum.sum()

  defp adapter("interval_intersect", _, %{"a" => a, "b" => b}), do: Interval.intersect(a, b)
  defp adapter("interval_len", _, %{"a" => a}), do: Interval.len(a)

  defp adapter("intervalset_ops", _, %{"ops" => ops}) do
    s =
      Enum.reduce(ops, IntervalSet.new(), fn
        ["add", lo, hi], s -> IntervalSet.add(s, lo, hi)
        ["remove", lo, hi], s -> IntervalSet.remove(s, lo, hi)
      end)

    %{intervals: IntervalSet.intervals(s), total: IntervalSet.total(s)}
  end

  defp adapter("union_find", _, %{"n" => n, "unions" => us}) do
    {merges, uf} =
      Enum.map_reduce(us, UnionFind.new(n), fn [a, b], uf -> UnionFind.union(uf, a, b) end)

    %{groups: UnionFind.groups(uf), sizes: UnionFind.group_sizes(uf), merges: merges}
  end

  defp adapter("bfs_grid", input, args) do
    {start, goal, nbrs} = grid_search(input, args)
    if goal == nil, do: raise("no goal")

    case Search.bfs(start, nbrs, goal) do
      %{goal: nil} -> nil
      %{cost: d, path: path} -> %{dist: d, path_len: length(path)}
    end
  end

  defp adapter("bfs_reachable", input, args) do
    {start, _, nbrs} = grid_search(input, args)
    map_size(Search.bfs(start, nbrs).dist)
  end

  defp adapter("dfs_order", _, %{"start" => s, "edges" => es}) do
    adj = adjacency(es)
    Search.dfs(s, &Map.get(adj, &1, []))
  end

  defp adapter("dijkstra_digits", input, _) do
    g = digit_grid(input)
    goal = {Grid2D.width(g) - 1, Grid2D.height(g) - 1}
    nbrs = fn p -> for q <- Grid2D.neighbors4(g, p), do: {q, Grid2D.get(g, q)} end
    Search.dijkstra({0, 0}, nbrs, goal).cost
  end

  defp adapter("astar_grid", input, args) do
    {start, goal, nbrs} = grid_search(input, args)
    weighted = fn p -> for q <- nbrs.(p), do: {q, 1} end

    case Search.astar(start, weighted, &Point.manhattan(&1, goal), goal) do
      nil -> nil
      %{cost: c} -> c
    end
  end

  defp adapter("flood_fill_size", input, %{"x" => x, "y" => y}),
    do: input |> grid() |> Search.flood_fill({x, y}) |> length()

  defp adapter("regions_sizes", input, _),
    do: input |> grid() |> Search.regions() |> Enum.map(&length/1) |> Enum.sort(:desc)

  defp adapter("topo_sort", _, %{"nodes" => ns, "edges" => es}), do: Search.topo_sort(ns, es)

  defp adapter("find_cycle_lcg", _, %{"start" => s, "mul" => m, "add" => a, "mod" => md, "n" => n}) do
    step = fn x -> rem(x * m + a, md) end
    {mu, lambda} = find_cycle(s, step)
    %{mu: mu, lambda: lambda, nth: nth_state(s, step, n)}
  end

  defp adapter("gcd", _, %{"a" => a, "b" => b}), do: gcd(a, b)
  defp adapter("lcm", _, %{"values" => vs}), do: lcm(vs)
  defp adapter("crt", _, %{"residues" => rs, "moduli" => ms}), do: crt(rs, ms)
  defp adapter("shoelace", _, %{"points" => ps}), do: shoelace(ps)
  defp adapter("lattice_points", _, %{"points" => ps}), do: lattice_points(ps)
  defp adapter("combinations", _, %{"items" => is, "k" => k}), do: combinations(is, k)
  defp adapter("permutations", _, %{"items" => is}), do: permutations(is)

  defp adapter("binary_search_square", _, %{"lo" => lo, "hi" => hi, "threshold" => t}),
    do: binary_search(lo, hi, &(&1 * &1 >= t))

  defp adapter("count_paths_dag", _, %{"from" => from, "to" => to, "edges" => es}) do
    adj = adjacency(es)

    count =
      memoize(fn
        _self, ^to -> 1
        self, n -> adj |> Map.get(n, []) |> Enum.map(self) |> Enum.sum()
      end)

    count.(from)
  end

  defp adapter(fun, _, _), do: throw({:unknown_adapter, fun})

  defp grid_search(input, %{"start" => s, "wall" => wall} = args) do
    g = grid(input)
    start = Grid2D.find(g, s) || raise "no start"
    goal = if Map.has_key?(args, "goal"), do: Grid2D.find(g, args["goal"])
    nbrs = fn p -> Grid2D.neighbors4(g, p) |> Enum.reject(&(Grid2D.get(g, &1) == wall)) end
    {start, goal, nbrs}
  end

  defp adjacency(edges) do
    Enum.reduce(edges, %{}, fn [a, b], m -> Map.update(m, a, [b], &(&1 ++ [b])) end)
  end

  # --------------------------------------------------------------------------------- JSON

  # Kit results to JSON terms: tuples become lists, atoms strings, map keys strings.
  defp to_json(nil), do: nil
  defp to_json(b) when is_boolean(b), do: b
  defp to_json(a) when is_atom(a), do: Atom.to_string(a)
  defp to_json(t) when is_tuple(t), do: t |> Tuple.to_list() |> to_json()
  defp to_json(l) when is_list(l), do: Enum.map(l, &to_json/1)
  defp to_json(m) when is_map(m), do: Map.new(m, fn {k, v} -> {key(k), to_json(v)} end)
  defp to_json(v), do: v

  defp key(k) when is_binary(k), do: k
  defp key(k) when is_atom(k), do: Atom.to_string(k)
  defp key(k), do: inspect(k)

  # Deep equality: numbers numerically (floats within 1e-9 abs/rel), key order ignored.
  defp same?(a, b) when is_boolean(a) or is_boolean(b), do: a === b
  defp same?(a, b) when is_integer(a) and is_integer(b), do: a == b

  defp same?(a, b) when is_number(a) and is_number(b) do
    d = abs(a - b)
    d <= 1.0e-9 or d <= 1.0e-9 * max(abs(a), abs(b))
  end

  defp same?(a, b) when is_list(a) and is_list(b),
    do: length(a) == length(b) and Enum.all?(Enum.zip(a, b), fn {x, y} -> same?(x, y) end)

  defp same?(a, b) when is_map(a) and is_map(b),
    do: Enum.sort(Map.keys(a)) == Enum.sort(Map.keys(b)) and Enum.all?(a, fn {k, v} -> same?(v, b[k]) end)

  defp same?(a, b), do: a === b
end

Conformance.main(System.argv())
