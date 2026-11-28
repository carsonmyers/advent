defmodule Adv.Grid2D do
  @moduledoc """
  The kit grid (`sdk/spec/KIT.md` §2, §4): an immutable rectangular grid over the host's
  `:adv_grid2d`. Named `Grid2D` because `Adv.Grid` is the grid *view* module.

      g = Adv.Kit.grid(input)                      # cells are one-character strings ("#")
      start = Adv.Grid2D.find(g, "S")
      g = Adv.Grid2D.set(g, start, ".")            # returns the new grid
      Adv.Grid2D.neighbors4(g, start)              # in-bounds, in the order N, E, S, W

  The grid is always the first argument (it pipes), and functions that change it return the new
  grid. Points are `{x, y}` (column, row; origin top-left) or `[x, y]`; most functions also have
  an `x, y` form. Cells are any terms; `Adv.Kit.grid/1` makes one-character strings (so compare
  with `"#"`, not `?#`), `Adv.Kit.digit_grid/1` integers. "No cell" is `nil`.

  **Views.** `show(g, ctx, id, opts)` declares a grid view of `g` and returns `g` linked to it:
  from then on `set/3` and `fill/2` on that grid (and the grids derived from it by
  `set`/`fill`/`update`) also patch the view. Shape changes (`transpose/1`, `map/2`, ...)
  return unlinked grids. Below verbosity 2 `show/4` links nothing, so `set/3` costs nothing.
  Pass a shown grid as a search's `viz: {ctx, grid}`.

  The grid is a host record, not a struct: use these functions, not `Enum` (`to_list/1` gives
  `[{point, cell}]`, `to_map/1` a map, `positions/1` every point).
  """

  alias Adv.Kit

  @type t :: :adv_grid2d.grid()
  @type point :: {integer(), integer()} | [integer()]

  # ---------------------------------------------------------------------------- construction

  @doc "A `w` x `h` grid filled with `fill`."
  @spec new(non_neg_integer(), non_neg_integer(), term()) :: t()
  defdelegate new(w, h, fill), to: :adv_grid2d

  @doc """
  From rows: a row is a string (one cell per character) or a list of cells. Short rows are
  padded with `pad`.
  """
  @spec from_rows(Enumerable.t(), term()) :: t()
  def from_rows(rows, pad \\ " "), do: :adv_grid2d.from_rows(Enum.to_list(rows), pad)

  @doc "A char grid of the text's lines (`Adv.Kit.grid/1`), each cell mapped through `fun` if given."
  @spec from_text(String.t(), (String.t() -> term()) | nil) :: t()
  def from_text(text, fun \\ nil)
  def from_text(text, nil), do: :adv_grid2d.from_text(text)
  def from_text(text, fun), do: :adv_grid2d.from_text(text, fun)

  @doc """
  From a map `%{{x, y} => cell}`: the box from `{0, 0}` to the largest coordinates (or of
  `{w, h}` if given), missing cells `fill`.
  """
  @spec from_map(map(), term(), {non_neg_integer(), non_neg_integer()} | nil) :: t()
  def from_map(map, fill \\ ".", size \\ nil)
  def from_map(map, fill, nil), do: :adv_grid2d.from_map(map, fill)
  def from_map(map, fill, size), do: :adv_grid2d.from_map(map, fill, size)

  # ---------------------------------------------------------------------------------- access

  @doc "The number of columns."
  defdelegate width(grid), to: :adv_grid2d
  @doc "The number of rows."
  defdelegate height(grid), to: :adv_grid2d
  @doc "`{width, height}`."
  defdelegate size(grid), to: :adv_grid2d

  @doc "Whether `term` is a kit grid."
  @spec grid?(term()) :: boolean()
  def grid?(term), do: :adv_grid2d.is_grid(term)

  @doc "The cell at a point, or `nil` outside the grid."
  @spec get(t(), point()) :: term() | nil
  def get(grid, point), do: Kit.nil_if_undefined(:adv_grid2d.get(grid, point))

  @doc "The cell at `(x, y)`, or `nil` outside the grid."
  @spec get(t(), integer(), integer()) :: term() | nil
  def get(grid, x, y), do: Kit.nil_if_undefined(:adv_grid2d.get(grid, x, y))

  @doc "The cell at a point; raises `ErlangError` (`{:out_of_bounds, {x, y}}`) outside."
  defdelegate at(grid, point), to: :adv_grid2d
  @doc "`at/2` with `x, y`."
  defdelegate at(grid, x, y), to: :adv_grid2d

  @doc "The cell with both coordinates taken modulo the size (negatives wrap too)."
  defdelegate get_wrap(grid, point), to: :adv_grid2d
  @doc "`get_wrap/2` with `x, y`."
  defdelegate get_wrap(grid, x, y), to: :adv_grid2d

  @doc "Whether the point is inside the grid."
  @spec in_bounds?(t(), point()) :: boolean()
  def in_bounds?(grid, point), do: :adv_grid2d.in_bounds(grid, point)
  @doc "`in_bounds?/2` with `x, y`."
  @spec in_bounds?(t(), integer(), integer()) :: boolean()
  def in_bounds?(grid, x, y), do: :adv_grid2d.in_bounds(grid, x, y)

  @doc "The grid with the cell at a point set to `value` (a shown grid also patches its view)."
  @spec set(t(), point(), term()) :: t()
  defdelegate set(grid, point, value), to: :adv_grid2d
  @doc "`set/3` with `x, y`."
  @spec set(t(), integer(), integer(), term()) :: t()
  defdelegate set(grid, x, y, value), to: :adv_grid2d

  @doc "The grid with the cell at a point replaced by `fun.(cell)`."
  @spec update(t(), point(), (term() -> term())) :: t()
  defdelegate update(grid, point, fun), to: :adv_grid2d
  @doc "`update/3` with `x, y`."
  defdelegate update(grid, x, y, fun), to: :adv_grid2d

  @doc "The grid with every cell set to `value`."
  @spec fill(t(), term()) :: t()
  defdelegate fill(grid, value), to: :adv_grid2d

  # --------------------------------------------------------------------------------- queries

  @doc "The first point (row-major) whose cell equals `value` (or satisfies it, if a 1-arity function), or `nil`."
  @spec find(t(), term()) :: {integer(), integer()} | nil
  def find(grid, value), do: Kit.nil_if_undefined(:adv_grid2d.find(grid, value))

  @doc "All matching points, row-major (`value` a cell or a predicate)."
  @spec find_all(t(), term()) :: [{integer(), integer()}]
  defdelegate find_all(grid, value), to: :adv_grid2d

  @doc "The number of matching cells (`value` a cell or a predicate)."
  @spec count(t(), term()) :: non_neg_integer()
  defdelegate count(grid, value), to: :adv_grid2d

  @doc "In-bounds 4-neighbors of a point, in the order N, E, S, W."
  defdelegate neighbors4(grid, point), to: :adv_grid2d
  @doc "`neighbors4/2` with `x, y`."
  defdelegate neighbors4(grid, x, y), to: :adv_grid2d
  @doc "In-bounds 8-neighbors, in the order N, NE, E, SE, S, SW, W, NW."
  defdelegate neighbors8(grid, point), to: :adv_grid2d
  @doc "`neighbors8/2` with `x, y`."
  defdelegate neighbors8(grid, x, y), to: :adv_grid2d

  @doc "Every point, row-major."
  defdelegate positions(grid), to: :adv_grid2d
  @doc "`[{{x, y}, cell}]`, row-major."
  defdelegate to_list(grid), to: :adv_grid2d
  @doc "`%{{x, y} => cell}`."
  defdelegate to_map(grid), to: :adv_grid2d

  @doc """
  Reduce over the cells in row-major order, `Enum.reduce/3`-style: `fun.(point, cell, acc)`.

      Adv.Grid2D.reduce(g, 0, fn {x, _}, "O", acc -> acc + x; _, _, acc -> acc end)
  """
  @spec reduce(t(), acc, ({integer(), integer()}, term(), acc -> acc)) :: acc when acc: term()
  def reduce(grid, acc, fun), do: :adv_grid2d.fold(grid, fun, acc)

  @doc "The rows as lists of cells."
  defdelegate rows(grid), to: :adv_grid2d
  @doc "The columns as lists of cells."
  defdelegate cols(grid), to: :adv_grid2d
  @doc "Row `y` as a list."
  defdelegate row(grid, y), to: :adv_grid2d
  @doc "Column `x` as a list."
  defdelegate col(grid, x), to: :adv_grid2d

  # ------------------------------------------------------------------------- transformations

  @doc "Rows become columns."
  defdelegate transpose(grid), to: :adv_grid2d
  @doc "Rotated 90 degrees clockwise."
  defdelegate rotate_cw(grid), to: :adv_grid2d
  @doc "Rotated 90 degrees counter-clockwise."
  defdelegate rotate_ccw(grid), to: :adv_grid2d
  @doc "Mirrored left-right."
  defdelegate flip_h(grid), to: :adv_grid2d
  @doc "Mirrored top-bottom."
  defdelegate flip_v(grid), to: :adv_grid2d

  @doc "A new grid with `fun.(cell)` (or `fun.(point, cell)` for a 2-arity `fun`) in every cell."
  @spec map(t(), (term() -> term()) | ({integer(), integer()}, term() -> term())) :: t()
  defdelegate map(grid, fun), to: :adv_grid2d

  @doc "The rows joined with `\\n`, each row its cells' text concatenated (integers in decimal)."
  @spec to_string(t()) :: String.t()
  defdelegate to_string(grid), to: :adv_grid2d

  # ----------------------------------------------------------------------------- views (§4)

  @doc """
  Declare grid view `id` showing the grid's cells and return the grid linked to it (see the
  module doc). `opts` is a title or a keyword list with `:title`, `:props` and `:palette`
  (`%{cell => style}`, cells as strings or codepoints, as in `Adv.Grid.palette/2`).

      g = input |> Adv.Kit.grid() |> Adv.Grid2D.show(ctx, :map, title: "Map", palette: %{"#" => :dim})
  """
  @spec show(t(), Adv.ctx(), term(), Adv.view_opts()) :: t()
  def show(grid, ctx, id, opts \\ []) do
    {host, builders} = Adv.Internal.view_opts(opts, [], [:palette])
    g = :adv_grid2d.show(grid, ctx, id, host)
    Adv.Internal.build(:adv_grid2d.view(g), Adv.Grid, builders)
    g
  end

  @doc """
  The linked view handle (for `Adv.Grid.highlight/3`, markers, ...), or the inert
  `:adv_null_view`.
  """
  @spec view(t()) :: Adv.View.t()
  defdelegate view(grid), to: :adv_grid2d

  @doc "The same grid, no longer patching its view."
  @spec unlink(t()) :: t()
  defdelegate unlink(grid), to: :adv_grid2d
end
