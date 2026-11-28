defmodule Adv.Series do
  @moduledoc """
  Series views: named number sequences drawn as line charts (create one with `Adv.series/4`).

      s = Adv.series(ctx, :score, %{best: []}, title: "Score")
      Adv.Series.push(s, :best, 17)

  Series are a map (or a list of `{name, numbers}`) from a name to a list of numbers.
  """
  use Adv.View, highlights: false

  alias Adv.View

  @doc "Append `value` to the series `name`."
  @spec push(View.t(), String.t() | atom(), number()) :: :ok
  defdelegate push(view, name, value), to: :adv_series

  @doc "Clear the series `name`, or every series when `name` is `nil`."
  @spec clear(View.t(), String.t() | atom() | nil) :: :ok
  def clear(view, name \\ nil), do: :adv_series.clear(view, name)

  @doc "Clear every series."
  @spec clear_all(View.t()) :: :ok
  defdelegate clear_all(view), to: :adv_series

  @doc "Replace every series."
  @spec snapshot(View.t(), map() | list()) :: :ok
  defdelegate snapshot(view, series), to: :adv_series
end
