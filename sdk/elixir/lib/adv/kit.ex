defmodule Adv.Kit do
  @moduledoc """
  The kit (`sdk/spec/KIT.md`): input shaping, math, combinatorics, cycles and memoization, over
  the Erlang host's `:adv_kit`. The data structures and searches have their own modules:

  | module | |
  |---|---|
  | `Adv.Grid2D` | the immutable kit grid (`Adv.Grid` is the grid *view*) |
  | `Adv.Point`, `Adv.Dir` | `{x, y}` tuples, the atoms `:n`, `:e`, `:s`, `:w` |
  | `Adv.Counter` | a plain map `%{key => count}` |
  | `Adv.Interval`, `Adv.IntervalSet` | inclusive `{lo, hi}` tuples, a sorted list of them |
  | `Adv.UnionFind` | an opaque, immutable union-find |
  | `Adv.Search` | `bfs`, `dfs`, `dijkstra`, `astar`, `flood_fill`, `regions`, `topo_sort` |

  `use Adv.Kit` imports this module and aliases all of the above (`Grid2D`, `Point`, `Dir`,
  `Counter`, `Interval`, `IntervalSet`, `UnionFind`, `Search`):

      use Adv.Kit

      def part1(input, ctx) do
        g = input |> grid() |> Grid2D.show(ctx, :map, "Maze")
        start = Grid2D.find(g, "S")
        open = fn p -> Grid2D.neighbors4(g, p) |> Enum.reject(&(Grid2D.get(g, &1) == "#")) end
        Search.bfs(start, open, Grid2D.find(g, "E"), viz: {ctx, g}).cost
      end

  Conventions: the data (text, grid, counter, start node) is always the first argument, so
  everything pipes; text is a string (charlists work too); "no result" is `nil`; structures are
  immutable values, and functions that "change" one return the new value.

  `Adv.Input` holds `lines/1`, `ints/1` and `int_rows/1` too: import one of the two modules, not
  both, or calls to those names are ambiguous.
  """

  defmacro __using__(_opts) do
    quote do
      import Adv.Kit
      alias Adv.{Counter, Dir, Grid2D, Interval, IntervalSet, Point, Search, UnionFind}, warn: false
    end
  end

  # ------------------------------------------------------------------------------- input (§1)

  @doc """
  The input's lines: split on `\\n`, strip one trailing `\\r` from each, drop trailing empty
  lines (interior ones are kept).

      iex> Adv.Kit.lines("a\\r\\n\\nb\\n\\n")
      ["a", "", "b"]
  """
  @spec lines(String.t()) :: [String.t()]
  defdelegate lines(text), to: :adv_kit

  @doc """
  Blocks separated by blank lines, each its lines joined with `\\n`. Alias: `sections/1`.

      iex> Adv.Kit.blocks("a\\nb\\n\\n\\nc\\n")
      ["a\\nb", "c"]
  """
  @spec blocks(String.t()) :: [String.t()]
  defdelegate blocks(text), to: :adv_kit

  @doc "Same as `blocks/1`."
  @spec sections(String.t()) :: [String.t()]
  defdelegate sections(text), to: :adv_kit

  @doc ~S'Whitespace-separated words. `words(" a  b\n")` is `["a", "b"]`.'
  @spec words(String.t()) :: [String.t()]
  defdelegate words(text), to: :adv_kit

  @doc ~S'The characters (Unicode scalar values) as one-character strings, newlines included.'
  @spec chars(String.t()) :: [String.t()]
  defdelegate chars(text), to: :adv_kit

  @doc """
  Every integer; a `-` is a sign only if the character before it is not alphanumeric.

      iex> Adv.Kit.ints("p=-3,4 v=5-8")
      [-3, 4, 5, 8]
  """
  @spec ints(String.t()) :: [integer()]
  defdelegate ints(text), to: :adv_kit

  @doc "Every run of digits, signs ignored."
  @spec uints(String.t()) :: [non_neg_integer()]
  defdelegate uints(text), to: :adv_kit

  @doc "Every number `\\d+(\\.\\d+)?`, as floats, with the `ints/1` sign rule."
  @spec floats(String.t()) :: [float()]
  defdelegate floats(text), to: :adv_kit

  @doc "`ints/1` of each of `lines/1` (`[]` for an empty line)."
  @spec int_rows(String.t()) :: [[integer()]]
  defdelegate int_rows(text), to: :adv_kit

  @doc ~S'A char grid (`Adv.Grid2D`) of `lines/1`: cells are one-character strings, short rows padded with `" "`.'
  @spec grid(String.t()) :: Adv.Grid2D.t()
  defdelegate grid(text), to: :adv_kit

  @doc "Like `grid/1`, but each cell is its digit value (`-1` for a non-digit)."
  @spec digit_grid(String.t()) :: Adv.Grid2D.t()
  defdelegate digit_grid(text), to: :adv_kit

  @doc """
  Match the whole string `s` against a pattern: `{}` (lazy text), `{:d}` (integer), `{:f}`
  (float), `{:w}` (non-space word), named as `{x:d}`; `{{`/`}}` are literal braces. Unnamed
  placeholders give a list, named ones a map with atom keys; `nil` if `s` doesn't match.
  Data first, so it pipes: `line |> parse("{} -> {}")`. A pattern is compiled once (cached).

      iex> Adv.Kit.parse("move 3 from 1 to 2", "move {:d} from {:d} to {:d}")
      [3, 1, 2]
      iex> Adv.Kit.parse("Bob: 12", "{name:w}: {age:d}")
      %{name: "Bob", age: 12}
      iex> Adv.Kit.parse("nope", "{:d}")
      nil
  """
  @spec parse(String.t(), String.t() | term()) :: list() | map() | nil
  def parse(s, pattern), do: nil_if_undefined(:adv_kit.parse(pattern, s))

  @doc "`parse/2` of each of `lines/1` (`nil` for a line that doesn't match)."
  @spec parse_lines(String.t(), String.t() | term()) :: [list() | map() | nil]
  def parse_lines(text, pattern),
    do: pattern |> :adv_kit.parse_lines(text) |> Enum.map(&nil_if_undefined/1)

  @doc "A precompiled pattern for `parse/2` (optional: patterns are cached anyway)."
  defdelegate pattern(pattern), to: :adv_kit

  # -------------------------------------------------------------------------------- math (§3)

  @doc "The greatest common divisor (non-negative)."
  @spec gcd(integer(), integer()) :: non_neg_integer()
  defdelegate gcd(a, b), to: :adv_kit

  @doc "The least common multiple of a list (or any enumerable) of integers."
  @spec lcm(Enumerable.t()) :: non_neg_integer()
  def lcm(values), do: :adv_kit.lcm(Enum.to_list(values))

  @doc "The least common multiple of two integers."
  @spec lcm(integer(), integer()) :: non_neg_integer()
  defdelegate lcm(a, b), to: :adv_kit

  @doc """
  Generalized Chinese remainder theorem: `{x, m}` with `x` the smallest non-negative solution of
  `x ≡ r_i (mod m_i)` and `m` the combined modulus, or `nil` if there is none.

      iex> Adv.Kit.crt([2, 3, 2], [3, 5, 7])
      {23, 105}
  """
  @spec crt([integer()], [pos_integer()]) :: {non_neg_integer(), pos_integer()} | nil
  def crt(residues, moduli),
    do: nil_if_undefined(:adv_kit.crt(Enum.to_list(residues), Enum.to_list(moduli)))

  @doc "The absolute area of a polygon given by its vertices in order (a float)."
  @spec shoelace([Adv.Point.t()]) :: float()
  def shoelace(points), do: :adv_kit.shoelace(Enum.to_list(points))

  @doc "Pick's theorem for a lattice polygon: `%{interior: i, boundary: b}`."
  @spec lattice_points([Adv.Point.t()]) :: %{interior: integer(), boundary: integer()}
  def lattice_points(points), do: :adv_kit.lattice_points(Enum.to_list(points))

  @doc """
  The `k`-element combinations, in itertools order.

      iex> Adv.Kit.combinations([1, 2, 3], 2)
      [[1, 2], [1, 3], [2, 3]]
  """
  @spec combinations(Enumerable.t(), non_neg_integer()) :: [list()]
  def combinations(items, k), do: :adv_kit.combinations(Enum.to_list(items), k)

  @doc "All orderings (by position), in itertools order."
  @spec permutations(Enumerable.t()) :: [list()]
  def permutations(items), do: :adv_kit.permutations(Enum.to_list(items))

  @doc """
  The first `x` in `lo..hi-1` for which the monotone `pred` is true, or `hi` if none is.

      iex> Adv.Kit.binary_search(0, 100, &(&1 * &1 >= 50))
      8
  """
  @spec binary_search(integer(), integer(), (integer() -> boolean())) :: integer()
  defdelegate binary_search(lo, hi, pred), to: :adv_kit

  @doc """
  `{mu, lambda}`: the index of the first repeated state and the cycle length of
  `start, step.(start), ...` (states compared exactly).
  """
  @spec find_cycle(t, (t -> t)) :: {non_neg_integer(), pos_integer()} when t: term()
  defdelegate find_cycle(start, step), to: :adv_kit

  @doc "The state after `n` steps, skipping ahead once the cycle is found."
  @spec nth_state(t, (t -> t), non_neg_integer()) :: t when t: term()
  defdelegate nth_state(start, step, n), to: :adv_kit

  @doc """
  A memoized version of `fun`. A 2-arity `fun` receives the memoized function itself first, for
  recursion; pass a tuple for several arguments. The cache lives in the calling process (one per
  `memoize/1` call) until it ends.

      iex> fib = Adv.Kit.memoize(fn
      ...>   _self, n when n < 2 -> n
      ...>   self, n -> self.(n - 1) + self.(n - 2)
      ...> end)
      iex> fib.(90)
      2880067194370816120
  """
  @spec memoize((a -> r) | ((a -> r), a -> r)) :: (a -> r) when a: term(), r: term()
  defdelegate memoize(fun), to: :adv_kit

  @doc false
  def nil_if_undefined(:undefined), do: nil
  def nil_if_undefined(x), do: x
end
