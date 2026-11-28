/// adv: the Dart SDK for adv puzzle solutions (dart: libraries only, Dart 3.14).
///
/// A solution is a script that calls [run] from `main`:
///
/// ```dart
/// import '../../../sdk/dart/adv.dart';
///
/// Object? part1(Input inp, Ctx ctx) {
///   final lines = inp.lines();
///   ctx.log('${lines.length} lines');
///   return lines.length;
/// }
///
/// Object? part2(Input inp, Ctx ctx) => throw UnimplementedError();
///
/// void main(List<String> args) => run(args, part1, part2);
/// ```
///
/// The SDK speaks the protocol of crates/adv-protocol/GUIDE.md: it parses the flags/`ADV_*`
/// env, reads stdin as UTF-8, calls the requested part and emits `result.toString()`.
/// The same import brings in the kit (sdk/spec/KIT.md): `Grid`, `Point`, `Dir`, `parse`,
/// `bfs`/`dijkstra`/`astar`, `Counter`, `Interval`, `UnionFind`, `crt`, `memoize`, ...
/// See sdk/dart/GUIDE.md.
library;

export 'src/ctx.dart';
export 'src/emit.dart' show Emitter, Slot, encode, maxOpsPerLine, protocolVersion, sdkVersion;
export 'src/input.dart';
export 'src/invocation.dart';
export 'src/run.dart';
export 'src/views.dart';

// The kit (sdk/spec/KIT.md).
export 'src/kit/colls.dart';
export 'src/kit/geom.dart';
export 'src/kit/grid.dart';
export 'src/kit/mathx.dart';
export 'src/kit/parse.dart';
export 'src/kit/search.dart';
export 'src/kit/viz.dart';
