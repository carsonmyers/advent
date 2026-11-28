// Input shaping (sdk/spec/KIT.md section 1). `parse` / `parseLines` live in kit/parse.dart.

import 'kit/grid.dart';
import 'kit/parse.dart' as p;

/// Splits on `\n`, strips one trailing `\r` per line and drops trailing empty lines.
/// `"a\nb\n"` and `"a\nb"` both give `["a", "b"]`; `""` gives `[]`.
List<String> lines(String text) {
  final out = text.split('\n');
  for (var i = 0; i < out.length; i++) {
    final l = out[i];
    if (l.endsWith('\r')) out[i] = l.substring(0, l.length - 1);
  }
  while (out.isNotEmpty && out.last.isEmpty) {
    out.removeLast();
  }
  return out;
}

/// Splits on runs of blank lines; each block is its lines joined with `\n`. Empty blocks are
/// dropped. [sections] is an alias.
List<String> blocks(String text) {
  final out = <String>[];
  final cur = <String>[];
  for (final l in lines(text)) {
    if (l.isEmpty) {
      if (cur.isNotEmpty) out.add(cur.join('\n'));
      cur.clear();
    } else {
      cur.add(l);
    }
  }
  if (cur.isNotEmpty) out.add(cur.join('\n'));
  return out;
}

/// Alias of [blocks].
List<String> sections(String text) => blocks(text);

final _ws = RegExp(r'\s+');

/// Splits on any whitespace; empty strings dropped.
List<String> words(String text) => text.split(_ws).where((w) => w.isNotEmpty).toList();

/// The Unicode scalar values of [s], one string each (newlines included).
List<String> chars(String s) => s.runes.map(String.fromCharCode).toList();

final _int = RegExp(r'-?\d+');
final _uint = RegExp(r'\d+');
final _alnum = RegExp(r'[\p{L}\p{N}]', unicode: true);

/// Every integer in [text]. A `-` is a sign only at the start or after a non-alphanumeric
/// character: `x=-3` gives -3, `5-8` gives 5, 8, `a-1` gives 1.
List<int> ints(String text) {
  final out = <int>[];
  for (final m in _int.allMatches(text)) {
    var s = m[0]!;
    if (s.startsWith('-') && m.start > 0 && _alnum.hasMatch(text[m.start - 1])) {
      s = s.substring(1);
    }
    out.add(int.parse(s));
  }
  return out;
}

/// Every run of digits in [text] (signs ignored).
List<int> uints(String text) => [for (final m in _uint.allMatches(text)) int.parse(m[0]!)];

final _float = RegExp(r'-?\d+(?:\.\d+)?');

/// Like [ints], but matches `\d+(\.\d+)?` (same sign rule).
List<double> floats(String text) {
  final out = <double>[];
  for (final m in _float.allMatches(text)) {
    var s = m[0]!;
    if (s.startsWith('-') && m.start > 0 && _alnum.hasMatch(text[m.start - 1])) {
      s = s.substring(1);
    }
    out.add(double.parse(s));
  }
  return out;
}

/// [ints] of each of [lines]; empty lines give `[]`.
List<List<int>> intRows(String text) => [for (final l in lines(text)) ints(l)];

/// A [Grid] of single-char strings from [lines]; short rows are padded with `' '`.
Grid<String> grid(String text) => Grid.parse(text);

/// A [Grid] of digit values; non-digits (and padding) become -1.
Grid<int> digitGrid(String text) => Grid.parseWith(text, (c) {
  final d = c.codeUnitAt(0) - 48;
  return d >= 0 && d <= 9 ? d : -1;
});

/// The puzzle input: the raw text plus the input-shaping functions as methods.
class Input {
  /// The input exactly as read from stdin (UTF-8 decoded, BOM removed).
  final String text;
  const Input(this.text);

  List<String> lines() => _lines(text);
  List<String> blocks() => _blocks(text);
  List<String> sections() => _blocks(text);
  List<String> words() => _words(text);
  List<String> chars() => _chars(text);
  List<int> ints() => _ints(text);
  List<int> uints() => _uints(text);
  List<double> floats() => _floats(text);
  List<List<int>> intRows() => _intRows(text);
  Grid<String> grid() => Grid.parse(text);
  Grid<int> digitGrid() => _digitGrid(text);

  /// `parse(pattern, line)` for each line (see the top-level `parse`).
  List<Object?> parseLines(String pattern) => p.parseLines(pattern, text);

  /// `parse(pattern, text)` on the whole input (a trailing newline is dropped first).
  Object? parse(String pattern) =>
      p.parse(pattern, text.endsWith('\n') ? _lines(text).join('\n') : text);

  @override
  String toString() => text;
}

// Top-level aliases so the methods above can call the functions they shadow.
const _lines = lines;
const _blocks = blocks;
const _words = words;
const _chars = chars;
const _ints = ints;
const _uints = uints;
const _intRows = intRows;
const _floats = floats;
const _digitGrid = digitGrid;
