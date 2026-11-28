defmodule Adv.Counter do
  @moduledoc """
  A kit counter (`sdk/spec/KIT.md` §2): a plain map `%{key => count}`, over the host's
  `:adv_counter`. `Enum.frequencies/1` makes one too; this module adds `most_common/1,2`.

      iex> "b a b" |> Adv.Kit.words() |> Adv.Counter.new() |> Adv.Counter.most_common()
      [{"b", 2}, {"a", 1}]
  """

  @type t :: %{optional(term()) => integer()}

  @doc "A counter of the items of an enumerable (empty by default)."
  @spec new(Enumerable.t()) :: t()
  def new(items \\ []), do: :adv_counter.new(Enum.to_list(items))

  @doc "The counter with `n` (default 1) added to `key`."
  @spec add(t(), term(), integer()) :: t()
  def add(counter, key, n \\ 1), do: :adv_counter.add(counter, key, n)

  @doc "The count of `key` (0 if absent)."
  @spec get(t(), term()) :: integer()
  defdelegate get(counter, key), to: :adv_counter

  @doc "`[{key, count}]` by count descending, then key ascending; the first `n` if given."
  @spec most_common(t(), non_neg_integer() | nil) :: [{term(), integer()}]
  def most_common(counter, n \\ nil)
  def most_common(counter, nil), do: :adv_counter.most_common(counter)
  def most_common(counter, n), do: :adv_counter.most_common(counter, n)

  @doc "The sum of the counts."
  @spec total(t()) :: integer()
  defdelegate total(counter), to: :adv_counter
end
