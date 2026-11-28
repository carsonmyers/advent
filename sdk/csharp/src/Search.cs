using System;
using System.Collections.Generic;
using System.Numerics;

namespace Adv;

// Graph searches (sdk/spec/KIT.md section 3): Bfs, Dfs, Dijkstra, AStar, FloodFill, Regions,
// TopoSort. Generic over the node type (any type with value equality: Point, tuples, records,
// strings, ...), with a neighbors callback. Bfs, Dijkstra, AStar and FloodFill take an optional
// `viz: new Viz(ctx, "map")` (KIT.md section 4).

/// <summary>
/// The result of <see cref="Kit.Bfs{T}(T, Func{T, IEnumerable{T}}, Func{T, bool}?, Viz?)"/> and
/// <c>Kit.Dijkstra</c>.
/// </summary>
public sealed class SearchResult<T, TDist> where T : notnull where TDist : struct, INumber<TDist>
{
    /// <summary>The start node.</summary>
    public T Start { get; }

    /// <summary>Node → distance for every node reached (when the search stopped at a goal, nodes still queued have tentative distances).</summary>
    public Dictionary<T, TDist> Dist { get; }

    /// <summary>Node → predecessor for every reached node except the start.</summary>
    public Dictionary<T, T> Prev { get; }

    /// <summary>True when a goal was reached.</summary>
    public bool Found { get; }

    /// <summary>The goal reached (<c>default</c> when <see cref="Found"/> is false).</summary>
    public T Goal { get; }

    /// <summary>The path start..goal (both included), or null.</summary>
    public List<T>? Path { get; }

    internal SearchResult(T start, Dictionary<T, TDist> dist, Dictionary<T, T> prev, bool found, T goal)
    {
        Start = start;
        Dist = dist;
        Prev = prev;
        Found = found;
        Goal = goal;
        Path = found ? PathTo(goal) : null;
    }

    /// <summary>The distance to the goal, or null.</summary>
    public TDist? GoalDist => Found ? Dist[Goal] : null;

    /// <summary>The distance to <paramref name="node"/>, or <paramref name="fallback"/> if it was not reached.</summary>
    public TDist DistTo(T node, TDist fallback = default!) => Dist.TryGetValue(node, out var d) ? d : fallback;

    /// <summary>The path start..<paramref name="node"/>, or null if <paramref name="node"/> was not reached.</summary>
    public List<T>? PathTo(T node)
    {
        if (!Dist.ContainsKey(node)) return null;
        var path = new List<T> { node };
        var eq = EqualityComparer<T>.Default;
        while (!eq.Equals(node, Start) && Prev.TryGetValue(node, out var p))
        {
            path.Add(p);
            node = p;
        }
        path.Reverse();
        return path;
    }

    public override string ToString() => $"SearchResult(reached={Dist.Count}, found={Found}, goal={(Found ? Goal.ToString() : "-")}, dist={(Found ? Dist[Goal].ToString() : "-")})";
}

/// <summary>The result of <c>Kit.AStar</c>: the cost and path start..goal.</summary>
public sealed record AStarResult<T, TCost>(TCost Cost, List<T> Path);

public static partial class Kit
{
    // ------------------------------------------------------------------ bfs / dfs

