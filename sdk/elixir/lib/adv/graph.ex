defmodule Adv.Graph do
  @moduledoc """
  Graph views: nodes and edges, optionally positioned (create one with `Adv.graph/4`).

      g = Adv.graph(ctx, :caves, {["start", "a", "end"], [{"start", "a"}, {"a", "end", "3"}]},
                    title: "Caves", directed: true)
      Adv.Graph.add_edge(g, "start", "end")
      Adv.Graph.highlight(g, ["a"], [{"start", "a"}], :path)

  Nodes are an id, `{id, label}`, `{id, label, x, y}` or a map `%{id:, label:, x:, y:}`; edges
  are `{from, to}`, `{from, to, label}`, `[from, to]` or a map `%{from:, to:, label:}`. Ids and
  labels are text.
  """
  use Adv.View

  alias Adv.View

  @doc "Draw the edges with arrows (a builder)."
  @spec directed(View.t(), boolean()) :: View.t()
  def directed(view, on \\ true), do: :adv_graph.directed(view, on)

  @doc "Add node `id` with an optional label."
  @spec add_node(View.t(), term(), term()) :: :ok
  def add_node(view, id, label \\ nil), do: :adv_graph.add_node(view, id, label)

  @doc "Add node `id` with a label (or `nil`) at position `(x, y)`."
  @spec add_node(View.t(), term(), term(), number(), number()) :: :ok
  defdelegate add_node(view, id, label, x, y), to: :adv_graph

  @doc "Add an edge `from` -> `to` with an optional label."
  @spec add_edge(View.t(), term(), term(), term()) :: :ok
  def add_edge(view, from, to, label \\ nil), do: :adv_graph.add_edge(view, from, to, label)

  @doc "Remove node `id` (and its edges)."
  @spec remove_node(View.t(), term()) :: :ok
  defdelegate remove_node(view, id), to: :adv_graph

  @doc "Remove the edge `from` -> `to`."
  @spec remove_edge(View.t(), term(), term()) :: :ok
  defdelegate remove_edge(view, from, to), to: :adv_graph

  @doc "Relabel node `id`."
  @spec set_label(View.t(), term(), term()) :: :ok
  defdelegate set_label(view, id, label), to: :adv_graph

  @doc "Highlight `nodes` and `edges` (`{from, to}`) with `style` (default `:current`)."
  @spec highlight(View.t(), Enumerable.t(), Enumerable.t(), View.style()) :: :ok
  def highlight(view, nodes, edges, style \\ :current),
    do: :adv_graph.highlight(view, Enum.to_list(nodes), Enum.to_list(edges), style)

  @doc "Highlight `nodes` with `style`."
  @spec highlight_nodes(View.t(), Enumerable.t(), View.style()) :: :ok
  def highlight_nodes(view, nodes, style), do: highlight(view, nodes, [], style)

  @doc "Highlight `edges` (`{from, to}`) with `style`."
  @spec highlight_edges(View.t(), Enumerable.t(), View.style()) :: :ok
  def highlight_edges(view, edges, style), do: highlight(view, [], edges, style)

  @doc "Replace the whole graph: `{nodes, edges}` or `%{nodes: .., edges: ..}`."
  @spec snapshot(View.t(), {list(), list()} | map()) :: :ok
  defdelegate snapshot(view, graph), to: :adv_graph

  @doc "Replace the whole graph with `nodes` and `edges`."
  @spec snapshot(View.t(), list(), list()) :: :ok
  defdelegate snapshot(view, nodes, edges), to: :adv_graph
end
