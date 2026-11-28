// Kit conformance runner: executes every case in `$ADV_SPEC_DIR/*.json` (default
// `sdk/spec/kit`, found relative to this script) against the kit and prints PASS/FAIL per case
// plus a summary. A port of sdk/python/conformance.py (adapters: sdk/spec/GUIDE.md).
//
// Run from the repo root: `dart sdk/dart/conformance.dart` (what `cargo xtask sdk-test dart`
// does). `-q` prints failures only. Exits 1 on any failure, including an unknown adapter.

import 'dart:convert';
import 'dart:io';

import 'adv.dart';

class UnknownAdapter implements Exception {
  final String fn;
  UnknownAdapter(this.fn);
  @override
  String toString() => "unknown adapter '$fn'";
}

/// Converts kit results (Points, Intervals, records, iterables) to JSON-shaped values.
Object? toJson(Object? v) => switch (v) {
  null || bool() || num() || String() => v,
  Point(:final x, :final y) => [x, y],
  Interval(:final lo, :final hi) => [lo, hi],
  Map() => {for (final e in v.entries) '${e.key}': toJson(e.value)},
  Iterable() => [for (final x in v) toJson(x)],
  (Object? a, Object? b) => [toJson(a), toJson(b)],
  (Object? a, Object? b, Object? c) => [toJson(a), toJson(b), toJson(c)],
  _ => throw ArgumentError('cannot convert ${v.runtimeType} to JSON'),
};

/// Deep equality: numbers numerically (doubles within 1e-9 abs/rel), key order ignored.
bool same(Object? a, Object? b) {
  if (a is bool || b is bool) return a == b;
  if (a is num && b is num) {
    if (a is int && b is int) return a == b;
    if (a.isNaN || b.isNaN) return false;
    final d = (a - b).abs();
    final m = a.abs() > b.abs() ? a.abs() : b.abs();
    return d <= 1e-9 || d <= 1e-9 * m;
  }
  if (a is List && b is List) {
    if (a.length != b.length) return false;
    for (var i = 0; i < a.length; i++) {
      if (!same(a[i], b[i])) return false;
    }
    return true;
  }
  if (a is Map && b is Map) {
    if (a.length != b.length) return false;
    for (final k in a.keys) {
      if (!b.containsKey(k) || !same(a[k], b[k])) return false;
    }
    return true;
  }
  return a.runtimeType == b.runtimeType && a == b;
}

Point pt(Object? v) => Point.of([for (final x in v as List) (x as num).toInt()]);

List<Point> pts(Object? v) => [for (final p in v as List) pt(p)];

Interval iv(Object? v) {
  final l = v as List;
  return Interval(l[0] as int, l[1] as int);
}

Map<String, List<String>> adjacency(Object? edges) {
  final adj = <String, List<String>>{};
  for (final e in edges as List) {
    (adj[e[0] as String] ??= []).add(e[1] as String);
  }
  return adj;
}

typedef _GridSearch = (Grid<String>, Point, Point?, List<Point> Function(Point));

_GridSearch gridSearch(String inp, Map<String, Object?> args) {
  final g = grid(inp);
  final start = g.find(args['start'] as String);
  final goal = args.containsKey('goal') ? g.find(args['goal'] as String) : null;
  final wall = args['wall'] as String;
  if (start == null) throw StateError('no start');
  List<Point> nbrs(Point p) => [
    for (final q in g.neighbors4At(p))
      if (g[q] != wall) q,
  ];
  return (g, start, goal, nbrs);
}

