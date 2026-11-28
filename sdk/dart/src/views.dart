// View handles: one typed method per op of crates/adv-protocol/src/views.rs (a port of
// sdk/python/adv/_views.py).
//
// Handles are created through [Ctx] (`ctx.grid(..)`, `ctx.array(..)`, ...). Below verbosity 2
// (or in plain format) the handle is *disabled*: it has no slot, and every method returns after
// one null check, so solutions can call view methods unconditionally.
//
// Builders (`title`, `prop`, `palette`, `sorted`, `directed`, `radix`, ...) return the handle,
// so they chain: `ctx.grid('map', rows).title('Map').palette({'#': '#666666'})`.
//
// Points are kit `Point`s, `(x, y)` records, `[x, y]` lists or `dart:math` `Point`s.

import 'dart:math' as math;

import 'emit.dart';
import 'kit/geom.dart';

List<int> _xy(Object? p) => switch (p) {
  Point(:final x, :final y) => [x, y],
  (int x, int y) => [x, y],
  [int x, int y] => [x, y],
  math.Point(:final num x, :final num y) => [x.toInt(), y.toInt()],
  _ => throw ArgumentError.value(p, 'point', 'expected (x, y), [x, y] or Point'),
};

String _str(Object? v) => v is String ? v : '$v';

Map<String, Object?> _clear(String? style) =>
    style == null ? {'op': 'clear_highlight'} : {'op': 'clear_highlight', 'style': style};

/// Common handle behavior: [enabled], [id], [kind], [title], [prop], [clearHighlight].
/// `V` is the concrete handle type, so builders keep it when chained.
abstract class View<V extends View<V>> {
  final Emitter? _em;
  final Slot? _s;

  View(this._em, this._s);

  V get _self => this as V;

  /// True when the view is shown (ndjson, verbosity >= 2).
  bool get enabled => _s != null;

  String? get id => _s?.id;
  String? get kind => _s?.kind;

  V title(Object title) {
    final s = _s;
    if (s != null) {
      s.title = _str(title);
      _em!.setMeta(s);
    }
    return _self;
  }

  V prop(String key, Object? value) {
    final s = _s;
    if (s != null) {
      (s.props ??= {})[key] = value;
      _em!.setMeta(s);
    }
    return _self;
  }

  void _op(Map<String, Object?> op) {
    final s = _s;
    if (s != null) _em!.op(s, op);
  }

  void _replace(Object? Function() data) {
    final s = _s;
    if (s != null) _em!.replace(s, data());
  }

  /// Clears one style, or every highlight when [style] is null.
  void clearHighlight([String? style]) => _op(_clear(style));

  void clearHighlights() => _op(_clear(null));
}

// ---------------------------------------------------------------------------------------- text

class TextView extends View<TextView> {
  TextView(super.em, super.s);

  void set(Object? text) => _op({'op': 'set', 'text': _str(text)});
  void append(Object? text) => _op({'op': 'append', 'text': _str(text)});
  void snapshot(Object? text) => _replace(() => {'text': _str(text)});
}

// ---------------------------------------------------------------------------------------- grid

/// Normalizes grid rows (a String with newlines, a list of Strings (one char per cell), or a
/// list of cell lists) to cells.
List<List<String>> gridCells(Object? rows) {
  if (rows == null) return [];
  if (rows is String) {
    final ls = rows.split('\n');
    if (ls.isNotEmpty && ls.last.isEmpty) ls.removeLast();
    return [for (final l in ls) (l.endsWith('\r') ? l.substring(0, l.length - 1) : l).split('')];
  }
  return [
    for (final r in rows as Iterable)
      if (r is String) r.split('') else [for (final v in r as Iterable) _str(v)],
  ];
}

/// Snapshot data of a grid: `{"rows": [...]}` when every cell is one character, else
/// `{"cells": [[...]]}`. Short rows are padded with spaces.
Map<String, Object?> gridData(List<List<String>> cells) {
  final w = cells.fold(0, (m, r) => r.length > m ? r.length : m);
  final padded = [
    for (final r in cells) r.length < w ? [...r, ...List.filled(w - r.length, ' ')] : r,
  ];
  if (padded.every((r) => r.every((c) => c.length == 1))) {
    return {
      'rows': [for (final r in padded) r.join()],
    };
  }
  return {'cells': padded};
}

/// `grid` view. Coordinates are `x` = column, `y` = row.
class GridView extends View<GridView> {
  GridView(super.em, super.s);

  /// Cell value -> style or `#rrggbb`: `{'#': '#555555', 'O': 'good'}`.
  GridView palette(Map<Object?, Object?> palette) =>
      prop('palette', {for (final e in palette.entries) _str(e.key): _str(e.value)});

  GridView cellWidth(int w) => prop('cell_width', w);
  GridView rulers([bool on = true]) => prop('rulers', on);

