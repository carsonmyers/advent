defmodule Adv.Array do
  @moduledoc """
  Array views: a row of values with named pointers (create one with `Adv.array/4`).

      a = Adv.array(ctx, :stack, [3, 1, 2], title: "Stack")
      Adv.Array.push(a, 5)
      Adv.Array.pointer(a, :i, 0)
      Adv.Array.swap(a, 0, 1)

  Items are sent as JSON: numbers, strings, booleans, `nil` (null), atoms, lists and maps;
  other terms as their `inspect/1` text.
  """
  use Adv.View

  alias Adv.{Internal, View}

  @doc "Set item `i` to `value`."
  @spec set(View.t(), non_neg_integer(), term()) :: :ok
  def set(view, i, value), do: :adv_array.set(view, i, Internal.json(value))

  @doc "Append `value`."
  @spec push(View.t(), term()) :: :ok
  def push(view, value), do: :adv_array.push(view, Internal.json(value))

  @doc "Remove the last item."
  @spec pop(View.t()) :: :ok
  defdelegate pop(view), to: :adv_array

  @doc "Insert `value` before index `i`."
  @spec insert(View.t(), non_neg_integer(), term()) :: :ok
  def insert(view, i, value), do: :adv_array.insert(view, i, Internal.json(value))

  @doc "Remove item `i`."
  @spec remove(View.t(), non_neg_integer()) :: :ok
  defdelegate remove(view, i), to: :adv_array

  @doc "Swap items `i` and `j`."
  @spec swap(View.t(), non_neg_integer(), non_neg_integer()) :: :ok
  defdelegate swap(view, i, j), to: :adv_array

  @doc "Point the pointer `name` at index `i` (`nil` removes it)."
  @spec pointer(View.t(), String.t() | atom(), non_neg_integer() | nil) :: :ok
  defdelegate pointer(view, name, i), to: :adv_array

  @doc "Highlight the items at `indices` with `style`."
  @spec highlight(View.t(), Enumerable.t(), View.style()) :: :ok
  def highlight(view, indices, style),
    do: :adv_array.highlight(view, Enum.to_list(indices), style)

  @doc "Replace every item."
  @spec snapshot(View.t(), Enumerable.t()) :: :ok
  def snapshot(view, items), do: :adv_array.snapshot(view, items(items))

  @doc false
  def items(nil), do: []
  def items(items), do: Enum.map(items, &Internal.json/1)
end
