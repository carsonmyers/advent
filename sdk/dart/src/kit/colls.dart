// Collections (sdk/spec/KIT.md section 2): Counter, DefaultMap, Interval, IntervalSet,
// UnionFind, plus Heap (a binary heap; dart:core has no priority queue).

import 'dart:collection';

/// Natural order for [Counter.mostCommon] and [topoSort]: `Comparable`s compare themselves,
/// anything else (or mismatched types) compares by `toString()`.
int compareNatural(Object? a, Object? b) {
  if (a is Comparable && b is Comparable) {
    try {
      return a.compareTo(b);
    } on TypeError {
      // mismatched types: fall through
    }
  }
  return '$a'.compareTo('$b');
}

/// Counts of keys. `c[k]` is 0 for a missing key.
class Counter<K> extends MapBase<K, int> {
  final Map<K, int> _m = HashMap<K, int>();

  Counter([Iterable<K> items = const []]) {
    addItems(items);
  }

  /// Adds [n] to the count of [k].
  void add(K k, [int n = 1]) => _m[k] = (_m[k] ?? 0) + n;

  /// Counts every item.
  void addItems(Iterable<K> items) {
    for (final k in items) {
      add(k);
    }
  }

  /// The count of [k] (0 if absent).
  int get(K k) => _m[k] ?? 0;

  /// The sum of all counts.
  int get total => _m.values.fold(0, (a, b) => a + b);

  /// `(key, count)` pairs by count descending, then key ascending (natural order); the first
  /// [n] only when given.
  List<(K, int)> mostCommon([int? n]) {
    final items = [for (final e in _m.entries) (e.key, e.value)];
    items.sort((a, b) => a.$2 != b.$2 ? b.$2.compareTo(a.$2) : compareNatural(a.$1, b.$1));
    return n == null || n >= items.length ? items : items.sublist(0, n);
  }

  @override
  int operator [](Object? key) => _m[key] ?? 0;

  @override
  void operator []=(K key, int value) => _m[key] = value;

  @override
  void clear() => _m.clear();

  @override
  Iterable<K> get keys => _m.keys;

  @override
  int? remove(Object? key) => _m.remove(key);

  @override
  int get length => _m.length;

  @override
  bool containsKey(Object? key) => _m.containsKey(key);
}

/// A map that creates missing values with [factory] on first read:
/// `final adj = DefaultMap<String, List<String>>(() => []); adj['a'].add('b');`
class DefaultMap<K, V> extends MapBase<K, V> {
  final Map<K, V> _m = HashMap<K, V>();
  final V Function() factory;

  DefaultMap(this.factory);

  /// Returns the value of [key], inserting `factory()` first if it is missing.
  @override
  V operator [](Object? key) {
    final k = key as K;
    final v = _m[k];
    if (v != null || _m.containsKey(k)) return v as V;
    return _m[k] = factory();
  }

  /// The value of [key] or null, without inserting.
  V? peek(K key) => _m[key];

  @override
  void operator []=(K key, V value) => _m[key] = value;

  @override
  void clear() => _m.clear();

  @override
  Iterable<K> get keys => _m.keys;

  @override
  V? remove(Object? key) => _m.remove(key);

  @override
  int get length => _m.length;

  @override
  bool containsKey(Object? key) => _m.containsKey(key);
}

/// An inclusive integer interval `[lo, hi]`.
final class Interval implements Comparable<Interval> {
  final int lo;
  final int hi;

  const Interval(this.lo, this.hi);

  /// `hi - lo + 1` (<= 0 for an empty interval).
  int get length => hi - lo + 1;

  /// Same as [length] (the spec's name).
  int len() => hi - lo + 1;

  bool get isEmpty => hi < lo;

  bool contains(int x) => lo <= x && x <= hi;

  /// True if [o] lies entirely inside this interval.
  bool covers(Interval o) => lo <= o.lo && o.hi <= hi;

  /// The overlap, or null.
  Interval? intersect(Interval o) {
    final l = lo > o.lo ? lo : o.lo;
    final h = hi < o.hi ? hi : o.hi;
    return l <= h ? Interval(l, h) : null;
  }

  bool overlaps(Interval o) => lo <= o.hi && o.lo <= hi;

  /// Sorted, with overlapping **or adjacent** intervals coalesced; empty ones dropped.
  static List<Interval> merge(Iterable<Interval> intervals) {
    final ivs = intervals.where((i) => i.hi >= i.lo).toList()..sort();
    final out = <Interval>[];
    for (final i in ivs) {
      if (out.isNotEmpty && i.lo <= out.last.hi + 1) {
        if (i.hi > out.last.hi) out.last = Interval(out.last.lo, i.hi);
      } else {
        out.add(i);
      }
    }
    return out;
  }

  @override
  int compareTo(Interval o) => lo != o.lo ? lo.compareTo(o.lo) : hi.compareTo(o.hi);

  @override
  bool operator ==(Object o) => o is Interval && o.lo == lo && o.hi == hi;

  @override
  int get hashCode => Object.hash(lo, hi);

  List<int> toJson() => [lo, hi];

  @override
  String toString() => '[$lo, $hi]';
}

