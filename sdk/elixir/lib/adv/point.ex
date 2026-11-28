defmodule Adv.Point do
  @moduledoc """
  Kit points (`sdk/spec/KIT.md` §2): plain `{x, y}` tuples (column, row; `y` grows downward),
  over the host's `:adv_point`. Every function also accepts `[x, y]`.

  Elixir's term order compares `{x, y}` by `x` first. For the kit's row-major order (by `y`,
  then `x`) use `sort/1`, or pass this module as the sorter: `Enum.sort(points, Adv.Point)`,
  `Enum.min(points, Adv.Point)` (it has a `compare/2` returning `:lt | :eq | :gt`).

      iex> Adv.Point.add({1, 2}, {3, 4})
      {4, 6}
      iex> Adv.Point.move({0, 0}, :n, 3)
      {0, -3}
      iex> Enum.sort([{1, 1}, {2, 0}], Adv.Point)
      [{2, 0}, {1, 1}]
  """

  @type t :: {integer(), integer()}

  @doc "A point from `{x, y}` or `[x, y]`."
  defdelegate new(point), to: :adv_point
  @doc "The point `{x, y}`."
  defdelegate new(x, y), to: :adv_point
  @doc "The column."
  defdelegate x(point), to: :adv_point
  @doc "The row."
  defdelegate y(point), to: :adv_point
  @doc "`a + b`."
  defdelegate add(a, b), to: :adv_point
  @doc "`a - b`."
  defdelegate sub(a, b), to: :adv_point
  @doc "`point * k`."
  defdelegate mul(point, k), to: :adv_point
  @doc "`-point`."
  defdelegate neg(point), to: :adv_point
  @doc "`|ax - bx| + |ay - by|`."
  defdelegate manhattan(a, b), to: :adv_point
  @doc "The 4 neighbors, in the order N, E, S, W."
  defdelegate neighbors4(point), to: :adv_point
  @doc "The 8 neighbors, in the order N, NE, E, SE, S, SW, W, NW."
  defdelegate neighbors8(point), to: :adv_point

  @doc "The point `n` steps (default 1) in direction `dir` (an `Adv.Dir` or anything `Adv.Dir.from_char/1` accepts)."
  @spec move(t(), term(), integer()) :: t()
  def move(point, dir, n \\ 1), do: :adv_point.move(point, dir, n)

  @doc "Row-major comparison: `:lt`, `:eq` or `:gt` (so `Enum.sort(points, Adv.Point)` works)."
  @spec compare(t(), t()) :: :lt | :eq | :gt
  defdelegate compare(a, b), to: :adv_point

  @doc "Row-major `a <= b`."
  @spec le?(t(), t()) :: boolean()
  def le?(a, b), do: :adv_point.le(a, b)

  @doc "The points sorted row-major (by `y`, then `x`)."
  @spec sort(Enumerable.t()) :: [t()]
  def sort(points), do: :adv_point.sort(Enum.to_list(points))
end
