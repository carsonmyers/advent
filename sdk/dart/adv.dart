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
/// See sdk/dart/GUIDE.md.
library;

export 'src/ctx.dart';
export 'src/emit.dart' show Emitter, Slot, encode, maxOpsPerLine, protocolVersion, sdkVersion;
export 'src/input.dart';
export 'src/invocation.dart';
export 'src/run.dart';
export 'src/views.dart';
