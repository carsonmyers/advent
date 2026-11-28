// Geometry (sdk/spec/KIT.md section 2): Point, Dir, manhattan.

import 'dart:math' as math;

/// An `(x, y)` point: x = column, y = row (growing downward).
///
/// Immutable and hashable (use it as a map key or in sets). `+`, `-`, unary `-` and `* k` are
/// vector arithmetic; ordering ([compareTo], `<`, ...) is **row-major** (by `y`, then `x`).
/// [toJson] gives `[x, y]`, so points can be passed to `ctx.value` and view methods as they are.
///
/// The name clashes with `dart:math`'s `Point`: import that library as
/// `import 'dart:math' hide Point;` (or with a prefix) if you use both.
final class Point implements Comparable<Point> {
  final int x;
  final int y;

  const Point(this.x, this.y);

  /// `(0, 0)`.
  static const origin = Point(0, 0);

  /// From a [Point], an `(x, y)` record, an `[x, y]` list or a `dart:math` `Point`.
  factory Point.of(Object? p) => switch (p) {
    Point() => p,
    (int x, int y) => Point(x, y),
    [int x, int y] => Point(x, y),
    math.Point(:final num x, :final num y) => Point(x.toInt(), y.toInt()),
    _ => throw ArgumentError.value(p, 'point', 'expected Point, (x, y) or [x, y]'),
  };

  Point operator +(Point o) => Point(x + o.x, y + o.y);
  Point operator -(Point o) => Point(x - o.x, y - o.y);
  Point operator *(int k) => Point(x * k, y * k);
  Point operator -() => Point(-x, -y);

  bool operator <(Point o) => y < o.y || (y == o.y && x < o.x);
  bool operator <=(Point o) => y < o.y || (y == o.y && x <= o.x);
  bool operator >(Point o) => o < this;
  bool operator >=(Point o) => o <= this;

  @override
  int compareTo(Point o) => y != o.y ? y.compareTo(o.y) : x.compareTo(o.x);

  /// `|x - o.x| + |y - o.y|` (distance from the origin by default).
  int manhattan([Point o = origin]) => (x - o.x).abs() + (y - o.y).abs();

  /// N, E, S, W.
  List<Point> neighbors4() => [Point(x, y - 1), Point(x + 1, y), Point(x, y + 1), Point(x - 1, y)];

  /// N, NE, E, SE, S, SW, W, NW.
  List<Point> neighbors8() => [for (final d in dirs8) Point(x + d.x, y + d.y)];

  /// Moves [n] steps in direction [d].
  Point step(Dir d, [int n = 1]) => Point(x + d.dx * n, y + d.dy * n);

  /// This point as an `(x, y)` record.
  (int, int) get record => (x, y);

  @override
  bool operator ==(Object o) => o is Point && o.x == x && o.y == y;

  @override
  int get hashCode => (x * 1000003) ^ y;

  List<int> toJson() => [x, y];

  @override
  String toString() => '($x, $y)';
}

/// The eight neighbor deltas, N NE E SE S SW W NW.
const dirs8 = [
  Point(0, -1),
  Point(1, -1),
  Point(1, 0),
  Point(1, 1),
  Point(0, 1),
  Point(-1, 1),
  Point(-1, 0),
  Point(-1, -1),
];

/// `|a.x - b.x| + |a.y - b.y|`.
int manhattan(Point a, Point b) => (a.x - b.x).abs() + (a.y - b.y).abs();

/// One of `n e s w`, in clockwise order (so `Dir.values[(d.index + 1) % 4]` turns right).
enum Dir {
  n(0, -1),
  e(1, 0),
  s(0, 1),
  w(-1, 0);

  final int dx;
  final int dy;
  const Dir(this.dx, this.dy);

  /// N=(0,-1), E=(1,0), S=(0,1), W=(-1,0).
  Point delta() => Point(dx, dy);

  Dir turnLeft() => values[(index + 3) & 3];
  Dir turnRight() => values[(index + 1) & 3];
  Dir reverse() => values[(index + 2) & 3];

  /// Accepts `^>v<`, `URDL` and `NESW` (letters case-insensitive). Throws [ArgumentError]
  /// otherwise.
  static Dir fromChar(String c) =>
      tryFromChar(c) ?? (throw ArgumentError.value(c, 'c', 'not a direction'));

  /// Like [fromChar], but null for an invalid char.
  static Dir? tryFromChar(String c) => switch (c) {
    '^' || 'U' || 'u' || 'N' || 'n' => Dir.n,
    '>' || 'R' || 'r' || 'E' || 'e' => Dir.e,
    'v' || 'D' || 'd' || 'S' || 's' => Dir.s,
    '<' || 'L' || 'l' || 'W' || 'w' => Dir.w,
    _ => null,
  };

  /// `N`, `E`, `S` or `W`.
  String toChar() => 'NESW'[index];

  /// `^`, `>`, `v` or `<`.
  String arrow() => '^>v<'[index];
}
