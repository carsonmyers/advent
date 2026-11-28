// Math, cycles, memoization, combinatorics and binary search (sdk/spec/KIT.md section 3).

import 'dart:collection';

import 'geom.dart';

/// The greatest common divisor (non-negative).
int gcd(int a, int b) => a.gcd(b);

/// The least common multiple of [values] (non-negative; 1 for none, 0 if any is 0).
int lcm(Iterable<int> values) {
  var out = 1;
  for (final v in values) {
    if (v == 0) return 0;
    out = out ~/ out.gcd(v) * v.abs();
  }
  return out;
}

/// `(g, x, y)` with `a*x + b*y == g == gcd(a, b)`.
(int, int, int) egcd(int a, int b) {
  var (x0, x1, y0, y1) = (1, 0, 0, 1);
  while (b != 0) {
    final q = a ~/ b;
    (a, b) = (b, a - q * b);
    (x0, x1) = (x1, x0 - q * x1);
    (y0, y1) = (y1, y0 - q * y1);
  }
  return (a, x0, y0);
}

/// The inverse of [a] modulo [m], or null if there is none.
int? modInv(int a, int m) {
  try {
    return a.modInverse(m);
  } on Exception {
    return null;
  }
}

/// `base^exp mod m` (exp >= 0, m > 0), without overflow.
int modPow(int base, int exp, int m) => base.modPow(exp, m);

/// Generalized Chinese remainder theorem (moduli need not be coprime).
///
/// Returns `(x, M)`: the smallest non-negative x with `x % m_i == r_i % m_i` for all i, and the
/// combined modulus M; or null if there is no solution. Intermediates use [BigInt], so only the
/// result has to fit in 64 bits.
(int, int)? crt(List<int> residues, List<int> moduli) {
  var x = BigInt.zero, m = BigInt.one;
  for (var i = 0; i < residues.length && i < moduli.length; i++) {
    final n = BigInt.from(moduli[i]);
    final r = BigInt.from(residues[i]) % n;
    final g = m.gcd(n);
    if ((r - x) % g != BigInt.zero) return null;
    final ng = n ~/ g;
    final t = ng > BigInt.one ? ((r - x) ~/ g * (m ~/ g).modInverse(ng)) % ng : BigInt.zero;
    x += m * t;
    m *= ng;
    x %= m;
  }
  return (x.toInt(), m.toInt());
}

/// The absolute area of the polygon with these vertices (in order).
double shoelace(Iterable<Point> points) => _area2(points.toList()).abs() / 2;

int _area2(List<Point> pts) {
  var s = 0;
  for (var i = 0; i < pts.length; i++) {
    final a = pts[i], b = pts[(i + 1) % pts.length];
    s += a.x * b.y - b.x * a.y;
  }
  return s;
}

/// Pick's theorem for a lattice polygon given by its vertices: the interior and boundary
/// lattice point counts.
({int interior, int boundary}) latticePoints(Iterable<Point> points) {
  final pts = points.toList();
  var b = 0;
  for (var i = 0; i < pts.length; i++) {
    final p = pts[i], q = pts[(i + 1) % pts.length];
    b += (q.x - p.x).abs().gcd((q.y - p.y).abs());
  }
  final a2 = _area2(pts).abs();
  return (interior: (a2 - b + 2) ~/ 2, boundary: b);
}

/// The first x in `[lo, hi)` for which [pred] is true ([pred] must be monotone), or [hi].
int binarySearch(int lo, int hi, bool Function(int x) pred) {
  while (lo < hi) {
    final mid = lo + ((hi - lo) >> 1);
    if (pred(mid)) {
      hi = mid;
    } else {
      lo = mid + 1;
    }
  }
  return lo;
}

/// `(mu, lambda)`: the index of the first repeated state and the cycle length. States are hashed:
/// use records, strings, ints or classes with `==`/`hashCode` (lists hash by identity; turn them
/// into a string or record first).
(int, int) findCycle<S>(S start, S Function(S state) step) {
  final seen = HashMap<S, int>();
  var s = start;
  var i = 0;
  while (true) {
    final j = seen[s];
    if (j != null) return (j, i - j);
    seen[s] = i;
    s = step(s);
    i++;
  }
}

/// The state after [n] steps, skipping ahead once a cycle is found.
S nthState<S>(S start, S Function(S state) step, int n) {
  final seen = HashMap<S, int>();
  final states = <S>[];
  var s = start;
  for (var i = 0; i < n; i++) {
    final mu = seen[s];
    if (mu != null) return states[mu + (n - mu) % (i - mu)];
    seen[s] = i;
    states.add(s);
    s = step(s);
  }
  return s;
}

/// A memoized one-argument function: call it like the function it wraps. [cache] holds the
/// results (clear it to reset).
class Memo<A, R> {
  final R Function(A) _f;
  final Map<A, R> cache = HashMap<A, R>();

  Memo(this._f);

  R call(A a) {
    final v = cache[a];
    if (v != null || cache.containsKey(a)) return v as R;
    final r = _f(a);
    cache[a] = r;
    return r;
  }
}

/// Caches [f] by its argument (anything with `==`/`hashCode`; pass a record for several
/// arguments). For recursion, declare the variable first so the body can call the memoized
/// version:
///
/// ```dart
/// late final Memo<String, int> count;
/// count = memoize((String n) => n == 'out' ? 1 : adj[n]!.fold(0, (a, m) => a + count(m)));
/// ```
///
/// Memoized recursion still uses the Dart stack (two frames per level, about 5,000 levels on the
/// JIT); for deeper chains fill a table bottom-up instead.
Memo<A, R> memoize<A, R>(R Function(A) f) => Memo(f);

/// The [k]-element combinations of [items], lazily, in itertools order.
Iterable<List<T>> combinations<T>(Iterable<T> items, int k) sync* {
  final pool = items.toList();
  final n = pool.length;
  if (k < 0 || k > n) return;
  final idx = List.generate(k, (i) => i);
  yield [for (final i in idx) pool[i]];
  while (true) {
    var i = k - 1;
    while (i >= 0 && idx[i] == i + n - k) {
      i--;
    }
    if (i < 0) return;
    idx[i]++;
    for (var j = i + 1; j < k; j++) {
      idx[j] = idx[j - 1] + 1;
    }
    yield [for (final i in idx) pool[i]];
  }
}

/// The [r]-element permutations of [items] (all of them by default), lazily, in itertools
/// order.
Iterable<List<T>> permutations<T>(Iterable<T> items, [int? r]) sync* {
  final pool = items.toList();
  final n = pool.length;
  final k = r ?? n;
  if (k < 0 || k > n) return;
  final idx = List.generate(n, (i) => i);
  final cycles = List.generate(k, (i) => n - i);
  yield [for (var i = 0; i < k; i++) pool[idx[i]]];
  while (n > 0) {
    var advanced = false;
    for (var i = k - 1; i >= 0; i--) {
      cycles[i]--;
      if (cycles[i] == 0) {
        final first = idx[i];
        idx.removeAt(i);
        idx.add(first);
        cycles[i] = n - i;
      } else {
        final j = n - cycles[i];
        final t = idx[i];
        idx[i] = idx[j];
        idx[j] = t;
        yield [for (var i = 0; i < k; i++) pool[idx[i]]];
        advanced = true;
        break;
      }
    }
    if (!advanced) return;
  }
}
