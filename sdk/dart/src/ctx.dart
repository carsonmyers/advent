import 'emit.dart';
import 'invocation.dart';
import 'views.dart';

/// Layout tree helpers for [Ctx.layout]. `hsplit` = side by side, `vsplit` = stacked.
/// Children are view ids (strings) or nodes.
abstract final class Layout {
  static Map<String, Object?> view(String id) => {'view': id};

  static Map<String, Object?> _node(Object c) =>
      c is String ? {'view': c} : (c as Map<String, Object?>);

  static Map<String, Object?> _split(String dir, List<Object> children, List<num>? weights) => {
    'split': dir,
    'children': [for (final c in children) _node(c)],
    if (weights != null && weights.isNotEmpty) 'weights': [for (final w in weights) w.toDouble()],
  };

  /// Children side by side.
  static Map<String, Object?> hsplit(List<Object> children, {List<num>? weights}) =>
      _split('h', children, weights);

  /// Children stacked top to bottom.
  static Map<String, Object?> vsplit(List<Object> children, {List<num>? weights}) =>
      _split('v', children, weights);
}

/// Per-run context: logging, progress, watched values, views and frames.
///
/// Everything is gated on the verbosity: `log`/`progress`/`value` at >= 1, views (with every
/// patch), frames and layout at >= 2 (ndjson only). Below the level each call returns after one boolean check, so solutions
/// can call them unconditionally. Pass a closure to [log] to skip building expensive messages.
class Ctx {
  final Invocation invocation;
  final Emitter emitter;
  final bool _logOn;

  Ctx(this.invocation, this.emitter) : _logOn = emitter.verbosity >= 1;

  /// A Ctx that emits nothing (to call code that wants a ctx outside a run, e.g. in tests).
  factory Ctx.silent() => Ctx(Invocation(), Emitter(0, false, out: (_) {}, err: (_) {}));

  int get verbosity => invocation.verbosity;
  int get part => invocation.part;
  bool get isSample => invocation.input == 'sample';

  /// True when logs, values and progress are emitted (verbosity >= 1).
  bool get logging => _logOn;

  /// True when views and frames are emitted (ndjson and verbosity >= 2).
  bool get viz => emitter.viewsOn;

  /// True when every patch is emitted. This SDK is T2 lite (no shadows), so it equals [viz].
  bool get vizPatches => emitter.patchesOn;

  static String _text(Object? msg) => msg is String Function() ? msg() : '$msg';

  /// Logs [msg] (any object, stringified; or a `String Function()` called only when logging is
  /// on). Levels: trace, debug, info, warn, error.
  void log(Object? msg, {String level = 'info'}) {
    if (_logOn) emitter.log(level, _text(msg));
  }

  void trace(Object? msg) => log(msg, level: 'trace');
  void debug(Object? msg) => log(msg, level: 'debug');
  void info(Object? msg) => log(msg, level: 'info');
  void warn(Object? msg) => log(msg, level: 'warn');
  void error(Object? msg) => log(msg, level: 'error');

  /// A progress bar (throttled to one message per 20 ms; `done >= total` always goes out).
  void progress(int done, {int? total, String? label}) {
    if (_logOn) emitter.progress(done, total, label);
  }

  /// A named watched value (any JSON-able value; others are stringified).
  void value(String name, Object? value) {
    if (_logOn) emitter.value(name, value);
  }

  /// Ends a timeline step. [label] may be a `String Function()` (only called at verbosity >= 2).
  void frame([Object? label]) {
    if (viz) emitter.frame(label == null ? null : _text(label));
  }

  /// Arranges views: a view id or a node from [Layout] (`Layout.hsplit(['a', 'b'])`).
  void layout(Object root) {
    if (viz) emitter.layout(root is String ? Layout.view(root) : root as Map<String, Object?>);
  }

  /// Writes the buffered output now.
  void flush() => emitter.flush();

