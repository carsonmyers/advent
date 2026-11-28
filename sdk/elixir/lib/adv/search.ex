defmodule Adv.Search do
  @moduledoc """
  Kit graph searches (`sdk/spec/KIT.md` §3, §4), over the host's `:adv_search`.

  The searches are generic over the node type (any term, compared exactly) and take a
  neighbors function: `fn node -> [node] end` (`bfs`, `dfs`) or
  `fn node -> [{node, cost}] end` (`dijkstra`, `astar`). A `goal` is a node, a
  `fn node -> boolean end`, or `nil` (explore everything reachable).

      res = Adv.Search.bfs(start, &open_neighbors/1, goal)
      res.cost                 # the goal's distance, or nil if not reached
      res.path                 # [start, ..., goal], or nil
      res.dist                 # %{node => distance} for every node reached
      Adv.Search.path_to(res, other)

  A `bfs`/`dijkstra` result is a map `%{dist:, prev:, goal:, path:, cost:, start:}` (`goal`,
  `path` and `cost` are `nil` when no goal was reached).

  **Options** (a keyword list, last argument): `viz: {ctx, view}` or `{ctx, view, every}`, and
  `every: n`. `view` is a grid view id, a view handle (`Adv.grid/4`) or a shown `Adv.Grid2D`;
  the search then highlights `:frontier`, `:visited` and finally `:path` on it, with a frame
  per BFS layer or per `every` pops. Nodes are drawn when they are `{x, y}` or a tuple whose
  first element is `{x, y}` (e.g. `{pos, dir}` states). Below verbosity 2 it costs nothing.
  `bfs(start, nbrs, viz: ...)` (options in the goal's place) also works.
  """

  @type result :: %{
          dist: %{optional(term()) => number()},
          prev: %{optional(term()) => term()},
          goal: term() | nil,
          path: [term()] | nil,
          cost: number() | nil,
          start: term()
        }

  @search_opts [:viz, :every]

  @doc "Breadth-first search from `start`, stopping at `goal` (if given)."
  @spec bfs(term(), (term() -> [term()]), term(), keyword()) :: result()
  def bfs(start, neighbors, goal \\ nil, opts \\ []) do
    {goal, opts} = goal_opts(goal, opts, @search_opts)
    result(:adv_search.bfs(start, neighbors, goal, opts))
  end

  @doc "Dijkstra from `start` (non-negative costs), stopping at `goal` (if given)."
  @spec dijkstra(term(), (term() -> [{term(), number()}]), term(), keyword()) :: result()
  def dijkstra(start, neighbors, goal \\ nil, opts \\ []) do
    {goal, opts} = goal_opts(goal, opts, @search_opts)
    result(:adv_search.dijkstra(start, neighbors, goal, opts))
  end

  @doc """
  A* from `start` to `goal`, with an admissible `heuristic.(node)`: `%{cost:, path:}`, or `nil`
  if the goal can't be reached.
  """
  @spec astar(term(), (term() -> [{term(), number()}]), (term() -> number()), term(), keyword()) ::
          %{cost: number(), path: [term()]} | nil
  def astar(start, neighbors, heuristic, goal, opts \\ []) do
    opts = opts |> Keyword.validate!(@search_opts) |> Map.new()
    Adv.Kit.nil_if_undefined(:adv_search.astar(start, neighbors, heuristic, goal, opts))
  end

  @doc "Depth-first visit order (preorder, neighbors in the order given)."
  @spec dfs(term(), (term() -> [term()])) :: [term()]
  defdelegate dfs(start, neighbors), to: :adv_search

  @doc """
  The 4-connected points of `grid` reachable from `start` (BFS order) through cells equal to
  the start cell, or for which `same: fn start_cell, cell -> boolean end` holds. Options:
  `:same`, `:viz`, `:every`. `[]` if `start` is outside.
  """
  @spec flood_fill(Adv.Grid2D.t(), Adv.Point.t(), keyword()) :: [Adv.Point.t()]
  def flood_fill(grid, start, opts \\ []) do
    opts = opts |> Keyword.validate!([:same | @search_opts]) |> Map.new()
    :adv_search.flood_fill(grid, start, opts)
  end

  @doc "All 4-connected groups of equal cells, each in BFS order, ordered by their first cell."
  @spec regions(Adv.Grid2D.t()) :: [[Adv.Point.t()]]
  defdelegate regions(grid), to: :adv_search

  @doc """
  Kahn's topological order of `nodes` (plus any node only in `edges`); an edge `{a, b}` (or
  `[a, b]`) puts `a` before `b`, ties go to the smallest node. `nil` if there is a cycle.

      iex> Adv.Search.topo_sort([:c, :b, :a], [{:a, :c}])
      [:a, :b, :c]
  """
  @spec topo_sort(Enumerable.t(), Enumerable.t()) :: [term()] | nil
  def topo_sort(nodes, edges),
    do: Adv.Kit.nil_if_undefined(:adv_search.topo_sort(Enum.to_list(nodes), Enum.to_list(edges)))

  @doc "The path from the search's start to `node` (both included), or `nil` if not reached."
  @spec path_to(result(), term()) :: [term()] | nil
  def path_to(result, node), do: Adv.Kit.nil_if_undefined(:adv_search.path_to(result, node))

  # Options given in the goal's place: bfs(start, nbrs, viz: ...).
  defp goal_opts([{k, _} | _] = goal, [], keys) when is_atom(k) do
    if Keyword.keyword?(goal) and Enum.all?(Keyword.keys(goal), &(&1 in keys)),
      do: {nil, Map.new(goal)},
      else: {goal, %{}}
  end

  defp goal_opts(goal, opts, keys), do: {goal, opts |> Keyword.validate!(keys) |> Map.new()}

  defp result(res) do
    Map.new(res, fn {k, v} -> {k, Adv.Kit.nil_if_undefined(v)} end)
  end
end
