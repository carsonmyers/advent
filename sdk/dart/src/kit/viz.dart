// Search instrumentation (sdk/spec/KIT.md section 4): Viz draws `frontier` / `visited` / `path`
// highlights on a grid view.

import '../ctx.dart';
import '../views.dart';
import 'geom.dart';

/// The grid position of a search node, or null to skip drawing it: a [Point], an `(x, y)` int
/// record, or a record whose first field is a [Point] (e.g. `(point, dir)` states).
Point? vizPos(Object? node) => switch (node) {
  Point() => node,
  (int x, int y) => Point(x, y),
  (Point p, _) => p,
  (Point p, _, _) => p,
  (Point p, _, _, _) => p,
  _ => null,
};

/// Where a search draws itself: grid view [viewId] (usually from `grid.show(ctx, id)`) plus how
/// often to emit a frame (every [every] BFS layers or priority-queue pops).
///
/// Pass `viz: Viz(ctx, 'map', every: 50)` to [bfs], [dijkstra], [astar] and [floodFill]. Below
/// verbosity 2, or if there is no grid view [viewId], it is disabled and the search pays one null
/// check per step. [pos] maps a node to its cell (default [vizPos]).
class Viz {
  final Ctx ctx;
  final GridView? view;
  final int every;
  final Point? Function(Object? node) pos;
  int ticks = 0;

  Viz._(this.ctx, this.view, this.every, this.pos);

  factory Viz(Ctx ctx, String viewId, {int every = 1, Point? Function(Object? node)? pos}) {
    GridView? view;
    if (ctx.viz) {
      final v = ctx.findView(viewId);
      if (v is GridView) {
        view = v;
      } else {
        ctx.warn("viz: no grid view '$viewId'; call grid.show(ctx, '$viewId') first");
      }
    }
    return Viz._(ctx, view, every < 1 ? 1 : every, pos ?? vizPos);
  }

  bool get enabled => view != null;

  /// [viz] if it is enabled, else null (what the searches check once per step).
  static Viz? on(Viz? viz) => viz != null && viz.view != null ? viz : null;

  /// Highlights the cells of [nodes] with [style].
  void highlight(Iterable<Object?> nodes, String style) {
    final pts = <Point>[];
    for (final n in nodes) {
      final p = pos(n);
      if (p != null) pts.add(p);
    }
    if (pts.isNotEmpty) view!.highlight(pts, style);
  }

  void clear(String style) => view!.clearHighlight(style);

  /// Counts a step and emits a frame every [every] steps. [label] may be a `String Function()`.
  void tick(Object label) {
    ticks++;
    if (ticks % every == 0) ctx.frame(label);
  }

  /// The final frame: clears the frontier and marks [path] (if any).
  void finish(List<Object?>? path) {
    clear('frontier');
    if (path != null && path.isNotEmpty) {
      highlight(path, 'path');
      ctx.frame('path');
    } else {
      ctx.frame('done');
    }
  }
}
