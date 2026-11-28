// Grid<T> (sdk/spec/KIT.md section 2) with self-visualization (section 4).

import '../ctx.dart';
import '../input.dart' show lines;
import '../views.dart';
import 'geom.dart';

/// A rectangular grid of cells, stored row-major as `cells[y][x]`.
///
/// Coordinates come as `(x, y)` ints or as a [Point] (the `...At` variants and `[]`):
/// `get(x, y)` / `getAt(p)` give null outside, `g[p]` throws outside, `set(x, y, v)` /
/// `setAt(p, v)` / `g[p] = v` throw outside.
///
/// After `g.show(ctx, 'map')` every `set`/`fill` also patches the view (emitted at verbosity
/// >= 2; this SDK is T2 lite, so verbosity 2 streams patches like 3). Writing to [cells] directly
/// bypasses that.
class Grid<T> {
  /// The rows (each of length [width]). Not copied by the constructor.
  final List<List<T>> cells;
  final int width;
  final int height;
  GridView? _view;

  /// Wraps [cells] (equal-length rows; not copied).
  Grid(this.cells) : height = cells.length, width = cells.isEmpty ? 0 : cells[0].length;

  /// A [width] x [height] grid filled with [fill] (KIT.md `new`).
  Grid.filled(int width, int height, T fill)
    : this([for (var y = 0; y < height; y++) List<T>.filled(width, fill)]);

  /// A grid whose cell (x, y) is `f(x, y)`.
  Grid.generate(int width, int height, T Function(int x, int y) f)
    : this([
        for (var y = 0; y < height; y++) [for (var x = 0; x < width; x++) f(x, y)],
      ]);

  /// A char grid from `lines(text)`; short rows are padded with `' '`.
  static Grid<String> parse(String text) => parseWith(text, (c) => c);

  /// Like [parse], mapping each char (padding included) through [f].
  static Grid<U> parseWith<U>(String text, U Function(String c) f, {String pad = ' '}) {
    final ls = lines(text);
    var w = 0;
    for (final l in ls) {
      if (l.length > w) w = l.length;
    }
    final fp = f(pad);
    return Grid([
      for (final l in ls) [for (var x = 0; x < w; x++) x < l.length ? f(l[x]) : fp],
    ]);
  }

  /// From rows of any length; short rows are padded with [pad].
  static Grid<U> fromRows<U>(Iterable<Iterable<U>> rows, U pad) {
    final cells = [for (final r in rows) r.toList()];
    var w = 0;
    for (final r in cells) {
      if (r.length > w) w = r.length;
    }
    for (final r in cells) {
      while (r.length < w) {
        r.add(pad);
      }
    }
    return Grid(cells);
  }

  /// A copy (not linked to any view).
  Grid<T> copy() => Grid([for (final r in cells) List<T>.of(r)]);

  // -- access

  bool inBounds(int x, int y) => x >= 0 && y >= 0 && x < width && y < height;
  bool contains(Point p) => inBounds(p.x, p.y);

  /// The cell at (x, y), or null outside the grid.
  T? get(int x, int y) => inBounds(x, y) ? cells[y][x] : null;
  T? getAt(Point p) => get(p.x, p.y);

  /// The cell with both coordinates taken modulo the size (negatives wrap).
  T getWrap(int x, int y) => cells[y % height][x % width];

  /// The cell at [p]; throws [RangeError] outside the grid.
  T operator [](Point p) {
    _check(p.x, p.y);
    return cells[p.y][p.x];
  }

  void operator []=(Point p, T v) => set(p.x, p.y, v);

  /// Sets (x, y) to [v] (and patches the shown view). Throws [RangeError] outside the grid.
  void set(int x, int y, T v) {
    _check(x, y);
    cells[y][x] = v;
    _view?.set(x, y, v);
  }

  void setAt(Point p, T v) => set(p.x, p.y, v);

  void _check(int x, int y) {
    if (!inBounds(x, y)) {
      throw RangeError('($x, $y) is outside the ${width}x$height grid');
    }
  }

  /// Sets every cell to [v].
  void fill(T v) {
    for (final r in cells) {
      r.fillRange(0, r.length, v);
    }
    _view?.fill(v);
  }

  // -- queries

