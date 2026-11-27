"""Math, cycles, memoization, combinatorics and binary search (KIT.md section 3)."""

from __future__ import annotations

import functools
import itertools
import math
from typing import Callable, Iterable, NamedTuple, Optional, Tuple

__all__ = [
    "gcd", "lcm", "egcd", "mod_inv", "crt", "shoelace", "lattice_points", "LatticePoints",
    "binary_search", "find_cycle", "nth_state", "memoize", "combinations", "permutations",
]


def _flat(values):
    if len(values) == 1 and not isinstance(values[0], int):
        return list(values[0])
    return list(values)


def gcd(*values) -> int:
    """``gcd(a, b)`` (or of any number of ints / one iterable). Non-negative."""
    return math.gcd(*_flat(values))


def lcm(*values) -> int:
    """``lcm([a, b, c])`` or ``lcm(a, b, c)``. Non-negative; ``lcm([])`` is 1."""
    out = 1
    for v in _flat(values):
        if v == 0:
            return 0
        out = out * abs(v) // math.gcd(out, v)
    return out


def egcd(a: int, b: int) -> Tuple[int, int, int]:
    """``(g, x, y)`` with ``a*x + b*y == g == gcd(a, b)``."""
    x0, x1, y0, y1 = 1, 0, 0, 1
    while b:
        q, a, b = a // b, b, a % b
        x0, x1 = x1, x0 - q * x1
        y0, y1 = y1, y0 - q * y1
    return a, x0, y0


def mod_inv(a: int, m: int) -> Optional[int]:
    """The inverse of ``a`` modulo ``m``, or None."""
    try:
        return pow(a, -1, m)
    except ValueError:
        return None


def crt(residues: Iterable[int], moduli: Iterable[int]) -> Optional[Tuple[int, int]]:
    """Generalized Chinese remainder theorem (moduli need not be coprime).

    Returns ``(x, M)``: the smallest non-negative ``x`` with ``x % m_i == r_i % m_i`` for all i, and
    the combined modulus ``M``; or None if there is no solution.
    """
    x, m = 0, 1
    for r, n in zip(residues, moduli):
        r %= n
        g = math.gcd(m, n)
        if (r - x) % g:
            return None
        ng = n // g
        t = ((r - x) // g * pow(m // g, -1, ng)) % ng if ng > 1 else 0
        x += m * t
        m = m * ng
        x %= m
    return x, m


def shoelace(points) -> float:
    """The absolute area of the polygon with these vertices (in order)."""
    pts = list(points)
    s = 0
    for i in range(len(pts)):
        x1, y1 = pts[i]
        x2, y2 = pts[(i + 1) % len(pts)]
        s += x1 * y2 - x2 * y1
    return abs(s) / 2


class LatticePoints(NamedTuple):
    interior: int
    boundary: int


def lattice_points(points) -> LatticePoints:
    """Pick's theorem for a lattice polygon: ``(interior, boundary)`` lattice point counts."""
    pts = list(points)
    s = 0
    b = 0
    for i in range(len(pts)):
        x1, y1 = pts[i]
        x2, y2 = pts[(i + 1) % len(pts)]
        s += x1 * y2 - x2 * y1
        b += math.gcd(abs(x2 - x1), abs(y2 - y1))
    a2 = abs(s)
    return LatticePoints((a2 - b + 2) // 2, b)


def binary_search(lo: int, hi: int, pred: Callable[[int], bool]) -> int:
    """The first ``x`` in ``[lo, hi)`` with ``pred(x)`` true (``pred`` monotone), else ``hi``."""
    while lo < hi:
        mid = (lo + hi) // 2
        if pred(mid):
            hi = mid
        else:
            lo = mid + 1
    return lo


def find_cycle(start, step: Callable) -> Tuple[int, int]:
    """``(mu, lam)``: index of the first repeated state and the cycle length. States are hashed
    (use tuples/frozensets for compound states)."""
    seen = {}
    s = start
    i = 0
    while s not in seen:
        seen[s] = i
        s = step(s)
        i += 1
    mu = seen[s]
    return mu, i - mu


def nth_state(start, step: Callable, n: int):
    """The state after ``n`` steps, skipping ahead once a cycle is found."""
    seen = {}
    states = []
    s = start
    i = 0
    while i < n:
        if s in seen:
            mu = seen[s]
            lam = i - mu
            return states[mu + (n - mu) % lam]
        seen[s] = i
        states.append(s)
        s = step(s)
        i += 1
    return s


def _memo(fn):
    cache = {}
    kwmark = object()

    @functools.wraps(fn)
    def wrapper(*args, **kw):
        key = args if not kw else args + (kwmark,) + tuple(sorted(kw.items()))
        try:
            return cache[key]
        except KeyError:
            pass
        r = cache[key] = fn(*args, **kw)
        return r

    wrapper.cache = cache
    wrapper.cache_clear = cache.clear
    return wrapper


def memoize(fn=None, *, maxsize=None):
    """Decorator caching results by (hashable) arguments. Usable as ``@memoize`` or
    ``@memoize(maxsize=...)``; ``f.cache_clear()`` resets it.

    Unbounded (the default), it is a pure-Python dict wrapper with ``functools.cache``
    semantics rather than ``functools.cache`` itself: on CPython 3.11+ a Python wrapper keeps
    the recursion on the interpreter's own frame stack, so memoized recursion millions of levels
    deep works, while the C-level ``functools.cache`` wrapper burns ~2.5 KB of native stack per
    level (only ~100k levels in the 256 MiB a Windows thread can get). Hits cost ~1.5x
    ``functools.cache``. With ``maxsize`` it is ``functools.lru_cache(maxsize)``.
    """
    if fn is None:
        if maxsize is None:
            return _memo
        return lambda f: functools.lru_cache(maxsize=maxsize)(f)
    if maxsize is None:
        return _memo(fn)
    return functools.lru_cache(maxsize=maxsize)(fn)


def combinations(items, k: int):
    """``itertools.combinations`` (lazy, tuples, itertools order)."""
    return itertools.combinations(items, k)


def permutations(items, k: Optional[int] = None):
    """``itertools.permutations`` (lazy, tuples, itertools order)."""
    return itertools.permutations(items, k)
