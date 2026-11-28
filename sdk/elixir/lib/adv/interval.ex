defmodule Adv.Interval do
  @moduledoc """
  Kit intervals (`sdk/spec/KIT.md` §2): `{lo, hi}` tuples, **inclusive** on both ends, over the
  host's `:adv_interval`. Functions also accept `[lo, hi]`. (`lo..hi` ranges are not intervals:
  convert with `{r.first, r.last}`.)

      iex> Adv.Interval.merge([{5, 8}, {1, 3}, {4, 4}, {10, 12}])
      [{1, 8}, {10, 12}]
      iex> Adv.Interval.intersect({1, 5}, {7, 9})
      nil
  """

  @type t :: {integer(), integer()}

  @doc "An interval from `{lo, hi}` or `[lo, hi]`."
  defdelegate new(interval), to: :adv_interval
  @doc "The interval `{lo, hi}`."
  defdelegate new(lo, hi), to: :adv_interval
  @doc "`hi - lo + 1` (0 if empty)."
  defdelegate len(interval), to: :adv_interval

  @doc "Whether `lo <= x <= hi`."
  @spec contains?(t(), integer()) :: boolean()
  def contains?(interval, x), do: :adv_interval.contains(interval, x)

  @doc "The overlap of two intervals, or `nil`."
  @spec intersect(t(), t()) :: t() | nil
  def intersect(a, b), do: Adv.Kit.nil_if_undefined(:adv_interval.intersect(a, b))

  @doc "Whether two intervals overlap."
  @spec overlaps?(t(), t()) :: boolean()
  def overlaps?(a, b), do: :adv_interval.overlaps(a, b)

  @doc "The intervals sorted, with overlapping or adjacent ones coalesced."
  @spec merge(Enumerable.t()) :: [t()]
  def merge(intervals), do: :adv_interval.merge(Enum.to_list(intervals))
end
