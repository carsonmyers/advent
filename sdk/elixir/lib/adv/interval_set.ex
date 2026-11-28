defmodule Adv.IntervalSet do
  @moduledoc """
  A kit interval set (`sdk/spec/KIT.md` §2): a sorted list of disjoint, non-adjacent inclusive
  `{lo, hi}` intervals, over the host's `:adv_interval_set`. Immutable: `add`/`remove` return
  the new set.

      iex> Adv.IntervalSet.new() |> Adv.IntervalSet.add(1, 10) |> Adv.IntervalSet.remove(4, 6)
      [{1, 3}, {7, 10}]
  """

  @type t :: [Adv.Interval.t()]

  @doc "A set of the given intervals (empty by default)."
  @spec new(Enumerable.t()) :: t()
  def new(intervals \\ []), do: :adv_interval_set.new(Enum.to_list(intervals))

  @doc "The set with an interval (`{lo, hi}`) added."
  defdelegate add(set, interval), to: :adv_interval_set
  @doc "The set with `lo..hi` added."
  defdelegate add(set, lo, hi), to: :adv_interval_set
  @doc "The set with an interval removed."
  defdelegate remove(set, interval), to: :adv_interval_set
  @doc "The set with `lo..hi` removed."
  defdelegate remove(set, lo, hi), to: :adv_interval_set

  @doc "Whether `x` is in the set."
  @spec contains?(t(), integer()) :: boolean()
  def contains?(set, x), do: :adv_interval_set.contains(set, x)

  @doc "The number of integers covered."
  defdelegate total(set), to: :adv_interval_set
  @doc "The intervals (the set itself)."
  defdelegate intervals(set), to: :adv_interval_set
end
