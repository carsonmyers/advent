import 'dart:async';
import 'dart:convert';
import 'dart:io';
import 'dart:typed_data';

import 'ctx.dart';
import 'emit.dart';
import 'input.dart';
import 'invocation.dart';

/// A part: takes the input and the context, returns the answer (anything; it is stringified
/// with `toString()`), or a `Future` of it.
typedef Part = FutureOr<Object?> Function(Input input, Ctx ctx);

/// Exit codes.
const exitOk = 0;

/// The part threw, or returned null.
const exitError = 1;

/// Bad invocation: an invalid flag value or an unknown part.
const exitUsage = 2;

/// The part threw [UnimplementedError] (or was not given).
const exitNotImplemented = 3;

final _frame = RegExp(r'\(([^()]*?):(\d+)(?::\d+)?\)');

// " (at main.dart:12)" from the innermost user frame of [st], or "".
String _where(StackTrace st) {
  for (final line in st.toString().split('\n')) {
    final m = _frame.firstMatch(line);
    if (m == null) continue;
    final file = m[1]!;
    if (file.startsWith('dart:')) continue;
    final name = file.split(RegExp(r'[/\\]')).last;
    return ' (at $name:${m[2]})';
  }
  return '';
}

/// The testable core of [run] (no argv, stdin or exit). Returns the exit code.
Future<int> runWith(Invocation inv, String text, Part part1, Part? part2, Emitter em) async {
  em.hello();
  final ctx = Ctx(inv, em);
  final part = inv.part;
  if (part != 1 && part != 2) {
    em.finish();
    em.error('unknown part $part (expected 1 or 2)');
    return exitUsage;
  }
  final fn = part == 1 ? part1 : part2;
  if (fn == null) {
    em.finish();
    em.error('part $part is not implemented yet');
    return exitNotImplemented;
  }
  Object? result;
  try {
    final r = fn(Input(text), ctx);
    result = r is Future ? await r : r;
  } on UnimplementedError catch (e, st) {
    em.finish();
    final detail = e.message == null || e.message!.isEmpty ? '' : ': ${e.message}';
    em.error('part $part is not implemented yet$detail${_where(st)}');
    return exitNotImplemented;
  } catch (e, st) {
    em.finish();
    var trace = st.toString().split('\n');
    if (trace.length > 60) trace = [...trace.take(40), '...', ...trace.skip(trace.length - 10)];
    em.writeErr('$e\n${trace.join('\n')}\n');
    em.error('part $part failed: $e${_where(st)}');
    return exitError;
  }
  em.finish();
  if (result == null) {
    em.error('part $part returned null (missing return?)');
    return exitError;
  }
  em.answer(result.toString());
  return exitOk;
}

Future<String> _readStdin() async {
  final bb = BytesBuilder(copy: false);
  try {
    await for (final chunk in stdin) {
      bb.add(chunk);
    }
  } catch (e) {
    stderr.writeln('adv: reading stdin: $e');
  }
  var text = utf8.decode(bb.takeBytes(), allowMalformed: true);
  if (text.startsWith('﻿')) text = text.substring(1);
  return text;
}

/// Runs a solution: parses the invocation from [args] (main's arguments) with `ADV_*` env
/// fallback, reads stdin, calls the requested part and emits its answer, then exits.
///
/// * `--format ndjson` (the companion): `hello`, gated logs, then `answer`.
/// * `--format plain` (default; manual runs): only the answer on stdout; logs go to stderr at
///   verbosity >= 1. `--year`/`--day` default to 0.
/// * Exit codes: 0 ok, 1 the part threw (or returned null), 2 bad flags / unknown part,
///   3 not implemented ([UnimplementedError], or [part2] omitted).
///
/// ```dart
/// void main(List<String> args) => run(args, part1, part2);
/// ```
Future<Never> run(List<String> args, Part part1, [Part? part2]) async {
  // A closed pipe must not crash the VM with an unhandled async error.
  unawaited(stdout.done.catchError((_) {}));
  unawaited(stderr.done.catchError((_) {}));
  Invocation inv;
  try {
    inv = Invocation.parse(args);
  } on InvocationError catch (e) {
    stderr.add(utf8.encode('adv: $e\n'));
    await stderr.flush().catchError((_) {});
    exit(exitUsage);
  }
  final text = await _readStdin();
  final em = Emitter(inv.verbosity, inv.ndjson);
  final code = await runWith(inv, text, part1, part2, em);
  try {
    await stdout.flush();
    await stderr.flush();
  } catch (_) {}
  exit(code);
}