  /// Sets cell ([x], [y]) to [v] (stringified).
  void set(int x, int y, Object? v) {
    final s = _s;
    if (s != null) _em!.opJson(s, '{"op":"set","x":$x,"y":$y,"v":${encode(_str(v))}}');
  }

  /// [set] with a point (`(x, y)`, `[x, y]` or `Point`).
  void setAt(Object p, Object? v) {
    if (_s == null) return;
    final xy = _xy(p);
    set(xy[0], xy[1], v);
  }

  /// Sets many cells: `(x, y, v)` records, `[x, y, v]` lists or `((x, y), v)` records.
  void setMany(Iterable<Object?> cells) {
    if (_s == null) return;
    final out = <List<Object?>>[];
    for (final c in cells) {
      switch (c) {
        case (int x, int y, Object? v):
          out.add([x, y, _str(v)]);
        case (Object p, Object? v):
          final xy = _xy(p);
          out.add([xy[0], xy[1], _str(v)]);
        case [int x, int y, Object? v]:
          out.add([x, y, _str(v)]);
        default:
          throw ArgumentError.value(c, 'cell', 'expected (x, y, v), [x, y, v] or ((x, y), v)');
      }
    }
    _op({'op': 'set_many', 'cells': out});
  }

  void fill(Object? v) => _op({'op': 'fill', 'v': _str(v)});

  void resize(int width, int height, {Object? fill}) =>
      _op({'op': 'resize', 'width': width, 'height': height, if (fill != null) 'fill': _str(fill)});

  /// Highlights [cells] (points) with [style] until cleared.
  void highlight(Iterable<Object?> cells, String style) {
    if (_s == null) return;
    _op({
      'op': 'highlight',
      'cells': [for (final p in cells) _xy(p)],
      'style': style,
    });
  }

  /// A text marker on cell ([x], [y]).
  void marker(int x, int y, Object? label, {String? style}) => _op({
    'op': 'marker',
    'x': x,
    'y': y,
    'label': _str(label),
    if (style != null) 'style': style,
  });

  /// [marker] with a point.
  void markerAt(Object p, Object? label, {String? style}) {
    if (_s == null) return;
    final xy = _xy(p);
    marker(xy[0], xy[1], label, style: style);
  }

  void clearMarkers() => _op({'op': 'clear_markers'});

  /// Replaces the whole grid (same shapes as `ctx.grid`).
  void snapshot(Object? rows) => _replace(() => gridData(gridCells(rows)));
}

// --------------------------------------------------------------------------------------- array

class ArrayView extends View<ArrayView> {
  ArrayView(super.em, super.s);

  void set(int i, Object? v) => _op({'op': 'set', 'i': i, 'v': v});
  void push(Object? v) => _op({'op': 'push', 'v': v});
  void pop() => _op({'op': 'pop'});
  void insert(int i, Object? v) => _op({'op': 'insert', 'i': i, 'v': v});
  void remove(int i) => _op({'op': 'remove', 'i': i});
  void swap(int i, int j) => _op({'op': 'swap', 'i': i, 'j': j});

  /// Named index pointer (`lo`, `hi`); `i == null` removes it.
  void pointer(String name, int? i) => _op({'op': 'pointer', 'name': name, 'i': i});

  void highlight(Iterable<int> indices, String style) {
    if (_s == null) return;
    _op({'op': 'highlight', 'indices': indices.toList(), 'style': style});
  }

  void snapshot(Iterable<Object?> items) => _replace(() => {'items': items.toList()});
}

// ----------------------------------------------------------------------------------------- map

/// Normalizes map entries (a Map, or `(k, v)` records / `[k, v]` lists / `MapEntry`s) to
/// `[key, value]` pairs with string keys.
List<List<Object?>> mapEntries(Object? entries) {
  if (entries == null) return [];
  if (entries is Map) {
    return [
      for (final e in entries.entries) [_str(e.key), e.value],
    ];
  }
  return [
    for (final e in entries as Iterable)
      switch (e) {
        (Object? k, Object? v) => [_str(k), v],
        [Object? k, Object? v] => [_str(k), v],
        MapEntry(:final key, :final value) => [_str(key), value],
        _ => throw ArgumentError.value(e, 'entry', 'expected (k, v), [k, v] or MapEntry'),
      },
  ];
}

/// `map` view (also good for registers). Keys are stringified.
class MapView extends View<MapView> {
  MapView(super.em, super.s);

  MapView sorted([bool on = true]) => prop('sorted', on);

  void set(Object? k, Object? v) => _op({'op': 'set', 'k': _str(k), 'v': v});
  void operator []=(Object? k, Object? v) => set(k, v);
  void delete(Object? k) => _op({'op': 'del', 'k': _str(k)});
  void clear() => _op({'op': 'clear'});

