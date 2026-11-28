// Graph searches (sdk/spec/KIT.md section 3): bfs, dfs, dijkstra, astar, floodFill, regions,
// topoSort. All iterative (the Dart VM's stack is small and can't be enlarged).
//
// The searches are generic over the node type `N` (anything with == and hashCode: Point,
// records, strings, ints) and take a `neighbors(node)` callback. bfs, dijkstra, astar and
// floodFill accept `viz: Viz(ctx, 'map')` to draw frontier/visited/path on a grid view.

import 'dart:collection';

import 'colls.dart';
import 'geom.dart';
import 'grid.dart';
import 'viz.dart';

/// The result of [bfs] / [dijkstra].
class SearchResult<N> {
  /// Node -> distance for every node reached (settled nodes, plus tentative distances of the
  /// open set when the search stopped at a goal).
  final Map<N, int> dist;

  /// Node -> predecessor (the start has none), for [pathTo].
  final Map<N, N> prev;

  /// The goal node found, or null.
  final N? goal;

  /// start..goal (both included), or null when no goal was found.
  final List<N>? path;

  /// Whether a goal was found (use this rather than `goal != null` if `N` is nullable).
  final bool found;

  SearchResult(this.dist, this.prev, this.goal, this.path, this.found);

  /// The distance to the goal, or null.
  int? get goalDist => found ? dist[goal] : null;

  /// The path start..[node], or null if [node] was not reached.
  List<N>? pathTo(N node) => dist.containsKey(node) ? _path(prev, node) : null;

  @override
  String toString() => 'SearchResult(reached: ${dist.length}, goal: $goal, dist: $goalDist)';
}

/// The result of [astar].
typedef AStarResult<N> = ({int cost, List<N> path});

List<N> _path<N>(Map<N, N> prev, N goal) {
  final out = <N>[goal];
  var n = goal;
  while (prev.containsKey(n)) {
    n = prev[n] as N;
    out.add(n);
  }
  return out.reversed.toList();
}

/// Unweighted breadth-first search from [start].
///
/// Stops at the first node for which [isGoal] is true; without it every reachable node is
/// visited. With [viz], one frame is emitted per BFS layer (or per `every` layers).
SearchResult<N> bfs<N>(
  N start,
  Iterable<N> Function(N node) neighbors, {
  bool Function(N node)? isGoal,
  Viz? viz,
}) {
  final v = Viz.on(viz);
  final dist = HashMap<N, int>()..[start] = 0;
  final prev = HashMap<N, N>();
  var layer = <N>[start];
  var d = 0;
  N? goal;
  var found = false;
  if (v != null) {
    v.highlight(layer, 'frontier');
    v.tick('bfs depth 0');
  }
  while (layer.isNotEmpty) {
    final next = <N>[];
    final d1 = d + 1;
    for (final n in layer) {
      if (isGoal != null && isGoal(n)) {
        goal = n;
        found = true;
        break;
      }
      for (final m in neighbors(n)) {
        if (!dist.containsKey(m)) {
          dist[m] = d1;
          prev[m] = n;
          next.add(m);
        }
      }
    }
    if (found) break;
    d = d1;
    if (v != null) {
      v.clear('frontier');
      v.highlight(layer, 'visited');
      v.highlight(next, 'frontier');
      v.tick('bfs depth $d');
    }
    layer = next;
  }
  final path = found ? _path(prev, goal as N) : null;
  v?.finish(path);
  return SearchResult(dist, prev, goal, path, found);
}

/// Depth-first preorder from [start] (neighbors visited in the order given). Iterative.
List<N> dfs<N>(N start, Iterable<N> Function(N node) neighbors) {
  final seen = HashSet<N>();
  final order = <N>[];
  final stack = <N>[start];
  while (stack.isNotEmpty) {
    final n = stack.removeLast();
    if (!seen.add(n)) continue;
    order.add(n);
    final nb = [
      for (final m in neighbors(n))
        if (!seen.contains(m)) m,
    ];
    for (var i = nb.length - 1; i >= 0; i--) {
      stack.add(nb[i]);
    }
  }
  return order;
}

