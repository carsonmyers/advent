defmodule Adv.UnionFind do
  @moduledoc """
  A kit union-find (`sdk/spec/KIT.md` §2), immutable and opaque, over the host's
  `:adv_union_find`. Elements are `0..n-1` (`new(n)`) or any terms (`new(list)`; unknown
  elements are added on first use).

  `union/3` returns `{merged?, uf}` (as KIT.md's `union -> bool`); `join/3` returns just the
  new union-find, for pipes and reductions:

      iex> uf = Enum.reduce([{0, 1}, {2, 3}, {1, 0}], Adv.UnionFind.new(5), fn {a, b}, uf ->
      ...>   Adv.UnionFind.join(uf, a, b)
      ...> end)
      iex> {Adv.UnionFind.groups(uf), Adv.UnionFind.same?(uf, 1, 0), Adv.UnionFind.members(uf)}
      {3, true, [[0, 1], [2, 3], [4]]}
  """

  @type t :: :adv_union_find.union_find()

  @doc "A union-find of `0..n-1` (an integer `n`) or of the elements of a list."
  @spec new(non_neg_integer() | Enumerable.t()) :: t()
  def new(n) when is_integer(n), do: :adv_union_find.new(n)
  def new(elems), do: :adv_union_find.new(Enum.to_list(elems))

  @doc "The representative of `x`'s group."
  defdelegate find(uf, x), to: :adv_union_find

  @doc "Merge the groups of `a` and `b`: `{true, uf}` if they were separate, else `{false, uf}`."
  @spec union(t(), term(), term()) :: {boolean(), t()}
  defdelegate union(uf, a, b), to: :adv_union_find

  @doc "Like `union/3`, returning only the union-find."
  @spec join(t(), term(), term()) :: t()
  defdelegate join(uf, a, b), to: :adv_union_find

  @doc "Whether `a` and `b` are in the same group."
  @spec same?(t(), term(), term()) :: boolean()
  def same?(uf, a, b), do: :adv_union_find.same(uf, a, b)

  @doc "The size of `x`'s group."
  defdelegate size(uf, x), to: :adv_union_find
  @doc "The number of groups."
  defdelegate groups(uf), to: :adv_union_find
  @doc "The group sizes, descending."
  defdelegate group_sizes(uf), to: :adv_union_find
  @doc "The groups as sorted lists of elements, ordered by their smallest element."
  defdelegate members(uf), to: :adv_union_find
end
