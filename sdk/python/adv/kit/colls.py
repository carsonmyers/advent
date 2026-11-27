"""Collections (KIT.md section 2): Counter, DefaultMap, Interval, IntervalSet, UnionFind."""

from __future__ import annotations

import bisect
import collections
from typing import Iterable, List, Optional

__all__ = ["Counter", "DefaultMap", "Interval", "IntervalSet", "UnionFind"]


class Counter(collections.Counter):
    """``collections.Counter`` with the spec's ``add``/``get`` and **deterministic** ``most_common``:
    count descending, then key ascending (natural order; mixed types fall back to ``repr``)."""

    def add(self, k, n: int = 1) -> None:
        self[k] += n

    def get(self, k, default=0):
        return super().get(k, default)

    def most_common(self, n: Optional[int] = None):
        items = list(self.items())
        try:
            items.sort(key=lambda kv: kv[0])
        except TypeError:
            items.sort(key=lambda kv: repr(kv[0]))
        items.sort(key=lambda kv: kv[1], reverse=True)  # stable: ties keep key order
        return items if n is None else items[:n]


class DefaultMap(collections.defaultdict):
    """A ``defaultdict``. ``factory`` may be a callable or a plain (immutable) default value:
    ``DefaultMap(0)``, ``DefaultMap(list)``."""

    def __init__(self, factory=None, *args, **kw):
        if factory is not None and not callable(factory):
            value = factory
            factory = lambda: value  # noqa: E731
        super().__init__(factory, *args, **kw)


class Interval:
    """An inclusive integer interval ``[lo, hi]``; ``len(iv) == hi - lo + 1`` (0 if empty)."""

    __slots__ = ("lo", "hi")

    def __init__(self, lo: int, hi: int):
        self.lo = lo
        self.hi = hi

    @classmethod
    def of(cls, v) -> "Interval":
        """From an ``Interval`` or a ``(lo, hi)`` pair."""
        return v if isinstance(v, Interval) else cls(v[0], v[1])

    def __len__(self) -> int:
        return max(0, self.hi - self.lo + 1)

    def len(self) -> int:
        """``hi - lo + 1`` (as in the spec; may be <= 0 for an empty interval)."""
        return self.hi - self.lo + 1

    def contains(self, x) -> bool:
        if isinstance(x, Interval):
            return self.lo <= x.lo and x.hi <= self.hi
        return self.lo <= x <= self.hi

    __contains__ = contains

    def intersect(self, o) -> Optional["Interval"]:
        o = Interval.of(o)
        lo, hi = max(self.lo, o.lo), min(self.hi, o.hi)
        return Interval(lo, hi) if lo <= hi else None

    def overlaps(self, o) -> bool:
        return self.intersect(o) is not None

    @staticmethod
    def merge(intervals: Iterable) -> List["Interval"]:
        """Sorted, with overlapping **or adjacent** intervals coalesced."""
        ivs = sorted((Interval.of(i) for i in intervals), key=lambda i: (i.lo, i.hi))
        out: List[Interval] = []
        for i in ivs:
            if i.hi < i.lo:
                continue
            if out and i.lo <= out[-1].hi + 1:
                if i.hi > out[-1].hi:
                    out[-1] = Interval(out[-1].lo, i.hi)
            else:
                out.append(Interval(i.lo, i.hi))
        return out

    def as_tuple(self):
        return (self.lo, self.hi)

    def to_json(self):
        return [self.lo, self.hi]

    def __eq__(self, o):
        if isinstance(o, Interval):
            return self.lo == o.lo and self.hi == o.hi
        if isinstance(o, tuple) and len(o) == 2:
            return (self.lo, self.hi) == o
        return NotImplemented

    def __lt__(self, o):
        return (self.lo, self.hi) < (o.lo, o.hi)

    def __hash__(self):
        return hash((self.lo, self.hi))

    def __repr__(self):
        return f"Interval({self.lo}, {self.hi})"


class IntervalSet:
    """A set of integers stored as sorted, disjoint, non-adjacent inclusive intervals."""

    __slots__ = ("_ivs",)

    def __init__(self, intervals: Iterable = ()):
        self._ivs: List[Interval] = Interval.merge(intervals)

    @property
    def intervals(self) -> List[Interval]:
        return list(self._ivs)

    def add(self, lo, hi=None) -> None:
        """``add(Interval)``, ``add((lo, hi))`` or ``add(lo, hi)``."""
        iv = Interval.of(lo) if hi is None else Interval(lo, hi)
        if iv.hi < iv.lo:
            return
        ivs = self._ivs
        # first interval that could touch iv: its hi >= iv.lo - 1
        i = bisect.bisect_left([x.hi for x in ivs], iv.lo - 1)
        lo, hi = iv.lo, iv.hi
        j = i
        while j < len(ivs) and ivs[j].lo <= hi + 1:
            lo = min(lo, ivs[j].lo)
            hi = max(hi, ivs[j].hi)
            j += 1
        ivs[i:j] = [Interval(lo, hi)]

    def remove(self, lo, hi=None) -> None:
        """Remove every integer in the interval."""
        r = Interval.of(lo) if hi is None else Interval(lo, hi)
        out = []
        for iv in self._ivs:
            if iv.hi < r.lo or iv.lo > r.hi:
                out.append(iv)
                continue
            if iv.lo < r.lo:
                out.append(Interval(iv.lo, r.lo - 1))
            if iv.hi > r.hi:
                out.append(Interval(r.hi + 1, iv.hi))
        self._ivs = out

    def total(self) -> int:
        """The number of integers in the set."""
        return sum(iv.hi - iv.lo + 1 for iv in self._ivs)

    def contains(self, x: int) -> bool:
        ivs = self._ivs
        i = bisect.bisect_right([iv.lo for iv in ivs], x) - 1
        return i >= 0 and ivs[i].hi >= x

    __contains__ = contains

    def __iter__(self):
        return iter(list(self._ivs))

    def __len__(self) -> int:
        """The number of intervals (use :meth:`total` for the number of integers)."""
        return len(self._ivs)

    def __repr__(self):
        return f"IntervalSet({[iv.as_tuple() for iv in self._ivs]})"


class UnionFind:
    """Disjoint sets over ``0..n-1`` with union by size and path halving."""

    __slots__ = ("parent", "_size", "_groups")

    def __init__(self, n: int):
        self.parent = list(range(n))
        self._size = [1] * n
        self._groups = n

    def find(self, x: int) -> int:
        p = self.parent
        while p[x] != x:
            p[x] = p[p[x]]
            x = p[x]
        return x

    def union(self, a: int, b: int) -> bool:
        """Merge the groups of ``a`` and ``b``; True if they were separate."""
        ra, rb = self.find(a), self.find(b)
        if ra == rb:
            return False
        s = self._size
        if s[ra] < s[rb]:
            ra, rb = rb, ra
        self.parent[rb] = ra
        s[ra] += s[rb]
        self._groups -= 1
        return True

    def same(self, a: int, b: int) -> bool:
        return self.find(a) == self.find(b)

    def size(self, x: int) -> int:
        """The size of ``x``'s group."""
        return self._size[self.find(x)]

    def groups(self) -> int:
        """The number of groups."""
        return self._groups

    def group_sizes(self) -> List[int]:
        """Every group's size, descending."""
        return sorted((self._size[i] for i in range(len(self.parent)) if self.find(i) == i), reverse=True)

    def members(self) -> List[List[int]]:
        """The groups as lists of members (in order of their smallest member)."""
        by = {}
        for i in range(len(self.parent)):
            by.setdefault(self.find(i), []).append(i)
        return list(by.values())
