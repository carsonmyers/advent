// How a solution is invoked: flags with `ADV_*` env fallback.
//
// A port of crates/adv-protocol/src/invocation.rs (via sdk/python/adv/_invocation.py):
//
// * `--flag value` or `--flag=value`; the last occurrence wins; a trailing `--flag` with no
//   value counts as absent; unknown flags are ignored.
// * `ADV_<FLAG>` is the fallback; flags win.
// * `--year`/`--day` default to 0 (unknown, for manual runs), `--part` to 1, `--verbosity` to 0,
//   `--format` to `plain`, `--input` to `real`, `--event` to `aoc`.

import 'dart:io' show Platform;

/// A flag has an invalid value (exit code 2).
class InvocationError implements Exception {
  final String flag;
  final String value;
  InvocationError(this.flag, this.value);

  @override
  String toString() => 'invalid value "$value" for --$flag';
}

/// The parsed command line of a solution run.
class Invocation {
  String event;
  int year;
  int day;
  int part;
  int verbosity;

  /// `plain` or `ndjson`.
  String format;

  /// `real` or `sample`.
  String input;

  Invocation({
    this.event = 'aoc',
    this.year = 0,
    this.day = 0,
    this.part = 1,
    this.verbosity = 0,
    this.format = 'plain',
    this.input = 'real',
  });

  bool get ndjson => format == 'ndjson';

  List<String> toArgs() => [
    '--event', event, '--year', '$year', '--day', '$day', '--part', '$part', //
    '--verbosity', '$verbosity', '--format', format, '--input', input,
  ];

  Map<String, String> toEnv() => {
    'ADV_EVENT': event,
    'ADV_YEAR': '$year',
    'ADV_DAY': '$day',
    'ADV_PART': '$part',
    'ADV_VERBOSITY': '$verbosity',
    'ADV_FORMAT': format,
    'ADV_INPUT': input,
  };

  /// Parses [args] (without the program name), falling back to [env] (default: the process
  /// environment) for flags that are absent. Throws [InvocationError] on a bad value.
  static Invocation parse(List<String> args, [Map<String, String>? env]) {
    env ??= Platform.environment;

    String? get(String flag) {
      final long = '--$flag';
      final eq = '$long=';
      String? found;
      for (var i = 0; i < args.length; i++) {
        final a = args[i];
        if (a == long) {
          found = i + 1 < args.length ? args[i + 1] : null;
          i++;
        } else if (a.startsWith(eq)) {
          found = a.substring(eq.length);
        }
      }
      return found ?? env!['ADV_${flag.toUpperCase()}'];
    }

    final inv = Invocation();
    String? v;
    if ((v = get('year')) != null) inv.year = _num('year', v!, 0xFFFFFFFF);
    if ((v = get('day')) != null) inv.day = _num('day', v!, 0xFFFFFFFF);
    if ((v = get('part')) != null) inv.part = _num('part', v!, 255);
    if ((v = get('verbosity')) != null) inv.verbosity = _num('verbosity', v!, 255);
    if ((v = get('format')) != null) {
      if (v != 'plain' && v != 'ndjson') throw InvocationError('format', v!);
      inv.format = v!;
    }
    if ((v = get('input')) != null) {
      if (v != 'real' && v != 'sample') throw InvocationError('input', v!);
      inv.input = v!;
    }
    if ((v = get('event')) != null) inv.event = v!;
    return inv;
  }
}

final _digits = RegExp(r'^[0-9]+$');

// Rust's `str::parse::<uN>`: an optional leading '+' and ASCII digits only (after trimming).
int _num(String flag, String v, int hi) {
  var s = v.trim();
  if (s.startsWith('+')) s = s.substring(1);
  if (!_digits.hasMatch(s)) throw InvocationError(flag, v);
  s = s.replaceFirst(RegExp(r'^0+(?=.)'), '');
  final n = s.length > 12 ? null : int.parse(s);
  if (n == null || n > hi) throw InvocationError(flag, v);
  return n;
}
