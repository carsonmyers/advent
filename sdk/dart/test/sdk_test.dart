// Unit tests for the protocol layer (no package:test, so no pubspec is needed):
//   dart sdk/dart/test/sdk_test.dart
// Prints one line per failure and exits non-zero if any check fails.

import 'dart:convert';
import 'dart:io';
import 'dart:math' as math;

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

  // -- views (T2 lite: every patch at verbosity >= 2)
  final v2 = Invocation(verbosity: 2, format: 'ndjson');
  (code, out, _) = await capture(v2, '', (inp, ctx) {
    final g = ctx.grid('m', '#.\r\n.#\n', title: 'Map').palette({'#': 'dim'}).rulers();
    g.set(1, 0, '@');
    g.setAt((0, 1), 7);
    g.highlight([
      (1, 0),
      math.Point(0, 1),
      [1, 1],
    ], 'path');
    ctx.log('x');
    g.marker(0, 0, 'S', style: 'good');
    ctx.frame('f1');
    return 1;
  });
  check('grid view', out.skip(1).take(7).toList(), [
    '{"\$adv":"view","id":"m","kind":"grid","title":"Map","props":{"palette":{"#":"dim"},'
        '"rulers":true}}',
    '{"\$adv":"snapshot","id":"m","data":{"rows":["#.",".#"]}}',
    '{"\$adv":"patch","id":"m","ops":[{"op":"set","x":1,"y":0,"v":"@"},'
        '{"op":"set","x":0,"y":1,"v":"7"},'
        '{"op":"highlight","cells":[[1,0],[0,1],[1,1]],"style":"path"}]}',
    '{"\$adv":"log","level":"info","msg":"x"}',
    '{"\$adv":"patch","id":"m","ops":[{"op":"marker","x":0,"y":0,"label":"S","style":"good"}]}',
    '{"\$adv":"frame","label":"f1"}',
    '{"\$adv":"answer","value":"1"}',
  ]);
  (code, out, _) = await capture(v2, '', (inp, ctx) {
    final a = ctx.array('a', [1, 2]);
    final b = ctx.text('t', 'hi');
    for (var i = 0; i < maxOpsPerLine + 1; i++) {
      a.push(i);
    }
    b.append('!');
    a.pop();
    return 1;
  });
  final patches = out.where((l) => l.contains('"patch"')).toList();
  check(
    'coalescing',
    [for (final p in patches) RegExp('"op":').allMatches(p).length],
    [maxOpsPerLine, 1, 1, 1],
  );
  check(
    'declared together',
    out.sublist(1, 5).map((l) => (jsonDecode(l) as Map)[r'$adv']).toList(),
    ['view', 'snapshot', 'view', 'snapshot'],
  );
  (code, out, _) = await capture(v2, '', (inp, ctx) {
    final g = ctx.grid('g', ['ab']);
    g.set(0, 0, 'x');
    g.title('G'); // after declaration: re-declared with the last explicit snapshot
    g.snapshot([
      ['10', 'b'],
    ]);
    ctx.frame();
    return 1;
  });
  check('redeclare and snapshot', out.sublist(1, out.length - 1), [
    '{"\$adv":"view","id":"g","kind":"grid"}',
    '{"\$adv":"snapshot","id":"g","data":{"rows":["ab"]}}',
    '{"\$adv":"patch","id":"g","ops":[{"op":"set","x":0,"y":0,"v":"x"}]}',
    '{"\$adv":"view","id":"g","kind":"grid","title":"G"}',
    '{"\$adv":"snapshot","id":"g","data":{"cells":[["10","b"]]}}',
    '{"\$adv":"frame"}',
  ]);
  (code, out, _) = await capture(v2, '', (inp, ctx) {
    ctx.map('r', {'a': 1}).sorted()
      ..set('b', 2)
      ..['c'] = [3]
      ..delete('a')
      ..highlight(['b'], 'current');
    ctx.tree('t', [('r', 'root'), ('c', 'child', 'r')]).addNode(1, parent: 'r');
    ctx.graph('g').directed()
      ..addNode('a', x: 1)
      ..addEdge('a', 'b', label: 5)
      ..highlight(nodes: ['a'], edges: [('a', 'b')]);
    ctx.code('c', ['nop', 'jmp'], pc: 0)
      ..pc(1)
      ..annotate(1, 'loop');
    ctx.memory('mem', [1, 2], base: 16).radix(16)
      ..[18] = 3
      ..pointer('ip', null);
    ctx.series('s').push('y', 2);
    ctx.custom('heat', 'h', props: {'k': 1}, data: {'z': 0}).op({'op': 'bump'});
    ctx.custom('heat', 'h2').patch({'op': 'x'});
    ctx.layout(
      Layout.hsplit(
        [
          'r',
          Layout.vsplit(['t', 'g']),
        ],
        weights: [2, 1],
      ),
    );
    check(
      'findView',
      [ctx.findView('g') is GraphView, ctx.findView('h') is CustomView],
      [true, true],
    );
    return 1;
  });
  check('other kinds', out.sublist(1, out.length - 1), [
    '{"\$adv":"view","id":"r","kind":"map","props":{"sorted":true}}',
    '{"\$adv":"snapshot","id":"r","data":{"entries":[["a",1]]}}',
    '{"\$adv":"patch","id":"r","ops":[{"op":"set","k":"b","v":2},{"op":"set","k":"c","v":[3]},'
        '{"op":"del","k":"a"},{"op":"highlight","keys":["b"],"style":"current"}]}',
    '{"\$adv":"view","id":"t","kind":"tree"}',
    '{"\$adv":"snapshot","id":"t","data":{"nodes":[{"id":"r","label":"root"},'
        '{"id":"c","label":"child","parent":"r"}]}}',
    '{"\$adv":"patch","id":"t","ops":[{"op":"add_node","id":"1","label":"1","parent":"r"}]}',
    '{"\$adv":"view","id":"g","kind":"graph","props":{"directed":true}}',
    '{"\$adv":"snapshot","id":"g","data":{"nodes":[],"edges":[]}}',
    '{"\$adv":"patch","id":"g","ops":[{"op":"add_node","node":{"id":"a","x":1.0}},'
        '{"op":"add_edge","edge":{"from":"a","to":"b","label":"5"}},'
        '{"op":"highlight","nodes":["a"],"edges":[["a","b"]],"style":"current"}]}',
    '{"\$adv":"view","id":"c","kind":"code"}',
    '{"\$adv":"snapshot","id":"c","data":{"lines":["nop","jmp"],"pc":0}}',
    '{"\$adv":"patch","id":"c","ops":[{"op":"pc","line":1},'
        '{"op":"annotate","line":1,"text":"loop"}]}',
    '{"\$adv":"view","id":"mem","kind":"memory","props":{"radix":16}}',
    '{"\$adv":"snapshot","id":"mem","data":{"cells":[1,2],"base":16}}',
    '{"\$adv":"patch","id":"mem","ops":[{"op":"set","addr":18,"v":3},'
        '{"op":"pointer","name":"ip","addr":null}]}',
    '{"\$adv":"view","id":"s","kind":"series"}',
    '{"\$adv":"snapshot","id":"s","data":{"series":{}}}',
    '{"\$adv":"patch","id":"s","ops":[{"op":"push","name":"y","v":2.0}]}',
    '{"\$adv":"view","id":"h","kind":"heat","props":{"k":1}}',
    '{"\$adv":"snapshot","id":"h","data":{"z":0}}',
    '{"\$adv":"patch","id":"h","ops":[{"op":"bump"}]}',
    '{"\$adv":"view","id":"h2","kind":"heat"}',
    '{"\$adv":"patch","id":"h2","ops":[{"op":"x"}]}',
    '{"\$adv":"layout","root":{"split":"h","children":[{"view":"r"},{"split":"v",'
        '"children":[{"view":"t"},{"view":"g"}]}],"weights":[2.0,1.0]}}',
  ]);
  for (final inv in [Invocation(verbosity: 1, format: 'ndjson'), Invocation(verbosity: 3)]) {
    (code, out, _) = await capture(inv, '', (inp, ctx) {
      final g = ctx.grid('g', ['ab']).title('x');
      g.set(0, 0, 'y');
      g.highlight([(9, 9)], 'bad');
      ctx.array('a', []).push(1);
      ctx.frame('f');
      check('disabled', [g.enabled, g.id, ctx.findView('g')], [false, null, null]);
      return 1;
    });
    check('no views (${inv.format} v${inv.verbosity})', out.any((l) => l.contains('view')), false);
  }
  (code, out, _) = await capture(v2, '', (inp, ctx) {
    ctx.grid('g', ['a', 'bcd']);
    return 1;
  });
  check(
    'padded + declared at the end',
    out[2],
    '{"\$adv":"snapshot","id":"g","data":{"rows":["a  ","bcd"]}}',
  );

  // -- kit (the conformance runner covers the KIT.md cases; these cover the rest)
  check(
    'point',
    [Point(1, 2) + Point(3, 4), Point(1, 2) * 3, -Point(1, 2)],
    [
      [4, 6],
      [3, 6],
      [-1, -2],
    ],
  );
  check(
    'point set',
    {
      Point(1, 2),
      Point(1, 2),
      Point.of((1, 2)),
      Point.of([2, 1]),
    }.length,
    2,
  );
  check('point step', Point(0, 0).step(Dir.e, 3), [3, 0]);
  check('dir try', [Dir.tryFromChar('x'), Dir.tryFromChar('u')?.toChar()], [null, 'N']);
  throws<ArgumentError>('dir bad', () => Dir.fromChar('?'));
  check('modInv', [modInv(3, 7), modInv(2, 4)], [5, null]);
  check('egcd', egcd(240, 46).$1, 2);
  check('permutations r', permutations([1, 2, 3], 2).length, 6);
  check('combinations k>n', combinations([1], 2).toList(), []);
  check('parse named', parse('{a:d}-{b:w}', '-3-x'), {'a': -3, 'b': 'x'});
  throws<PatternError>('parse mixed', () => parse('{a:d} {:d}', '1 2'));
  throws<PatternError>('parse type', () => parse('{:q}', '1'));
  check('parse case', switch (parse('{:d},{:d}', '3,4')) {
    [int x, int y] => x * y,
    _ => -1,
  }, 12);
  check(
    'input methods',
    [
      Input('1.5 x\n').floats(),
      Input('12\n3.\n').digitGrid().rows(),
      Input('a 1\nb 2\n').parseLines('{:w} {:d}'),
      Input('7x8\n').parse('{:d}x{:d}'),
    ],
    [
      [1.5],
      [
        [1, 2],
        [3, -1],
      ],
      [
        ['a', 1],
        ['b', 2],
      ],
      [7, 8],
    ],
  );
  final cnt = Counter('abracadabra'.split(''));
  check(
    'counter',
    [
      cnt['a'],
      cnt['z'],
      [
        for (final (k, n) in cnt.mostCommon(2)) [k, n],
      ],
    ],
    [
      5,
      0,
      [
        ['a', 5],
        ['b', 2],
      ],
    ],
  );
  final dm = DefaultMap<String, List<int>>(() => []);
  dm['x'].add(1);
  dm['x'].add(2);
  check(
    'defaultmap',
    [dm['x'], dm.length, dm.peek('y')],
    [
      [1, 2],
      1,
      null,
    ],
  );
  final ivs = IntervalSet([Interval(1, 3)])..add(5, 9);
  check(
    'intervalset contains',
    [ivs.contains(4), ivs.contains(5), ivs.contains(9)],
    [false, true, true],
  );
  final heap = Heap<int>()
    ..push(5)
    ..push(1)
    ..push(3);
  check('heap', [heap.pop(), heap.pop(), heap.pop(), heap.isEmpty], [1, 3, 5, true]);
  late final Memo<int, int> fib;
  fib = memoize((int n) => n < 2 ? n : fib(n - 1) + fib(n - 2));
  check('memoize', fib(90), 2880067194370816120);
  final r = bfs(0, (int n) => n < 5 ? [n + 1] : <int>[]);
  check(
    'bfs pathTo',
    [r.pathTo(3), r.pathTo(9), r.found],
    [
      [0, 1, 2, 3],
      null,
      false,
    ],
  );
  final gg = Grid.parse('ab\ncd');
  check(
    'grid misc',
    [
      gg.flipH().toString(),
      gg.flipV().toString(),
      gg.map((c) => c.toUpperCase()).toString(),
      gg.entries.map((e) => '${e.$1}${e.$2}').join(),
      Grid.filled(2, 1, 0).toString(),
    ],
    ['ba\ndc', 'cd\nab', 'AB\nCD', '(0, 0)a(1, 0)b(0, 1)c(1, 1)d', '00'],
  );
  throws<RangeError>('grid set outside', () => gg.set(2, 0, 'x'));
  final deep = [for (var i = 0; i < 200000; i++) i];
  check(
    'dfs is iterative',
    dfs(0, (int n) => n + 1 < deep.length ? [n + 1] : <int>[]).length,
    200000,
  );

  // -- kit instrumentation
  (code, out, _) = await capture(v2, '', (inp, ctx) {
    final g = Grid.parse('S.\n.E');
    g.show(ctx, 'map', title: 'Map');
    g.set(1, 0, '#');
    final r = bfs(
      g.find('S')!,
      (p) => [
        for (final q in g.neighbors4At(p))
          if (g[q] != '#') q,
      ],
      isGoal: (p) => g[p] == 'E',
      viz: Viz(ctx, 'map'),
    );
    return r.goalDist;
  });
  check('show + viz', out.sublist(1), [
    '{"\$adv":"view","id":"map","kind":"grid","title":"Map"}',
    '{"\$adv":"snapshot","id":"map","data":{"rows":["S.",".E"]}}',
    '{"\$adv":"patch","id":"map","ops":[{"op":"set","x":1,"y":0,"v":"#"},'
        '{"op":"highlight","cells":[[0,0]],"style":"frontier"}]}',
    '{"\$adv":"frame","label":"bfs depth 0"}',
    '{"\$adv":"patch","id":"map","ops":[{"op":"clear_highlight","style":"frontier"},'
        '{"op":"highlight","cells":[[0,0]],"style":"visited"},'
        '{"op":"highlight","cells":[[0,1]],"style":"frontier"}]}',
    '{"\$adv":"frame","label":"bfs depth 1"}',
    '{"\$adv":"patch","id":"map","ops":[{"op":"clear_highlight","style":"frontier"},'
        '{"op":"highlight","cells":[[0,1]],"style":"visited"},'
        '{"op":"highlight","cells":[[1,1]],"style":"frontier"}]}',
    '{"\$adv":"frame","label":"bfs depth 2"}',
    '{"\$adv":"patch","id":"map","ops":[{"op":"clear_highlight","style":"frontier"},'
        '{"op":"highlight","cells":[[0,0],[0,1],[1,1]],"style":"path"}]}',
    '{"\$adv":"frame","label":"path"}',
    '{"\$adv":"answer","value":"2"}',
  ]);
  for (final inv in [Invocation(verbosity: 1, format: 'ndjson'), Invocation(verbosity: 3)]) {
    (code, out, _) = await capture(inv, '', (inp, ctx) {
      final g = Grid.parse('ab');
      final v = g.show(ctx, 'map');
      g.set(0, 0, 'z');
      final viz = Viz(ctx, 'map');
      floodFill(g, Point(0, 0), viz: viz);
      check('kit viz disabled', [v.enabled, g.view, viz.enabled], [false, null, false]);
      return 1;
    });
    check(
      'kit no views (${inv.format} v${inv.verbosity})',
      out.any((l) => l.contains('map')),
      false,
    );
  }
  (code, out, _) = await capture(v2, '', (inp, ctx) {
    dijkstra(0, (int n) => n < 2 ? [(n + 1, 1)] : <(int, int)>[], viz: Viz(ctx, 'nope'));
    return 1;
  });
  check('viz missing view warns', out.any((l) => l.contains("no grid view 'nope'")), true);

  stdout.writeln('${_checks - _failures}/$_checks checks passed');
  exitCode = _failures == 0 ? 0 : 1;
}