    /// <summary>
    /// Unweighted breadth-first search from <paramref name="start"/>. <paramref name="isGoal"/>
    /// stops the search at the first goal; without it every reachable node is visited. With
    /// <paramref name="viz"/>, one frame per BFS layer.
    /// </summary>
    public static SearchResult<T, long> Bfs<T>(T start, Func<T, IEnumerable<T>> neighbors, Func<T, bool>? isGoal = null, Viz? viz = null)
        where T : notnull
    {
        var v = Viz.Active(viz);
        var dist = new Dictionary<T, long> { [start] = 0 };
        var prev = new Dictionary<T, T>();
        var layer = new List<T> { start };
        long d = 0;
        bool found = false;
        T goal = default!;
        if (v is not null)
        {
            v.Highlight(layer, Style.Frontier);
            v.Tick(() => "bfs depth 0");
        }
        while (layer.Count > 0)
        {
            var next = new List<T>();
            long d1 = d + 1;
            foreach (var n in layer)
            {
                if (isGoal is not null && isGoal(n))
                {
                    goal = n;
                    found = true;
                    break;
                }
                foreach (var m in neighbors(n))
                {
                    if (dist.TryAdd(m, d1))
                    {
                        prev[m] = n;
                        next.Add(m);
                    }
                }
            }
            if (found) break;
            d = d1;
            if (v is not null)
            {
                v.Clear(Style.Frontier);
                v.Highlight(layer, Style.Visited);
                v.Highlight(next, Style.Frontier);
                long dd = d;
                v.Tick(() => $"bfs depth {dd}");
            }
            layer = next;
        }
        var r = new SearchResult<T, long>(start, dist, prev, found, goal);
        v?.Finish(r.Path);
        return r;
    }

    /// <summary>Breadth-first search from <paramref name="start"/> to the node <paramref name="goal"/>.</summary>
    public static SearchResult<T, long> Bfs<T>(T start, Func<T, IEnumerable<T>> neighbors, T goal, Viz? viz = null) where T : notnull
    {
        var eq = EqualityComparer<T>.Default;
        return Bfs(start, neighbors, n => eq.Equals(n, goal), viz);
    }

    /// <summary>Depth-first preorder from <paramref name="start"/>, neighbors visited in the order given (iterative).</summary>
    public static List<T> Dfs<T>(T start, Func<T, IEnumerable<T>> neighbors) where T : notnull
    {
        var seen = new HashSet<T>();
        var order = new List<T>();
        var stack = new Stack<T>();
        stack.Push(start);
        var nb = new List<T>();
        while (stack.Count > 0)
        {
            var n = stack.Pop();
            if (!seen.Add(n)) continue;
            order.Add(n);
            nb.Clear();
            foreach (var m in neighbors(n))
                if (!seen.Contains(m)) nb.Add(m);
            for (int i = nb.Count - 1; i >= 0; i--) stack.Push(nb[i]);
        }
        return order;
    }

    // ------------------------------------------------------------------ dijkstra / astar

    private sealed class FirstThenSeq<TCost> : IComparer<(TCost, long)> where TCost : struct, INumber<TCost>
    {
        public static readonly FirstThenSeq<TCost> Instance = new();

        public int Compare((TCost, long) a, (TCost, long) b)
        {
            int c = a.Item1.CompareTo(b.Item1);
            return c != 0 ? c : a.Item2.CompareTo(b.Item2);
        }
    }

    private static SearchResult<T, TCost> BestFirst<T, TCost>(T start, Func<T, IEnumerable<(T, TCost)>> neighbors,
        Func<T, bool>? isGoal, Func<T, TCost>? heuristic, Viz? v)
        where T : notnull where TCost : struct, INumber<TCost>
    {
        var dist = new Dictionary<T, TCost> { [start] = TCost.Zero };
        var prev = new Dictionary<T, T>();
        var heap = new PriorityQueue<(T Node, TCost G), (TCost, long)>(FirstThenSeq<TCost>.Instance);
        long seq = 0, pops = 0;
        heap.Enqueue((start, TCost.Zero), (heuristic is null ? TCost.Zero : heuristic(start), seq++));
        bool found = false;
        T goal = default!;
        while (heap.TryDequeue(out var item, out _))
        {
            var (n, g) = item;
            if (g > dist[n]) continue;
            if (v is not null)
            {
                pops++;
                long pp = pops;
                v.HighlightOne(n, Style.Visited);
                v.Tick(() => $"pop {pp}");
            }
            if (isGoal is not null && isGoal(n))
            {
                goal = n;
                found = true;
                break;
            }
            foreach (var (m, w) in neighbors(n))
            {
                var nd = g + w;
                if (!dist.TryGetValue(m, out var od) || nd < od)
                {
                    dist[m] = nd;
                    prev[m] = n;
                    heap.Enqueue((m, nd), (heuristic is null ? nd : nd + heuristic(m), seq++));
                    v?.HighlightOne(m, Style.Frontier);
                }
            }
        }
        var r = new SearchResult<T, TCost>(start, dist, prev, found, goal);
        v?.Finish(r.Path);
        return r;
    }

