defmodule Adv.Map do
  @moduledoc """
  Map views: a key/value table, e.g. registers or counters (create one with `Adv.map/4`).

      regs = Adv.map(ctx, :regs, %{a: 0, b: 0}, title: "Registers", sorted: true)
      Adv.Map.set(regs, :a, 42)
      Adv.Map.highlight(regs, [:a], :current)

  Keys are text (strings, atoms, numbers; other terms as their `inspect/1` text). Values are
  sent as JSON (`nil` is null). Entries are a map or a list of `{key, value}` (keyword lists
  included; a list keeps its order).

  Don't `alias Adv.Map` in a module that also uses Elixir's `Map`.
  """
  use Adv.View

  alias Adv.{Internal, View}

  @doc "Show the entries sorted by key (a builder)."
  @spec sorted(View.t(), boolean()) :: View.t()
  def sorted(view, on \\ true), do: :adv_map.sorted(view, on)

  @doc "Set `key` to `value`."
  @spec set(View.t(), term(), term()) :: :ok
  def set(view, key, value), do: :adv_map.set(view, Internal.text(key), Internal.json(value))

  @doc "Delete `key`."
  @spec delete(View.t(), term()) :: :ok
  def delete(view, key), do: :adv_map.delete(view, Internal.text(key))

  @doc "Remove every entry."
  @spec clear(View.t()) :: :ok
  defdelegate clear(view), to: :adv_map

  @doc "Set several entries (a map or a list of `{key, value}`)."
  @spec update(View.t(), map() | list()) :: :ok
  def update(view, entries), do: :adv_map.update(view, Internal.entries(entries))

  @doc "Highlight the entries of `keys` with `style`."
  @spec highlight(View.t(), Enumerable.t(), View.style()) :: :ok
  def highlight(view, keys, style),
    do: :adv_map.highlight(view, Enum.map(keys, &Internal.text/1), style)

  @doc "Replace every entry."
  @spec snapshot(View.t(), map() | list()) :: :ok
  def snapshot(view, entries), do: :adv_map.snapshot(view, Internal.entries(entries))
end