  // -- views
  //
  // Each constructor declares (or re-declares) view [id] with its first snapshot and returns a
  // handle. Below verbosity 2 (or in plain format) the handle is disabled and every call on it
  // is a no-op. The declaration is sent lazily, so chained builders (`.title()`, `.palette()`)
  // cost nothing extra.

  Slot? _declare(String id, String kind, Object? Function() data, Object? title) {
    if (!viz) return null;
    final s = emitter.declare(id, kind, data());
    if (s != null && title != null) s.title = '$title';
    return s;
  }

  /// A `grid` view. [rows]: a list of Strings (one char per cell), a list of cell lists, or a
  /// String with newlines.
  GridView grid(String id, Object? rows, {Object? title}) =>
      GridView(emitter, _declare(id, 'grid', () => gridData(gridCells(rows)), title));

  /// An `array` view.
  ArrayView array(String id, Iterable<Object?> items, {Object? title}) =>
      ArrayView(emitter, _declare(id, 'array', () => {'items': items.toList()}, title));

  /// A `map` view (key/value pairs; good for registers). [entries]: a Map, or `(k, v)` records.
  MapView map(String id, Object? entries, {Object? title}) =>
      MapView(emitter, _declare(id, 'map', () => {'entries': mapEntries(entries)}, title));

  /// A `tree` view. [nodes]: maps `{'id', 'label', 'parent'?}` or `(id, label[, parent])`.
  TreeView tree(String id, Iterable<Object?>? nodes, {Object? title}) =>
      TreeView(emitter, _declare(id, 'tree', () => {'nodes': treeNodes(nodes)}, title));

  /// A `graph` view (starts empty; use `addNode`/`addEdge` or `snapshot`).
  GraphView graph(String id, {Object? title}) =>
      GraphView(emitter, _declare(id, 'graph', () => {'nodes': [], 'edges': []}, title));

  /// A `code` view: a listing plus the current line.
  CodeView code(String id, Iterable<Object?> lines, {int? pc, Object? title}) =>
      CodeView(emitter, _declare(id, 'code', () => codeData(lines, pc), title));

  /// A `memory` view: cells from address [base].
  MemoryView memory(String id, Iterable<int> cells, {int base = 0, Object? title}) => MemoryView(
    emitter,
    _declare(id, 'memory', () => {'cells': cells.toList(), 'base': base}, title),
  );

  /// A `series` view (starts empty; use `push`).
  SeriesView series(String id, {Object? title}) =>
      SeriesView(emitter, _declare(id, 'series', () => {'series': {}}, title));

  /// A `text` view.
  TextView text(String id, Object? text, {Object? title}) =>
      TextView(emitter, _declare(id, 'text', () => {'text': '$text'}, title));

  /// A custom-kind view (see `adv-viz-custom`). [data], if given, is the first snapshot.
  CustomView custom(
    String kind,
    String id, {
    Map<String, Object?>? props,
    Object? data,
    Object? title,
  }) {
    if (!viz) return CustomView(emitter, null);
    final s = emitter.declare(id, kind, data, hasData: data != null);
    if (s != null) {
      if (title != null) s.title = '$title';
      if (props != null && props.isNotEmpty) s.props = {...props};
    }
    return CustomView(emitter, s);
  }

  /// The handle of a declared view [id] (typed by its kind), or null.
  View? findView(String id) {
    final s = emitter.slot(id);
    if (s == null) return null;
    return switch (s.kind) {
      'grid' => GridView(emitter, s),
      'array' => ArrayView(emitter, s),
      'map' => MapView(emitter, s),
      'tree' => TreeView(emitter, s),
      'graph' => GraphView(emitter, s),
      'code' => CodeView(emitter, s),
      'memory' => MemoryView(emitter, s),
      'series' => SeriesView(emitter, s),
      'text' => TextView(emitter, s),
      _ => CustomView(emitter, s),
    };
  }

  /// Writes a raw protocol message map (ndjson only, no gating).
  void send(Map<String, Object?> msg) => emitter.send(msg);
}