    /// <summary>
    /// Dijkstra from <paramref name="start"/>; <paramref name="neighbors"/> yields <c>(node, cost)</c>
    /// with cost ≥ 0 (any numeric type: <c>int</c>, <c>long</c>, <c>double</c>, ...). With
    /// <paramref name="viz"/>, popped nodes are drawn <c>visited</c> and queued ones <c>frontier</c>,
    /// one frame per <c>every</c> pops.
    /// </summary>
    public static SearchResult<T, TCost> Dijkstra<T, TCost>(T start, Func<T, IEnumerable<(T, TCost)>> neighbors,
        Func<T, bool>? isGoal = null, Viz? viz = null)
        where T : notnull where TCost : struct, INumber<TCost> =>
        BestFirst(start, neighbors, isGoal, null, Viz.Active(viz));

    /// <summary>Dijkstra from <paramref name="start"/> to the node <paramref name="goal"/>.</summary>
    public static SearchResult<T, TCost> Dijkstra<T, TCost>(T start, Func<T, IEnumerable<(T, TCost)>> neighbors, T goal, Viz? viz = null)
        where T : notnull where TCost : struct, INumber<TCost>
    {
        var eq = EqualityComparer<T>.Default;
        return BestFirst(start, neighbors, n => eq.Equals(n, goal), null, Viz.Active(viz));
    }

    /// <summary>A* search; <paramref name="heuristic"/> must be admissible. Returns the cost and path, or null.</summary>
    public static AStarResult<T, TCost>? AStar<T, TCost>(T start, Func<T, IEnumerable<(T, TCost)>> neighbors,
        Func<T, TCost> heuristic, Func<T, bool> isGoal, Viz? viz = null)
        where T : notnull where TCost : struct, INumber<TCost>
    {
        var r = BestFirst(start, neighbors, isGoal, heuristic, Viz.Active(viz));
        return r.Found ? new AStarResult<T, TCost>(r.Dist[r.Goal], r.Path!) : null;
    }

    /// <summary>A* search to the node <paramref name="goal"/>.</summary>
    public static AStarResult<T, TCost>? AStar<T, TCost>(T start, Func<T, IEnumerable<(T, TCost)>> neighbors,
        Func<T, TCost> heuristic, T goal, Viz? viz = null)
        where T : notnull where TCost : struct, INumber<TCost>
    {
        var eq = EqualityComparer<T>.Default;
        return AStar(start, neighbors, heuristic, n => eq.Equals(n, goal), viz);
    }

    // ------------------------------------------------------------------ grids