/// A set of integers stored as sorted, disjoint, non-adjacent inclusive intervals.
class IntervalSet {
  List<Interval> _ivs;

  IntervalSet([Iterable<Interval> intervals = const []]) : _ivs = Interval.merge(intervals);

  /// A copy of the intervals, sorted.
  List<Interval> get intervals => List.of(_ivs);

  /// Adds every integer in `[lo, hi]`.
  void add(int lo, int hi) {
    if (hi < lo) return;
    // first interval that could touch [lo, hi]: its hi >= lo - 1
    var a = 0, b = _ivs.length;
    while (a < b) {
      final m = (a + b) >> 1;
      if (_ivs[m].hi < lo - 1) {
        a = m + 1;
      } else {
        b = m;
      }
    }
    var l = lo, h = hi, j = a;
    while (j < _ivs.length && _ivs[j].lo <= h + 1) {
      if (_ivs[j].lo < l) l = _ivs[j].lo;
      if (_ivs[j].hi > h) h = _ivs[j].hi;
      j++;
    }
    _ivs.replaceRange(a, j, [Interval(l, h)]);
  }

  void addInterval(Interval iv) => add(iv.lo, iv.hi);

  /// Removes every integer in `[lo, hi]`.
  void remove(int lo, int hi) {
    final out = <Interval>[];
    for (final iv in _ivs) {
      if (iv.hi < lo || iv.lo > hi) {
        out.add(iv);
        continue;
      }
      if (iv.lo < lo) out.add(Interval(iv.lo, lo - 1));
      if (iv.hi > hi) out.add(Interval(hi + 1, iv.hi));
    }
    _ivs = out;
  }

  /// The number of integers in the set.
  int total() => _ivs.fold(0, (s, iv) => s + iv.hi - iv.lo + 1);

  bool contains(int x) {
    var a = 0, b = _ivs.length;
    while (a < b) {
      final m = (a + b) >> 1;
      if (_ivs[m].lo <= x) {
        a = m + 1;
      } else {
        b = m;
      }
    }
    return a > 0 && _ivs[a - 1].hi >= x;
  }

  /// The number of intervals (use [total] for the number of integers).
  int get length => _ivs.length;

  @override
  String toString() => 'IntervalSet($_ivs)';
}

/// Disjoint sets over `0..n-1` with union by size and path halving.
class UnionFind {
  final List<int> _parent;
  final List<int> _size;
  int _groups;

  UnionFind(int n) : _parent = List.generate(n, (i) => i), _size = List.filled(n, 1), _groups = n;

  int find(int x) {
    final p = _parent;
    while (p[x] != x) {
      p[x] = p[p[x]];
      x = p[x];
    }
    return x;
  }

  /// Merges the groups of [a] and [b]; true if they were separate.
  bool union(int a, int b) {
    var ra = find(a), rb = find(b);
    if (ra == rb) return false;
    if (_size[ra] < _size[rb]) (ra, rb) = (rb, ra);
    _parent[rb] = ra;
    _size[ra] += _size[rb];
    _groups--;
    return true;
  }

  bool same(int a, int b) => find(a) == find(b);

  /// The size of [x]'s group.
  int size(int x) => _size[find(x)];

  /// The number of groups.
  int groups() => _groups;

  /// Every group's size, descending.
  List<int> groupSizes() => [
    for (var i = 0; i < _parent.length; i++)
      if (find(i) == i) _size[i],
  ]..sort((a, b) => b.compareTo(a));

  /// The groups as lists of members, in order of their smallest member.
  List<List<int>> members() {
    final by = <int, List<int>>{};
    for (var i = 0; i < _parent.length; i++) {
      (by[find(i)] ??= []).add(i);
    }
    return by.values.toList();
  }
}

/// A binary min-heap ordered by [compare] (natural order by default). Ties pop in no
/// particular order.
class Heap<T> {
  final List<T> _a = [];
  final int Function(T a, T b) _cmp;

  Heap([int Function(T a, T b)? compare]) : _cmp = compare ?? compareNatural;

  int get length => _a.length;
  bool get isEmpty => _a.isEmpty;
  bool get isNotEmpty => _a.isNotEmpty;

  /// The smallest item (throws [StateError] if empty).
  T get first => _a.isEmpty ? throw StateError('empty heap') : _a[0];

  void push(T v) {
    final a = _a..add(v);
    var i = a.length - 1;
    while (i > 0) {
      final p = (i - 1) >> 1;
      if (_cmp(v, a[p]) >= 0) break;
      a[i] = a[p];
      i = p;
    }
    a[i] = v;
  }

  /// Removes and returns the smallest item (throws [StateError] if empty).
  T pop() {
    final a = _a;
    if (a.isEmpty) throw StateError('empty heap');
    final top = a[0];
    final last = a.removeLast();
    if (a.isNotEmpty) {
      final n = a.length;
      var i = 0;
      while (true) {
        var c = 2 * i + 1;
        if (c >= n) break;
        if (c + 1 < n && _cmp(a[c + 1], a[c]) < 0) c++;
        if (_cmp(a[c], last) >= 0) break;
        a[i] = a[c];
        i = c;
      }
      a[i] = last;
    }
    return top;
  }

  void clear() => _a.clear();
}