  /// Sets every entry (same shapes as [snapshot]).
  void update(Object? entries) {
    if (_s == null) return;
    for (final e in mapEntries(entries)) {
      set(e[0], e[1]);
    }
  }

  void highlight(Iterable<Object?> keys, String style) {
    if (_s == null) return;
    _op({
      'op': 'highlight',
      'keys': [for (final k in keys) _str(k)],
      'style': style,
    });
  }

  /// [entries]: a Map, or `(k, v)` records / `[k, v]` lists / `MapEntry`s.
  void snapshot(Object? entries) => _replace(() => {'entries': mapEntries(entries)});
}

// ---------------------------------------------------------------------------------------- tree

Map<String, Object?> _treeNode(Object? id, Object? label, Object? parent) => {
  'id': _str(id),
  'label': _str(label ?? id),
  if (parent != null) 'parent': _str(parent),
};

/// Normalizes tree nodes: maps `{'id', 'label'?, 'parent'?}`, `(id, label)` /
/// `(id, label, parent)` records, or lists of the same shape.
List<Map<String, Object?>> treeNodes(Iterable<Object?>? nodes) => [
  for (final n in nodes ?? const [])
    switch (n) {
      Map m => _treeNode(m['id'], m['label'], m['parent']),
      (Object? id, Object? label) => _treeNode(id, label, null),
      (Object? id, Object? label, Object? parent) => _treeNode(id, label, parent),
      [Object? id, Object? label] => _treeNode(id, label, null),
      [Object? id, Object? label, Object? parent] => _treeNode(id, label, parent),
      _ => throw ArgumentError.value(n, 'node', 'expected a map, (id, label[, parent]) or list'),
    },
];

class TreeView extends View<TreeView> {
  TreeView(super.em, super.s);

  void addNode(Object id, {Object? label, Object? parent}) =>
      _op({'op': 'add_node', ..._treeNode(id, label, parent)});

  void setLabel(Object id, Object? label) =>
      _op({'op': 'set_label', 'id': _str(id), 'label': _str(label)});

  /// Removes the node and its subtree.
  void remove(Object id) => _op({'op': 'remove', 'id': _str(id)});

  void highlight(Iterable<Object?> ids, String style) {
    if (_s == null) return;
    _op({
      'op': 'highlight',
      'ids': [for (final i in ids) _str(i)],
      'style': style,
    });
  }

  /// [nodes]: maps `{'id', 'label', 'parent'?}` or `(id, label[, parent])` records.
  void snapshot(Iterable<Object?> nodes) => _replace(() => {'nodes': treeNodes(nodes)});
}

// --------------------------------------------------------------------------------------- graph

Map<String, Object?> _graphNode(Object? id, {Object? label, num? x, num? y}) => {
  'id': _str(id),
  if (label != null) 'label': _str(label),
  if (x != null) 'x': x.toDouble(),
  if (y != null) 'y': y.toDouble(),
};

Map<String, Object?> _graphEdge(Object? from, Object? to, [Object? label]) => {
  'from': _str(from),
  'to': _str(to),
  if (label != null) 'label': _str(label),
};

List<String> _edge(Object? e) => switch (e) {
  (Object? a, Object? b) => [_str(a), _str(b)],
  [Object? a, Object? b] => [_str(a), _str(b)],
  _ => throw ArgumentError.value(e, 'edge', 'expected (from, to) or [from, to]'),
};

class GraphView extends View<GraphView> {
  GraphView(super.em, super.s);

  GraphView directed([bool on = true]) => prop('directed', on);

  void addNode(Object id, {Object? label, num? x, num? y}) =>
      _op({'op': 'add_node', 'node': _graphNode(id, label: label, x: x, y: y)});

  void addEdge(Object from, Object to, {Object? label}) =>
      _op({'op': 'add_edge', 'edge': _graphEdge(from, to, label)});

  /// Also removes incident edges.
  void removeNode(Object id) => _op({'op': 'remove_node', 'id': _str(id)});

  void removeEdge(Object from, Object to) =>
      _op({'op': 'remove_edge', 'from': _str(from), 'to': _str(to)});

  void setLabel(Object id, Object? label) =>
      _op({'op': 'set_label', 'id': _str(id), 'label': _str(label)});

  /// Highlights [nodes] (ids) and [edges] (`(from, to)` records or `[from, to]` lists).
  void highlight({
    Iterable<Object?> nodes = const [],
    Iterable<Object?> edges = const [],
    String style = 'current',
  }) {
    if (_s == null) return;
    _op({
      'op': 'highlight',
      'nodes': [for (final n in nodes) _str(n)],
      'edges': [for (final e in edges) _edge(e)],
      'style': style,
    });
  }

