// Unit tests for the protocol layer (no package:test, so no pubspec is needed):
//   dart sdk/dart/test/sdk_test.dart
// Prints one line per failure and exits non-zero if any check fails.

import 'dart:convert';
import 'dart:io';

import '../adv.dart';

var _failures = 0;
var _checks = 0;

void check(String name, Object? got, Object? want) {
  _checks++;
  final g = jsonEncode(got), w = jsonEncode(want);
  if (g != w) {
    _failures++;
    stdout.writeln('FAIL $name: got $g, want $w');
  }
}

void throws<T extends Object>(String name, void Function() f) {
  _checks++;
  try {
    f();
  } on T {
    return;
  } catch (e) {
    _failures++;
    stdout.writeln('FAIL $name: threw $e, want $T');
    return;
  }
  _failures++;
  stdout.writeln('FAIL $name: did not throw');
}

Future<(int, List<String>, String)> capture(
  Invocation inv,
  String text,
  Part p1, [
  Part? p2,
]) async {
  final out = <int>[], err = <int>[];
  final em = Emitter(inv.verbosity, inv.ndjson, out: out.addAll, err: err.addAll);
  final code = await runWith(inv, text, p1, p2, em);
  final lines = utf8.decode(out).split('\n')..removeLast();
  return (code, lines, utf8.decode(err));
}

Future<void> main() async {
  // -- invocation
  final none = <String, String>{};
  var inv = Invocation.parse([], none);
  check(
    'defaults',
    [inv.event, inv.year, inv.day, inv.part, inv.verbosity, inv.format, inv.input],
    ['aoc', 0, 0, 1, 0, 'plain', 'real'],
  );
  inv = Invocation.parse([
    '--part',
    '2',
    '--verbosity=3',
    '--format',
    'ndjson',
    '--zz',
    '--year',
    '+2025',
  ], none);
  check('flags', [inv.part, inv.verbosity, inv.ndjson, inv.year], [2, 3, true, 2025]);
  inv = Invocation.parse(['--part', '1', '--part=2'], none);
  check('last wins', inv.part, 2);
  inv = Invocation.parse(['--day'], {'ADV_DAY': '7'});
  check('trailing flag is absent', inv.day, 7);
  inv = Invocation.parse(['--part', '1'], {'ADV_PART': '2', 'ADV_VERBOSITY': '1'});
  check('flags beat env', [inv.part, inv.verbosity], [1, 1]);
  throws<InvocationError>('bad part', () => Invocation.parse(['--part', 'x'], none));
  throws<InvocationError>('part range', () => Invocation.parse(['--part', '256'], none));
  throws<InvocationError>('negative', () => Invocation.parse(['--day', '-1'], none));
  throws<InvocationError>('bad format', () => Invocation.parse(['--format', 'json'], none));
  check('leading zeros', Invocation.parse(['--year', '0002025'], none).year, 2025);
  check(
    'to_args round trip',
    Invocation.parse(Invocation(part: 2, input: 'sample').toArgs(), none).input,
    'sample',
  );

  // -- input
  check('lines', lines('a\r\nb\n\nc\n\n'), ['a', 'b', '', 'c']);
  check('lines empty', lines(''), []);
  check('lines no newline', lines('a\nb'), ['a', 'b']);
  check('blocks', blocks('a\nb\n\n\nc\r\n'), ['a\nb', 'c']);
  check('words', words('  a b\tc\n'), ['a', 'b', 'c']);
  check('chars', chars('é✓\n'), ['é', '✓', '\n']);
  check('ints', ints('x=-3 5-8 a-1 -2'), [-3, 5, 8, 1, -2]);
  check('uints', uints('x=-3 5'), [3, 5]);
  check('int_rows', intRows('1 2\n\n3'), [
    [1, 2],
    [],
    [3],
  ]);

  // -- encoding
  check('escape', encode('tab\t"q" b\\s ✓ \u0001'), r'"tab\t\"q\" b\\s ✓ \u0001"');
  check('set', encode({3, 1}), '[3,1]');
  check('nan', encode(double.nan), '"NaN"');

  // -- run
  var (code, out, err) = await capture(Invocation(verbosity: 1, format: 'ndjson'), 'a\nb\n', (
    inp,
    ctx,
  ) {
    ctx.log('n=${inp.lines().length}');
    ctx.value('v', [1, 'x']);
    ctx.progress(1, total: 2);
    ctx.frame('ignored at v1');
    return inp.lines().length;
  });
  check(
    'ndjson',
    [code, ...out],
    [
      0,
      '{"\$adv":"hello","protocol":1,"sdk":"dart/0.1.0"}',
      '{"\$adv":"log","level":"info","msg":"n=2"}',
      '{"\$adv":"value","name":"v","value":[1,"x"]}',
      '{"\$adv":"progress","done":1,"total":2}',
      '{"\$adv":"answer","value":"2"}',
    ],
  );
  (code, out, err) = await capture(Invocation(verbosity: 1), 'x', (inp, ctx) {
    ctx.warn('w');
    return 'ans';
  });
  check(
    'plain',
    [code, out, err],
    [
      0,
      ['ans'],
      '[warn] w\n',
    ],
  );
  (code, out, err) = await capture(Invocation(), 'x', (inp, ctx) {
    ctx.log(() => throw StateError('lazy message built at verbosity 0'));
    return 1;
  });
  check(
    'lazy log',
    [code, out],
    [
      0,
      ['1'],
    ],
  );
  (code, out, _) = await capture(
    Invocation(format: 'ndjson'),
    '',
    (i, c) => throw StateError('boom'),
  );
  check(
    'error',
    [code, out.last.contains('part 1 failed: Bad state: boom (at sdk_test.dart:')],
    [1, true],
  );
  (code, _, err) = await capture(Invocation(part: 2), '', (i, c) => 1);
  check('missing part2', [code, err], [3, 'error: part 2 is not implemented yet\n']);
  (code, _, err) = await capture(Invocation(), '', (i, c) => throw UnimplementedError());
  check('unimplemented', [code, err.startsWith('error: part 1 is not implemented yet')], [3, true]);
  (code, _, _) = await capture(Invocation(part: 3), '', (i, c) => 1);
  check('unknown part', code, 2);
  (code, _, err) = await capture(Invocation(), '', (i, c) => null);
  check('null', [code, err], [1, 'error: part 1 returned null (missing return?)\n']);
  (code, out, _) = await capture(Invocation(), '', (i, c) async => 42);
  check(
    'async part',
    [code, out],
    [
      0,
      ['42'],
    ],
  );

  stdout.writeln('${_checks - _failures}/$_checks checks passed');
  exitCode = _failures == 0 ? 0 : 1;
}