Object? adapter(String fn, String inp, Map<String, Object?> args) {
  Grid<String> g() => grid(inp);
  int i(String k) => args[k] as int;
  String s(String k) => args[k] as String;
  switch (fn) {
    case 'lines':
      return lines(inp);
    case 'blocks':
      return blocks(inp);
    case 'words':
      return words(inp);
    case 'ints':
      return ints(inp);
    case 'uints':
      return uints(inp);
    case 'floats':
      return floats(inp);
    case 'int_rows':
      return intRows(inp);
    case 'chars':
      return chars(inp);
    case 'parse':
      return parse(s('pattern'), inp);
    case 'parse_lines':
      return parseLines(s('pattern'), inp);
    case 'grid_dims':
      final gr = g();
      return [gr.width, gr.height];
    case 'grid_to_string':
      return g().toString();
    case 'grid_get':
      return g().get(i('x'), i('y'));
    case 'grid_get_wrap':
      return g().getWrap(i('x'), i('y'));
    case 'grid_find':
      return g().find(s('v'));
    case 'grid_find_all':
      return g().findAll(s('v'));
    case 'grid_count':
      return g().count(s('v'));
    case 'grid_neighbors4':
      return g().neighbors4(i('x'), i('y'));
    case 'grid_neighbors8':
      return g().neighbors8(i('x'), i('y'));
    case 'grid_transpose':
      return g().transpose().toString();
    case 'grid_rotate_cw':
      return g().rotateCw().toString();
    case 'grid_rotate_ccw':
      return g().rotateCcw().toString();
    case 'grid_rows':
      return g().rows();
    case 'grid_cols':
      return g().cols();
    case 'grid_set':
      final gr = g()..set(i('x'), i('y'), s('v'));
      return gr.toString();
    case 'digit_grid':
      return digitGrid(inp).rows();
    case 'manhattan':
      return manhattan(pt(args['a']), pt(args['b']));
    case 'dir_delta':
      return Dir.fromChar(s('c')).delta();
    case 'dir_turn':
      final d = Dir.fromChar(s('c'));
      return switch (s('turn')) {
        'left' => d.turnLeft(),
        'right' => d.turnRight(),
        'reverse' => d.reverse(),
        final t => throw ArgumentError("bad turn '$t'"),
      }.toChar();
    case 'dir_arrow':
      return Dir.fromChar(s('c')).arrow();
    case 'point_neighbors4':
      return pt(args['p']).neighbors4();
    case 'point_sort':
      return pts(args['points'])..sort();
    case 'counter_most_common':
      return Counter(words(inp)).mostCommon();
    case 'interval_merge':
      return Interval.merge([for (final x in args['intervals'] as List) iv(x)]);
    case 'interval_total':
      return Interval.merge([for (final x in args['intervals'] as List) iv(x)])
          .fold<int>(0, (n, x) => n + x.len());
    case 'interval_intersect':
      return iv(args['a']).intersect(iv(args['b']));
    case 'interval_len':
      return iv(args['a']).len();
    case 'intervalset_ops':
      final set = IntervalSet();
      for (final op in args['ops'] as List) {
        final (lo, hi) = (op[1] as int, op[2] as int);
        switch (op[0]) {
          case 'add':
            set.add(lo, hi);
          case 'remove':
            set.remove(lo, hi);
          default:
            throw ArgumentError("bad op '${op[0]}'");
        }
      }
      return {'intervals': set.intervals, 'total': set.total()};
    case 'union_find':
      final uf = UnionFind(i('n'));
      final merges = [for (final u in args['unions'] as List) uf.union(u[0] as int, u[1] as int)];
      return {'groups': uf.groups(), 'sizes': uf.groupSizes(), 'merges': merges};
    case 'bfs_grid':
      final (_, start, goal, nbrs) = gridSearch(inp, args);
      if (goal == null) throw StateError('no goal');
      final r = bfs(start, nbrs, isGoal: (p) => p == goal);
      if (!r.found) return null;
      return {'dist': r.goalDist, 'path_len': r.path!.length};
    case 'bfs_reachable':
      final (_, start, _, nbrs) = gridSearch(inp, args);
      return bfs(start, nbrs).dist.length;
    case 'dfs_order':
      final adj = adjacency(args['edges']);
      return dfs(s('start'), (n) => adj[n] ?? const []);
    case 'dijkstra_digits':
      final dg = digitGrid(inp);
      final goal = Point(dg.width - 1, dg.height - 1);
      final r = dijkstra(
        Point.origin,
        (p) => [for (final q in dg.neighbors4At(p)) (q, dg[q])],
        isGoal: (p) => p == goal,
      );
      return r.goalDist;
    case 'astar_grid':
      final (_, start, goal, nbrs) = gridSearch(inp, args);
      if (goal == null) throw StateError('no goal');
      final r = astar(
        start,
        (p) => [for (final q in nbrs(p)) (q, 1)],
        (p) => manhattan(p, goal),
        (p) => p == goal,
      );
      return r?.cost;
    case 'flood_fill_size':
      return floodFill(g(), Point(i('x'), i('y'))).length;
    case 'regions_sizes':
      return [for (final r in regions(g())) r.length]..sort((a, b) => b.compareTo(a));
    case 'topo_sort':
      return topoSort(
        [for (final n in args['nodes'] as List) n as String],
        [for (final e in args['edges'] as List) (e[0] as String, e[1] as String)],
      );
    case 'find_cycle_lcg':
      final (mul, add, mod) = (i('mul'), i('add'), i('mod'));
      int step(int x) => (x * mul + add) % mod;
      final (mu, lam) = findCycle(i('start'), step);
      return {'mu': mu, 'lambda': lam, 'nth': nthState(i('start'), step, i('n'))};
    case 'gcd':
      return gcd(i('a'), i('b'));
    case 'lcm':
      return lcm([for (final v in args['values'] as List) v as int]);
    case 'crt':
      return crt(
        [for (final v in args['residues'] as List) v as int],
        [for (final v in args['moduli'] as List) v as int],
      );
    case 'shoelace':
      return shoelace(pts(args['points']));
    case 'lattice_points':
      final r = latticePoints(pts(args['points']));
      return {'interior': r.interior, 'boundary': r.boundary};
    case 'combinations':
      return combinations(args['items'] as List, i('k'));
    case 'permutations':
      return permutations(args['items'] as List);
    case 'binary_search_square':
      final t = i('threshold');
      return binarySearch(i('lo'), i('hi'), (x) => x * x >= t);
    case 'count_paths_dag':
      final adj = adjacency(args['edges']);
      final to = s('to');
      late final Memo<String, int> count;
      count = memoize(
        (String n) => n == to ? 1 : (adj[n] ?? const []).fold(0, (a, m) => a + count(m)),
      );
      return count(s('from'));
  }
  throw UnknownAdapter(fn);
}

