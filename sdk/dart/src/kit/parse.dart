// scanf-style parsing (sdk/spec/KIT.md section 1, `parse` / `parse_lines`).

import '../input.dart' show lines;

/// An invalid [parse] pattern.
class PatternError extends FormatException {
  PatternError(super.message, [super.source]);
}

/// A compiled [parse] pattern; reuse it in hot loops (`final p = ParsePattern('...');
/// p.parse(s)`). (`Pattern` is taken by `dart:core`.)
///
/// Placeholders: `{}` (lazy string), `{:d}` (int), `{:f}` (double), `{:w}` (non-space word),
/// each optionally named (`{x:d}`). `{{` / `}}` are literal braces; all other text is literal,
/// whitespace included. The whole string must match.
class ParsePattern {
  final String source;
  final RegExp _re;
  final List<Object Function(String)> _convs;

  /// The placeholder names, or null when they are unnamed.
  final List<String>? names;

  ParsePattern._(this.source, this._re, this._convs, this.names);

  static final _name = RegExp(r'^\w+$');

  factory ParsePattern(String pattern) {
    final out = StringBuffer('^');
    final lit = StringBuffer();
    final convs = <Object Function(String)>[];
    final names = <String?>[];
    void flush() {
      out.write(RegExp.escape(lit.toString()));
      lit.clear();
    }

    var i = 0;
    final n = pattern.length;
    while (i < n) {
      final c = pattern[i];
      if (c == '{' && pattern.startsWith('{{', i)) {
        lit.write('{');
        i += 2;
      } else if (c == '}' && pattern.startsWith('}}', i)) {
        lit.write('}');
        i += 2;
      } else if (c == '}') {
        throw PatternError("unmatched '}'", pattern);
      } else if (c == '{') {
        final j = pattern.indexOf('}', i + 1);
        if (j < 0) throw PatternError("unclosed '{'", pattern);
        final spec = pattern.substring(i + 1, j);
        final colon = spec.indexOf(':');
        final name = colon < 0 ? spec : spec.substring(0, colon);
        final ty = colon < 0 ? '' : spec.substring(colon + 1);
        if (name.isNotEmpty && !_name.hasMatch(name)) {
          throw PatternError('bad placeholder name "$name"', pattern);
        }
        flush();
        switch (ty) {
          case '':
            out.write('(.*?)');
            convs.add((s) => s);
          case 'd':
            out.write(r'(-?[0-9]+)');
            convs.add(int.parse);
          case 'f':
            out.write(r'(-?[0-9]+(?:\.[0-9]+)?)');
            convs.add(double.parse);
          case 'w':
            out.write(r'(\S+)');
            convs.add((s) => s);
          default:
            throw PatternError('unknown type "$ty" in {$spec}', pattern);
        }
        names.add(name.isEmpty ? null : name);
        i = j + 1;
      } else {
        lit.write(c);
        i++;
      }
    }
    flush();
    out.write(r'$');
    final named = names.where((x) => x != null).length;
    if (named != 0 && named != names.length) {
      throw PatternError('mixes named and unnamed placeholders', pattern);
    }
    return ParsePattern._(
      pattern,
      RegExp(out.toString(), dotAll: true),
      convs,
      named == 0 ? null : names.cast<String>(),
    );
  }

  /// Matches the **whole** string: a `List<Object>` (unnamed placeholders) or a
  /// `Map<String, Object>` (named) of typed values, or null if [s] doesn't match.
  Object? parse(String s) {
    final m = _re.firstMatch(s);
    if (m == null) return null;
    final vals = [for (var i = 0; i < _convs.length; i++) _convs[i](m.group(i + 1)!)];
    final ns = names;
    if (ns == null) return vals;
    return {for (var i = 0; i < ns.length; i++) ns[i]: vals[i]};
  }

  Object? call(String s) => parse(s);

  @override
  String toString() => 'ParsePattern($source)';
}

final _cache = <String, ParsePattern>{};

ParsePattern _compiled(String pattern) {
  final p = _cache[pattern];
  if (p != null) return p;
  if (_cache.length >= 256) _cache.clear();
  return _cache[pattern] = ParsePattern(pattern);
}

/// scanf-style parse; the result is a list (unnamed placeholders), a map (named ones) or null.
/// Destructure it with a pattern:
///
/// ```dart
/// if (parse('{:d},{:d} -> {:d},{:d}', l) case [int x1, int y1, int x2, int y2]) { ... }
/// if (parse('{name:w} can fly {v:d}', l) case {'name': String n, 'v': int v}) { ... }
/// ```
///
/// Placeholders: `{}` lazy string, `{:d}` int, `{:f}` double, `{:w}` non-space word;
/// `{{` / `}}` are literal braces. The whole string must match. Throws [PatternError] for an
/// invalid pattern. Patterns are compiled once and cached.
Object? parse(String pattern, String s) => _compiled(pattern).parse(s);

/// [parse] applied to each of `lines(text)`.
List<Object?> parseLines(String pattern, String text) {
  final p = _compiled(pattern);
  return [for (final l in lines(text)) p.parse(l)];
}
