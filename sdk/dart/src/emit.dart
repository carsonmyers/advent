// The output side of the SDK: one shared [Emitter] per run, plus the view slots.
//
// Output rules (as in sdk/python/adv/_emit.py, but T2 *lite*: no per-kind shadows):
//
// * Every message is one compact JSON line, non-ASCII written as UTF-8 bytes (never through
//   `stdout.encoding`, which is the ANSI code page on Windows consoles).
// * Output is buffered and written at most every 50 ms when a message completes, and always at
//   the end (answer/error), never per line.
// * Consecutive patch ops for the same view are coalesced into one `patch` line (up to 1024
//   ops). Any other message closes the open line first, so the order is exact.
// * Gating: `log`/`progress`/`value` at verbosity >= 1; `view`/`snapshot`/`patch`/`frame`/
//   `layout` at >= 2 (ndjson only). Lite: there are no shadows, so verbosity 2 sends every patch
//   exactly like verbosity 3 (adv replays patch streams correctly at every level).
// * Views are declared lazily: the `view` + initial `snapshot` lines are written right before
//   the next output, so builder calls (`title`, `palette`) are free. A title/prop change after
//   the view was written re-declares it with its last explicit snapshot (lite keeps no mirror of
//   the ops applied since).
// * In plain format, logs go to stderr (with a `[level] ` prefix) and only the answer goes to
//   stdout.
// * Progress is throttled to one message per 20 ms; the last suppressed one is sent at the end,
//   and `done >= total` always goes out.
// * I/O errors (the companion closed the pipe) are swallowed and output stops.

import 'dart:convert';
import 'dart:io';

const protocolVersion = 1;
const sdkVersion = '0.1.0';
const flushIntervalMs = 50;
const progressIntervalMs = 20;
const maxOpsPerLine = 1024;

Object? _toEncodable(Object? o) {
  if (o is Set) return o.toList();
  if (o is Iterable) return o.toList();
  if (o is BigInt) return o.toString();
  if (o is Record) return o.toString();
  try {
    return (o as dynamic).toJson();
  } on NoSuchMethodError {
    return o.toString();
  }
}

const _encoder = JsonEncoder(_toEncodable);

/// Compact one-line JSON for [value] (`{"$adv":"answer","value":"7"}`). Values JSON can't hold
/// (NaN, infinities, objects without `toJson`) are written as their `toString()`.
String encode(Object? value) {
  try {
    return _encoder.convert(value);
  } on JsonUnsupportedObjectError {
    return _encoder.convert(value.toString());
  }
}

/// Something bytes can be written to (stdout, stderr, or a test buffer).
typedef ByteSink = void Function(List<int> bytes);

void _stdoutSink(List<int> b) => stdout.add(b);
void _stderrSink(List<int> b) => stderr.add(b);

const _levelPrefix = {
  'info': '',
  'trace': '[trace] ',
  'debug': '[debug] ',
  'warn': '[warn] ',
  'error': '[error] ',
};

/// One declared view: its metadata and last explicit snapshot (no mirror of later ops).
class Slot {
  final String id;
  final String kind;
  String? title;
  Map<String, Object?>? props;

  /// The snapshot sent with the declaration (null with [hasData] false: no snapshot).
  Object? data;
  bool hasData;
  bool declared = false;
  final String idJson;
  final String prefix;

  Slot(this.id, this.kind, this.data, this.hasData)
    : idJson = encode(id),
      prefix = '{"\$adv":"patch","id":${encode(id)},"ops":[';
}

/// Shared output handle of a run.
class Emitter {
  final int verbosity;
  final bool ndjson;

  /// Views, snapshots, frames and layout are sent (ndjson, verbosity >= 2).
  final bool viewsOn;

  /// Every patch is sent. Always equal to [viewsOn] in this lite SDK (no shadows).
  final bool patchesOn;
  final ByteSink _out;
  final ByteSink _err;

  /// The `sdk` field of `hello`. Guests built on this SDK may rename themselves.
  String sdkName = 'dart/$sdkVersion';

  final _buf = StringBuffer();
  final _clock = Stopwatch()..start();
  int _lastFlush = 0;
  int? _lastProgress;
  Map<String, Object?>? _pendingProgress;
  bool broken = false;

  final _slots = <Slot>[];
  final _byId = <String, Slot>{};
  bool _pendingDecl = false;
  Slot? _openSlot;
  final _ops = <String>[];

  Emitter(this.verbosity, this.ndjson, {ByteSink? out, ByteSink? err})
    : viewsOn = ndjson && verbosity >= 2,
      patchesOn = ndjson && verbosity >= 2,
      _out = out ?? _stdoutSink,
      _err = err ?? _stderrSink;

  // -- low level

  void _write(String s) {
    if (!broken) _buf.write(s);
  }

  void _flushNow() {
    _lastFlush = _clock.elapsedMilliseconds;
    if (_buf.isEmpty) return;
    final s = _buf.toString();
    _buf.clear();
    if (broken) return;
    try {
      _out(utf8.encode(s));
    } catch (_) {
      broken = true;
    }
  }

  /// Closes the open patch line and writes the buffered output now.
  void flush() {
    _closePatch();
    _flushNow();
  }

  void _maybeFlush() {
    if (_clock.elapsedMilliseconds - _lastFlush >= flushIntervalMs || _buf.length > 1 << 16) {
      _flushNow();
    }
  }