// A min-heap of (priority, seq, node) in parallel arrays; ties pop in insertion order.
class _Queue<N> {
  final List<int> _pri = [];
  final List<int> _seq = [];
  final List<int> _g = [];
  final List<N> _node = [];
  int _next = 0;

  bool get isNotEmpty => _pri.isNotEmpty;

  bool _less(int i, int j) => _pri[i] < _pri[j] || (_pri[i] == _pri[j] && _seq[i] < _seq[j]);

  void _swap(int i, int j) {
    var t = _pri[i];
    _pri[i] = _pri[j];
    _pri[j] = t;
    t = _seq[i];
    _seq[i] = _seq[j];
    _seq[j] = t;
    t = _g[i];
    _g[i] = _g[j];
    _g[j] = t;
    final n = _node[i];
    _node[i] = _node[j];
    _node[j] = n;
  }

  void push(int pri, int g, N node) {
    _pri.add(pri);
    _seq.add(_next++);
    _g.add(g);
    _node.add(node);
    var i = _pri.length - 1;
    while (i > 0) {
      final p = (i - 1) >> 1;
      if (!_less(i, p)) break;
      _swap(i, p);
      i = p;
    }
  }

  /// Pops the top; returns its g (cost so far) and leaves the node in [popped].
  late N popped;

  int pop() {
    final g = _g[0];
    popped = _node[0];
    final last = _pri.length - 1;
    if (last > 0) _swap(0, last);
    _pri.removeLast();
    _seq.removeLast();
    _g.removeLast();
    _node.removeLast();
    final n = _pri.length;
    var i = 0;
    while (true) {
      var c = 2 * i + 1;
      if (c >= n) break;
      if (c + 1 < n && _less(c + 1, c)) c++;
      if (!_less(c, i)) break;
      _swap(i, c);
      i = c;
    }
    return g;
  }
}

SearchResult<N> _bestFirst<N>(
  N start,
  Iterable<(N, int)> Function(N node) neighbors,
  bool Function(N node)? isGoal,
  int Function(N node)? heuristic,
  Viz? v,
) {
  final dist = HashMap<N, int>()..[start] = 0;
  final prev = HashMap<N, N>();
  final q = _Queue<N>()..push(heuristic == null ? 0 : heuristic(start), 0, start);
  N? goal;
  var found = false;
  var pops = 0;
  while (q.isNotEmpty) {
    final g = q.pop();
    final n = q.popped;
    if (g > dist[n]!) continue;
    if (v != null) {
      pops++;
      v.highlight([n], 'visited');
      v.tick(() => 'pop $pops');
    }
    if (isGoal != null && isGoal(n)) {
      goal = n;
      found = true;
      break;
    }
    for (final (m, w) in neighbors(n)) {
      final nd = g + w;
      final od = dist[m];
      if (od == null || nd < od) {
        dist[m] = nd;
        prev[m] = n;
        q.push(heuristic == null ? nd : nd + heuristic(m), nd, m);
        if (v != null) v.highlight([m], 'frontier');
      }
    }
  }
  final path = found ? _path(prev, goal as N) : null;
  v?.finish(path);
  return SearchResult(dist, prev, goal, path, found);
}

/// Dijkstra from [start]; [neighbors] yields `(node, cost)` records with cost >= 0.
///
/// Stops at the first settled node for which [isGoal] is true (else settles everything
/// reachable). With [viz], popped nodes are drawn `visited` and queued ones `frontier`, one frame
/// per `every` pops (`Viz(ctx, 'map', every: 100)`).
SearchResult<N> dijkstra<N>(
  N start,
  Iterable<(N, int)> Function(N node) neighbors, {
  bool Function(N node)? isGoal,
  Viz? viz,
}) => _bestFirst(start, neighbors, isGoal, null, Viz.on(viz));

