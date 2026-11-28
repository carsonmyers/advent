defmodule Adv.Memory do
  @moduledoc """
  Memory views: a row-wrapped strip of integer cells with named address pointers, for
  intcode-style puzzles (create one with `Adv.memory/4`).

      m = Adv.memory(ctx, :mem, ints(input), title: "Memory", width: 8, radix: 16)
      Adv.Memory.set(m, 3, 99)
      Adv.Memory.pointer(m, :ip, 4)
  """
  use Adv.View

  alias Adv.View

  @doc "The display radix: 2, 8, 10 or 16 (a builder)."
  @spec radix(View.t(), 2 | 8 | 10 | 16) :: View.t()
  defdelegate radix(view, radix), to: :adv_memory

  @doc "Cells per row (a builder)."
  @spec width(View.t(), pos_integer()) :: View.t()
  defdelegate width(view, width), to: :adv_memory

  @doc "Set the cell at `addr` to the integer `value`."
  @spec set(View.t(), non_neg_integer(), integer()) :: :ok
  defdelegate set(view, addr, value), to: :adv_memory

  @doc "Point the pointer `name` (e.g. `:ip`, `:sp`) at `addr` (`nil` removes it)."
  @spec pointer(View.t(), String.t() | atom(), non_neg_integer() | nil) :: :ok
  defdelegate pointer(view, name, addr), to: :adv_memory

  @doc "Highlight the cells at `addrs` with `style`."
  @spec highlight(View.t(), Enumerable.t(), View.style()) :: :ok
  def highlight(view, addrs, style), do: :adv_memory.highlight(view, Enum.to_list(addrs), style)

  @doc "Replace every cell; `base` is the address of the first one."
  @spec snapshot(View.t(), [integer()], non_neg_integer()) :: :ok
  def snapshot(view, cells, base \\ 0), do: :adv_memory.snapshot(view, Enum.to_list(cells), base)
end