  void _closePatch() {
    final s = _openSlot;
    if (s == null) return;
    _openSlot = null;
    _write('${s.prefix}${_ops.join(',')}]}\n');
    _ops.clear();
  }

  void _begin() {
    _closePatch();
    if (_pendingDecl) _declarePending();
  }

  void writeMsg(Map<String, Object?> msg) {
    if (broken) return;
    _begin();
    _write('${encode(msg)}\n');
    _maybeFlush();
  }

  /// Writes [s] to stderr as UTF-8 (errors ignored).
  void writeErr(String s) {
    try {
      _err(utf8.encode(s));
    } catch (_) {}
  }

  // -- messages

  void hello() {
    if (ndjson) writeMsg({r'$adv': 'hello', 'protocol': protocolVersion, 'sdk': sdkName});
  }

  /// Writes a raw protocol message (ndjson only, no gating).
  void send(Map<String, Object?> msg) {
    if (ndjson) writeMsg(msg);
  }

  void log(String level, String msg) {
    if (verbosity < 1) return;
    if (ndjson) {
      writeMsg({r'$adv': 'log', 'level': level, 'msg': msg});
    } else {
      writeErr('${_levelPrefix[level] ?? ''}$msg\n');
    }
  }

  void progress(int done, [int? total, String? label]) {
    if (verbosity < 1 || !ndjson) return;
    final m = <String, Object?>{r'$adv': 'progress', 'done': done};
    if (total != null) m['total'] = total;
    if (label != null) m['label'] = label;
    final now = _clock.elapsedMilliseconds;
    final last = total != null && done >= total;
    if (!last && _lastProgress != null && now - _lastProgress! < progressIntervalMs) {
      _pendingProgress = m;
      return;
    }
    _lastProgress = now;
    _pendingProgress = null;
    writeMsg(m);
  }

  void value(String name, Object? value) {
    if (verbosity >= 1 && ndjson) writeMsg({r'$adv': 'value', 'name': name, 'value': value});
  }

  void frame([String? label]) {
    if (!viewsOn) return;
    writeMsg(label == null ? {r'$adv': 'frame'} : {r'$adv': 'frame', 'label': label});
  }

  void layout(Map<String, Object?> root) {
    if (viewsOn) writeMsg({r'$adv': 'layout', 'root': root});
  }

  // -- views

  /// Declares (or re-declares) view [id] with its first snapshot; null when views are off.
  /// [hasData] false: no snapshot is sent with the declaration.
  Slot? declare(String id, String kind, Object? data, {bool hasData = true}) {
    if (!viewsOn) return null;
    final s = Slot(id, kind, data, hasData);
    final old = _byId[id];
    if (old != null) {
      if (identical(_openSlot, old)) _closePatch();
      _slots[_slots.indexOf(old)] = s;
    } else {
      _slots.add(s);
    }
    _byId[id] = s;
    _pendingDecl = true;
    return s;
  }

  /// The slot of a declared view, or null.
  Slot? slot(String id) => _byId[id];

  /// Title/props changed: re-declare (with the last explicit snapshot) before the next output.
  void setMeta(Slot s) {
    if (identical(_openSlot, s)) _closePatch();
    s.declared = false;
    _pendingDecl = true;
  }

  void _declarePending() {
    _pendingDecl = false;
    for (final s in _slots) {
      if (s.declared) continue;
      s.declared = true;
      final m = <String, Object?>{r'$adv': 'view', 'id': s.id, 'kind': s.kind};
      if (s.title != null) m['title'] = s.title;
      final p = s.props;
      if (p != null && p.isNotEmpty) m['props'] = p;
      _write('${encode(m)}\n');
      if (s.hasData) _writeSnapshot(s);
    }
  }

  void _writeSnapshot(Slot s) {
    _write('{"\$adv":"snapshot","id":${s.idJson},"data":${encode(s.data)}}\n');
  }

  /// Sends one op (already JSON-encoded) for [s], coalesced with the open patch line.
  void opJson(Slot s, String op) {
    if (broken) return;
    if (_pendingDecl) {
      _closePatch();
      _declarePending();
    }
    if (!identical(_openSlot, s)) {
      _begin();
      _openSlot = s;
    }
    _ops.add(op);
    if (_ops.length >= maxOpsPerLine) {
      _closePatch();
      _maybeFlush();
    }
  }

  /// Sends one op map for [s].
  void op(Slot s, Map<String, Object?> op) => opJson(s, encode(op));

  /// Replaces the view's whole state (explicit snapshot).
  void replace(Slot s, Object? data) {
    if (identical(_openSlot, s)) _closePatch();
    s.data = data;
    s.hasData = true;
    if (!s.declared) return; // the pending declaration carries the new snapshot
    if (broken) return;
    _begin();
    _writeSnapshot(s);
    _maybeFlush();
  }

  /// End of the part: declare pending views, send the last suppressed progress message.
  void finish() {
    if (viewsOn) _begin();
    final m = _pendingProgress;
    if (m != null) {
      _pendingProgress = null;
      writeMsg(m);
    }
    _closePatch();
  }

  void answer(String value) {
    if (ndjson) {
      writeMsg({r'$adv': 'answer', 'value': value});
    } else {
      _closePatch();
      _write('$value\n');
    }
    _flushNow();
  }

  void error(String msg) {
    if (ndjson) writeMsg({r'$adv': 'error', 'msg': msg});
    _flushNow();
    writeErr('error: $msg\n');
  }
}