  void highlightNodes(Iterable<Object?> nodes, String style) =>
      highlight(nodes: nodes, style: style);

  void highlightEdges(Iterable<Object?> edges, String style) =>
      highlight(edges: edges, style: style);

  /// [nodes]: ids, `(id, label)` records or maps `{'id', 'label'?, 'x'?, 'y'?}`; [edges]:
  /// `(from, to)` / `(from, to, label)` records, lists, or maps `{'from', 'to', 'label'?}`.
  void snapshot({Iterable<Object?> nodes = const [], Iterable<Object?> edges = const []}) {
    _replace(
      () => {
        'nodes': [
          for (final n in nodes)
            switch (n) {
              Map m => _graphNode(m['id'], label: m['label'], x: m['x'], y: m['y']),
              (Object? id, Object? label) => _graphNode(id, label: label),
              [Object? id, Object? label] => _graphNode(id, label: label),
              _ => _graphNode(n),
            },
        ],
        'edges': [
          for (final e in edges)
            switch (e) {
              Map m => _graphEdge(m['from'], m['to'], m['label']),
              (Object? a, Object? b) => _graphEdge(a, b),
              (Object? a, Object? b, Object? l) => _graphEdge(a, b, l),
              [Object? a, Object? b] => _graphEdge(a, b),
              [Object? a, Object? b, Object? l] => _graphEdge(a, b, l),
              _ => throw ArgumentError.value(e, 'edge', 'expected (from, to[, label])'),
            },
        ],
      },
    );
  }
}

// ---------------------------------------------------------------------------------------- code

/// `code` view: a listing plus the current line (`pc`), for assembly-style puzzles.
class CodeView extends View<CodeView> {
  CodeView(super.em, super.s);

  void pc(int? line) => _op({'op': 'pc', 'line': line});
  void editLine(int line, Object? text) =>
      _op({'op': 'edit_line', 'line': line, 'text': _str(text)});
  void insertLine(int line, Object? text) =>
      _op({'op': 'insert_line', 'line': line, 'text': _str(text)});
  void deleteLine(int line) => _op({'op': 'delete_line', 'line': line});

  /// Side annotation; empty text removes it.
  void annotate(int line, Object? text) =>
      _op({'op': 'annotate', 'line': line, 'text': _str(text)});

  void highlight(Iterable<int> lines, String style) {
    if (_s == null) return;
    _op({'op': 'highlight', 'lines': lines.toList(), 'style': style});
  }

  void snapshot(Iterable<Object?> lines, {int? pc}) => _replace(() => codeData(lines, pc));
}

Map<String, Object?> codeData(Iterable<Object?> lines, int? pc) => {
  'lines': [for (final l in lines) _str(l)],
  if (pc != null) 'pc': pc,
};

// -------------------------------------------------------------------------------------- memory

class MemoryView extends View<MemoryView> {
  MemoryView(super.em, super.s);

  MemoryView radix(int radix) => prop('radix', radix);
  MemoryView width(int width) => prop('width', width);

  void set(int addr, int v) => _op({'op': 'set', 'addr': addr, 'v': v});
  void operator []=(int addr, int v) => set(addr, v);

  /// Named address pointer (`ip`, `sp`); `addr == null` removes it.
  void pointer(String name, int? addr) => _op({'op': 'pointer', 'name': name, 'addr': addr});

  void highlight(Iterable<int> addrs, String style) {
    if (_s == null) return;
    _op({'op': 'highlight', 'addrs': addrs.toList(), 'style': style});
  }

  void snapshot(Iterable<int> cells, {int base = 0}) =>
      _replace(() => {'cells': cells.toList(), 'base': base});
}

// -------------------------------------------------------------------------------------- series

/// Named numeric series plotted against their index.
class SeriesView extends View<SeriesView> {
  SeriesView(super.em, super.s);

  void push(String name, num v) => _op({'op': 'push', 'name': name, 'v': v.toDouble()});

  /// Clears one series, or all of them when [name] is null.
  void clear([String? name]) => _op({'op': 'clear', if (name != null) 'name': name});

  void clearAll() => clear();

  void snapshot(Map<String, Iterable<num>> series) => _replace(() {
    final keys = series.keys.toList()..sort();
    return {
      'series': {
        for (final k in keys) k: [for (final v in series[k]!) v.toDouble()],
      },
    };
  });
}

// -------------------------------------------------------------------------------------- custom

/// A custom kind (rendered by a plugin, JSON fallback otherwise). Data and ops are opaque.
class CustomView extends View<CustomView> {
  CustomView(super.em, super.s);

  void snapshot(Object? data) => _replace(() => data);

  /// Sends one op (a map with an `op` key).
  void op(Map<String, Object?> op) => _op(op);

  void patch(Map<String, Object?> op) => _op(op);
}
