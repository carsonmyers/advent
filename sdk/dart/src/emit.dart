// The output side of the SDK: one shared [Emitter] per run.
//
// Output rules (as in sdk/python/adv/_emit.py, minus views until tier 2):
//
// * Every message is one compact JSON line, non-ASCII written as UTF-8 bytes (never through
//   `stdout.encoding`, which is the ANSI code page on Windows consoles).
// * Output is buffered and written at most every 50 ms when a message completes, and always at
//   the end (answer/error), never per line.
// * Gating: `log`/`progress`/`value` at verbosity >= 1; `frame`/`layout` at >= 2 (ndjson only).
//   In plain format, logs go to stderr (with a `[level] ` prefix) and only the answer goes to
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

/// Shared output handle of a run.
class Emitter {
  final int verbosity;
  final bool ndjson;
  final bool viewsOn;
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

  Emitter(this.verbosity, this.ndjson, {ByteSink? out, ByteSink? err})
    : viewsOn = ndjson && verbosity >= 2,
      _out = out ?? _stdoutSink,
      _err = err ?? _stderrSink;

  // -- low level

  void _write(String s) {
    if (!broken) _buf.write(s);
  }

  /// Writes the buffered output now.
  void flush() {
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

  void _maybeFlush() {
    if (_clock.elapsedMilliseconds - _lastFlush >= flushIntervalMs || _buf.length > 1 << 16) {
      flush();
    }
  }

  void writeMsg(Map<String, Object?> msg) {
    if (broken) return;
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

  /// End of the part: send the last suppressed progress message.
  void finish() {
    final m = _pendingProgress;
    if (m != null) {
      _pendingProgress = null;
      writeMsg(m);
    }
  }

  void answer(String value) {
    if (ndjson) {
      writeMsg({r'$adv': 'answer', 'value': value});
    } else {
      _write('$value\n');
    }
    flush();
  }

  void error(String msg) {
    if (ndjson) writeMsg({r'$adv': 'error', 'msg': msg});
    flush();
    writeErr('error: $msg\n');
  }
}
