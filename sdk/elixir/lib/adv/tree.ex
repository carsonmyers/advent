defmodule Adv.Tree do
  @moduledoc """
  Tree views: nodes with parents (create one with `Adv.tree/4`).

      t = Adv.tree(ctx, :fs, [%{id: "/", label: "/"}], title: "Files")
      Adv.Tree.add_node(t, "a", "a (dir)", "/")
      Adv.Tree.highlight(t, ["a"], :current)

  Nodes (for the constructor and `snapshot/2`) are maps `%{id: .., label: .., parent: ..}`
  (atom or string keys; `label` and `parent` optional) or tuples `{id, label}` /
  `{id, label, parent}`. Ids and labels are text.
  """
  use Adv.View

  alias Adv.View

  @doc "Add a node, labelled `label` (its id when `nil`), under `parent` (a root when `nil`)."
  @spec add_node(View.t(), term(), term(), term()) :: :ok
  def add_node(view, id, label \\ nil, parent \\ nil),
    do: :adv_tree.add_node(view, id, label || id, parent)

  @doc "Relabel node `id`."
  @spec set_label(View.t(), term(), term()) :: :ok
  defdelegate set_label(view, id, label), to: :adv_tree

  @doc "Remove node `id` and its subtree."
  @spec remove(View.t(), term()) :: :ok
  defdelegate remove(view, id), to: :adv_tree

  @doc "Highlight the nodes `ids` with `style`."
  @spec highlight(View.t(), Enumerable.t(), View.style()) :: :ok
  def highlight(view, ids, style), do: :adv_tree.highlight(view, Enum.to_list(ids), style)

  @doc "Replace every node."
  @spec snapshot(View.t(), list()) :: :ok
  defdelegate snapshot(view, nodes), to: :adv_tree
end