String specDir() {
  final d = Platform.environment['ADV_SPEC_DIR'];
  if (d != null && d.isNotEmpty) return d;
  return File.fromUri(Platform.script.resolve('../spec/kit')).path;
}

void main(List<String> argv) {
  final verbose = !argv.contains('-q');
  final dir = Directory(specDir());
  final files = dir.existsSync()
      ? (dir.listSync().whereType<File>().where((f) => f.path.endsWith('.json')).toList()
          ..sort((a, b) => a.path.compareTo(b.path)))
      : <File>[];
  if (files.isEmpty) {
    stderr.writeln('no spec files in ${dir.path}');
    exitCode = 1;
    return;
  }
  var passed = 0, failed = 0;
  final out = StringBuffer();
  for (final f in files) {
    final suite = jsonDecode(f.readAsStringSync()) as Map<String, Object?>;
    final name = suite['suite'] ?? f.uri.pathSegments.last;
    for (final c in suite['cases'] as List) {
      final kase = c as Map<String, Object?>;
      final label = '$name/${kase['name']}';
      final expect = kase['expect'];
      Object? got;
      try {
        got = toJson(
          adapter(
            kase['fn'] as String,
            (kase['input'] ?? '') as String,
            (kase['args'] ?? <String, Object?>{}) as Map<String, Object?>,
          ),
        );
      } on UnknownAdapter catch (e) {
        failed++;
        out.writeln('FAIL $label: $e');
        continue;
      } catch (e, st) {
        failed++;
        out.writeln('FAIL $label: expected ${jsonEncode(expect)} got exception $e');
        if (Platform.environment['ADV_CONFORMANCE_TRACE'] != null) out.writeln(st);
        continue;
      }
      if (same(expect, got)) {
        passed++;
        if (verbose) out.writeln('PASS $label');
      } else {
        failed++;
        out.writeln('FAIL $label: expected ${jsonEncode(expect)} got ${jsonEncode(got)}');
      }
    }
  }
  out.writeln('dart kit conformance: $passed passed, $failed failed');
  stdout.write(out);
  exitCode = failed == 0 ? 0 : 1;
}
