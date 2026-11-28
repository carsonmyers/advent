defmodule Adv.Grid do
  @moduledoc """
  Grid views: a 2D board of one-character cells (create one with `Adv.grid/4`).

      g = Adv.grid(ctx, :map, lines(input), title: "Map", palette: %{"#" => "#666666", ?O => :good})
      Adv.Grid.set(g, {1, 0}, ?@)
      Adv.Grid.highlight(g, [{1, 0}, {2, 0}], :frontier)
      Adv.frame(ctx, "step 1")

  A **cell value** is a string (one character), a codepoint (`?@`), or a small integer `0..9`
  (shown as its digit). Points are `{x, y}` or `[x, y]`; `x` is the column, `y` the row.
  """
  use Adv.View

  alias Adv.View

  # builders

  @doc "Cell value -> style or `\"#rrggbb\"` (a builder): `%{\"#\" => \"#555555\", ?O => :good}`."
  @spec palette(View.t(), map() | [{term(), View.style()}]) :: View.t()
  defdelegate palette(view, palette), to: :adv_grid

  @doc "The width of a cell in characters (a builder)."
  @spec cell_width(View.t(), pos_integer()) :: View.t()
  defdelegate cell_width(view, width), to: :adv_grid

  @doc "Show row/column rulers (a builder)."
  @spec rulers(View.t(), boolean()) :: View.t()
  def rulers(view, on \\ true), do: :adv_grid.rulers(view, on)

  # ops

  @doc "Set the cell at `{x, y}` to `value`."
  @spec set(View.t(), View.point(), term()) :: :ok
  defdelegate set(view, point, value), to: :adv_grid

  @doc "Set the cell at column `x`, row `y` to `value`."
  @spec set(View.t(), integer(), integer(), term()) :: :ok
  defdelegate set(view, x, y, value), to: :adv_grid

  @doc "Set many cells: a list of `{{x, y}, value}` pairs or `{x, y, value}` triples."
  @spec set_many(View.t(), Enumerable.t()) :: :ok
  def set_many(view, cells), do: :adv_grid.set_many(view, Enum.to_list(cells))

  @doc "Set every cell to `value`."
  @spec fill(View.t(), term()) :: :ok
  defdelegate fill(view, value), to: :adv_grid

  @doc "Resize the grid; new cells are `fill` (a space when `nil`)."
  @spec resize(View.t(), non_neg_integer(), non_neg_integer(), term()) :: :ok
  def resize(view, width, height, fill \\ nil), do: :adv_grid.resize(view, width, height, fill)

  @doc "Highlight `points` with `style`."
  @spec highlight(View.t(), Enumerable.t(), View.style()) :: :ok
  def highlight(view, points, style), do: :adv_grid.highlight(view, Enum.to_list(points), style)

  @doc "Put a labelled marker at `{x, y}`, with an optional style."
  @spec marker(View.t(), View.point(), String.t() | atom(), View.style() | nil) :: :ok
  def marker(view, point, label, style \\ nil) when is_tuple(point) or is_list(point),
    do: :adv_grid.marker(view, point, label, style)

  @doc "Remove every marker."
  @spec clear_markers(View.t()) :: :ok
  defdelegate clear_markers(view), to: :adv_grid

  @doc """
  Replace the whole grid: a string with newlines, or a list of rows, a row being a string (one
  cell per character), a charlist or a list of cell values. Rows are padded with spaces.
  """
  @spec snapshot(View.t(), String.t() | list()) :: :ok
  defdelegate snapshot(view, rows), to: :adv_grid
end