    /// <summary>
    /// The 4-connected cells reachable from <paramref name="start"/> through cells with
    /// <c>same(startValue, value)</c> (default: equal to the start cell), in BFS order. Empty when
    /// <paramref name="start"/> is outside the grid.
    /// </summary>
    public static List<Point> FloodFill<T>(Grid<T> grid, Point start, Func<T, T, bool>? same = null, Viz? viz = null)
    {
        var v = Viz.Active(viz);
        var outp = new List<Point>();
        if (!grid.InBounds(start)) return outp;
        int w = grid.Width, h = grid.Height;
        var cells = grid.Cells;
        T sv = cells[start.Y * w + start.X];
        var eq = EqualityComparer<T>.Default;
        var seen = new bool[w * h];
        seen[start.Y * w + start.X] = true;
        outp.Add(start);
        int i = 0, layerStart = 0;
        while (i < outp.Count)
        {
            int layerEnd = outp.Count;
            while (i < layerEnd)
            {
                var p = outp[i++];
                foreach (var d in Dirs4)
                {
                    int nx = p.X + d.X, ny = p.Y + d.Y;
                    if ((uint)nx >= (uint)w || (uint)ny >= (uint)h) continue;
                    int k = ny * w + nx;
                    if (seen[k]) continue;
                    var c = cells[k];
                    if (same is null ? eq.Equals(sv, c) : same(sv, c))
                    {
                        seen[k] = true;
                        outp.Add(new Point(nx, ny));
                    }
                }
            }
            if (v is not null)
            {
                v.Clear(Style.Frontier);
                v.Highlight(outp.GetRange(layerStart, layerEnd - layerStart), Style.Visited);
                v.Highlight(outp.GetRange(layerEnd, outp.Count - layerEnd), Style.Frontier);
                int n = outp.Count;
                v.Tick(() => $"fill {n}");
            }
            layerStart = layerEnd;
        }
        v?.Finish<Point>(null);
        return outp;
    }

    /// <summary>All 4-connected groups of equal cells, ordered by their first cell (row-major); each in BFS order.</summary>
    public static List<List<Point>> Regions<T>(Grid<T> grid)
    {
        int w = grid.Width, h = grid.Height;
        var cells = grid.Cells;
        var eq = EqualityComparer<T>.Default;
        var seen = new bool[w * h];
        var outp = new List<List<Point>>();
        for (int k0 = 0; k0 < cells.Length; k0++)
        {
            if (seen[k0]) continue;
            seen[k0] = true;
            T val = cells[k0];
            var reg = new List<Point> { new(k0 % w, k0 / w) };
            for (int i = 0; i < reg.Count; i++)
            {
                var p = reg[i];
                foreach (var d in Dirs4)
                {
                    int nx = p.X + d.X, ny = p.Y + d.Y;
                    if ((uint)nx >= (uint)w || (uint)ny >= (uint)h) continue;
                    int k = ny * w + nx;
                    if (!seen[k] && eq.Equals(cells[k], val))
                    {
                        seen[k] = true;
                        reg.Add(new Point(nx, ny));
                    }
                }
            }
            outp.Add(reg);
        }
        return outp;
    }

    // ------------------------------------------------------------------ topo sort

    /// <summary>
    /// Kahn's algorithm: an edge <c>(a, b)</c> puts <c>a</c> before <c>b</c>; ties go to the smallest
    /// node (ordinal for strings). Nodes that appear only in <paramref name="edges"/> are included.
    /// Null if there is a cycle.
    /// </summary>
    public static List<T>? TopoSort<T>(IEnumerable<T> nodes, IEnumerable<(T From, T To)> edges) where T : notnull
    {
        var indeg = new Dictionary<T, int>();
        var adj = new Dictionary<T, List<T>>();
        foreach (var n in nodes) indeg.TryAdd(n, 0);
        foreach (var (a, b) in edges)
        {
            indeg.TryAdd(a, 0);
            indeg[b] = indeg.GetValueOrDefault(b) + 1;
            if (!adj.TryGetValue(a, out var l)) adj[a] = l = [];
            l.Add(b);
        }
        var ready = new PriorityQueue<T, T>(NaturalOrder<T>.Comparer);
        foreach (var (n, d) in indeg)
            if (d == 0) ready.Enqueue(n, n);
        var outp = new List<T>(indeg.Count);
        while (ready.TryDequeue(out var n, out _))
        {
            outp.Add(n);
            if (!adj.TryGetValue(n, out var l)) continue;
            foreach (var m in l)
                if (--indeg[m] == 0) ready.Enqueue(m, m);
        }
        return outp.Count == indeg.Count ? outp : null;
    }
}
