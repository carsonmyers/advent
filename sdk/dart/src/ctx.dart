import 'emit.dart';
import 'invocation.dart';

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

/// Per-run context: logging, progress, watched values and frames.
///
/// Everything is gated on the verbosity: `log`/`progress`/`value` at >= 1, frames and layout at
/// >= 2 (ndjson only). Below the level each call returns after one boolean check, so solutions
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

  /// Writes a raw protocol message map (ndjson only, no gating).
  void send(Map<String, Object?> msg) => emitter.send(msg);
}