  /// The first (x, y) holding [v] in row-major order, or null.
  Point? find(T v) {
    for (var y = 0; y < height; y++) {
      final x = cells[y].indexOf(v);
      if (x >= 0) return Point(x, y);
    }
    return null;
  }

  /// Every (x, y) holding [v], row-major.
  List<Point> findAll(T v) => [
    for (var y = 0; y < height; y++)
      for (var x = 0; x < width; x++)
        if (cells[y][x] == v) Point(x, y),
  ];

  /// The number of cells equal to [v].
  int count(T v) {
    var n = 0;
    for (final r in cells) {
      for (final c in r) {
        if (c == v) n++;
      }
    }
    return n;
  }

  /// The number of cells for which [f] is true.
  int countWhere(bool Function(T v) f) {
    var n = 0;
    for (final r in cells) {
      for (final c in r) {
        if (f(c)) n++;
      }
    }
    return n;
  }

  /// In-bounds neighbors in the order N, E, S, W.
  List<Point> neighbors4(int x, int y) => [
    if (y > 0) Point(x, y - 1),
    if (x + 1 < width) Point(x + 1, y),
    if (y + 1 < height) Point(x, y + 1),
    if (x > 0) Point(x - 1, y),
  ];

  List<Point> neighbors4At(Point p) => neighbors4(p.x, p.y);

  /// In-bounds neighbors in the order N, NE, E, SE, S, SW, W, NW.
  List<Point> neighbors8(int x, int y) => [
    for (final d in dirs8)
      if (inBounds(x + d.x, y + d.y)) Point(x + d.x, y + d.y),
  ];

  List<Point> neighbors8At(Point p) => neighbors8(p.x, p.y);

  /// Every (x, y), row-major.
  List<Point> positions() => [
    for (var y = 0; y < height; y++)
      for (var x = 0; x < width; x++) Point(x, y),
  ];

  /// `(point, value)` for every cell, row-major.
  Iterable<(Point, T)> get entries sync* {
    for (var y = 0; y < height; y++) {
      final r = cells[y];
      for (var x = 0; x < width; x++) {
        yield (Point(x, y), r[x]);
      }
    }
  }

  /// Copies of the rows.
  List<List<T>> rows() => [for (final r in cells) List<T>.of(r)];

  /// The columns, left to right.
  List<List<T>> cols() => [for (var x = 0; x < width; x++) col(x)];

  List<T> row(int y) => List<T>.of(cells[y]);
  List<T> col(int x) => [for (final r in cells) r[x]];

  // -- transforms (new grids)

  Grid<T> transpose() => Grid(cols());

  Grid<T> rotateCw() => Grid([
    for (var x = 0; x < width; x++) [for (var y = height - 1; y >= 0; y--) cells[y][x]],
  ]);

  Grid<T> rotateCcw() => Grid([
    for (var x = width - 1; x >= 0; x--) [for (var y = 0; y < height; y++) cells[y][x]],
  ]);

  /// Mirrored left to right.
  Grid<T> flipH() => Grid([for (final r in cells) r.reversed.toList()]);

  /// Mirrored top to bottom.
  Grid<T> flipV() => Grid([for (final r in cells.reversed) List<T>.of(r)]);

  Grid<U> map<U>(U Function(T v) f) => Grid([
    for (final r in cells) [for (final c in r) f(c)],
  ]);

  // -- display

  /// Rows joined with `\n`, each row's cells concatenated as strings. Also a cheap hashable key
  /// for a grid state (`findCycle`, sets of states).
  @override
  String toString() => cells.map((r) => r.join()).join('\n');

  // -- instrumentation

  /// Declares a `grid` view [id] showing this grid and links it, so later [set]/[fill] patch it.
  /// Below verbosity 2 this does nothing (the handle is disabled). Returns the view handle
  /// (`highlight`, `marker`, ...).
  GridView show(Ctx ctx, String id, {Object? title, Map<Object?, Object?>? palette}) {
    final v = ctx.grid(id, cells, title: title);
    if (v.enabled) {
      _view = v;
      if (palette != null) v.palette(palette);
    }
    return v;
  }

  /// The linked view handle, or null.
  GridView? get view => _view;

  /// Stops patching the shown view.
  void unlink() => _view = null;
}