/// A* search from [start] to the first node satisfying [isGoal]; [heuristic] must be admissible
/// (never overestimate). Returns `(cost:, path:)`, or null if no goal is reachable.
AStarResult<N>? astar<N>(
  N start,
  Iterable<(N, int)> Function(N node) neighbors,
  int Function(N node) heuristic,
  bool Function(N node) isGoal, {
  Viz? viz,
}) {
  final r = _bestFirst(start, neighbors, isGoal, heuristic, Viz.on(viz));
  if (!r.found) return null;
  return (cost: r.dist[r.goal]!, path: r.path!);
}

/// The 4-connected cells reachable from [start] through cells for which `same(startValue, v)`
/// holds (default: equal to the start cell), in BFS order. Empty if [start] is outside.
List<Point> floodFill<T>(Grid<T> grid, Point start, {bool Function(T a, T b)? same, Viz? viz}) {
  final v = Viz.on(viz);
  if (!grid.contains(start)) return [];
  final cells = grid.cells;
  final w = grid.width, h = grid.height;
  final sv = cells[start.y][start.x];
  final seen = List.generate(h, (_) => List.filled(w, false));
  seen[start.y][start.x] = true;
  final out = <Point>[start];
  var i = 0;
  var layerStart = 0;
  while (i < out.length) {
    final layerEnd = out.length;
    while (i < layerEnd) {
      final p = out[i++];
      for (final q in grid.neighbors4(p.x, p.y)) {
        if (seen[q.y][q.x]) continue;
        final c = cells[q.y][q.x];
        if (same == null ? c == sv : same(sv, c)) {
          seen[q.y][q.x] = true;
          out.add(q);
        }
      }
    }
    if (v != null) {
      v.clear('frontier');
      v.highlight(out.sublist(layerStart, layerEnd), 'visited');
      v.highlight(out.sublist(layerEnd), 'frontier');
      v.tick(() => 'fill ${out.length}');
    }
    layerStart = layerEnd;
  }
  v?.finish(null);
  return out;
}

/// All 4-connected groups of equal cells, ordered by their first cell (row-major).
List<List<Point>> regions<T>(Grid<T> grid) {
  final w = grid.width, h = grid.height;
  final cells = grid.cells;
  final seen = List.generate(h, (_) => List.filled(w, false));
  final out = <List<Point>>[];
  for (var y0 = 0; y0 < h; y0++) {
    for (var x0 = 0; x0 < w; x0++) {
      if (seen[y0][x0]) continue;
      final val = cells[y0][x0];
      seen[y0][x0] = true;
      final reg = [Point(x0, y0)];
      for (var i = 0; i < reg.length; i++) {
        final p = reg[i];
        for (final q in grid.neighbors4(p.x, p.y)) {
          if (!seen[q.y][q.x] && cells[q.y][q.x] == val) {
            seen[q.y][q.x] = true;
            reg.add(q);
          }
        }
      }
      out.add(reg);
    }
  }
  return out;
}

/// Kahn's algorithm: an edge `(a, b)` puts `a` before `b`; ties go to the smallest node
/// ([compare], natural order by default). Nodes that appear only in [edges] are included.
/// Returns null if there is a cycle.
List<N>? topoSort<N>(Iterable<N> nodes, Iterable<(N, N)> edges, {int Function(N a, N b)? compare}) {
  final indeg = <N, int>{for (final n in nodes) n: 0};
  final adj = HashMap<N, List<N>>();
  for (final (a, b) in edges) {
    indeg.putIfAbsent(a, () => 0);
    indeg[b] = (indeg[b] ?? 0) + 1;
    (adj[a] ??= []).add(b);
  }
  final ready = Heap<N>(compare);
  indeg.forEach((n, d) {
    if (d == 0) ready.push(n);
  });
  final out = <N>[];
  while (ready.isNotEmpty) {
    final n = ready.pop();
    out.add(n);
    for (final m in adj[n] ?? const []) {
      final d = indeg[m]! - 1;
      indeg[m] = d;
      if (d == 0) ready.push(m);
    }
  }
  return out.length == indeg.length ? out : null;
}
