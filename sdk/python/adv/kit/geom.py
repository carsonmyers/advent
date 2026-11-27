"""Geometry (KIT.md section 2): ``Point``, ``Dir`` and ``manhattan``."""

from __future__ import annotations

from enum import IntEnum
from typing import NamedTuple

__all__ = ["Point", "Dir", "manhattan", "DIRS4", "DIRS8"]

_tnew = tuple.__new__


class Point(NamedTuple):
    """An ``(x, y)`` point: x = column, y = row (growing downward).

    It *is* a tuple, so ``Point(1, 2) == (1, 2)``, it hashes like one, unpacks as ``x, y = p``
    and serializes to JSON as ``[x, y]``. Unlike a plain tuple, ``+``/``-``/``*`` are vector
    arithmetic and ordering is **row-major** (by ``y``, then ``x``).
    """

    x: int
    y: int

    def __add__(self, o):
        return _tnew(Point, (self[0] + o[0], self[1] + o[1]))

    __radd__ = __add__

    def __sub__(self, o):
        return _tnew(Point, (self[0] - o[0], self[1] - o[1]))

    def __rsub__(self, o):
        return _tnew(Point, (o[0] - self[0], o[1] - self[1]))

    def __mul__(self, k):
        return _tnew(Point, (self[0] * k, self[1] * k))

    __rmul__ = __mul__

    def __neg__(self):
        return _tnew(Point, (-self[0], -self[1]))

    def __lt__(self, o):
        return (self[1], self[0]) < (o[1], o[0])

    def __le__(self, o):
        return (self[1], self[0]) <= (o[1], o[0])

    def __gt__(self, o):
        return (self[1], self[0]) > (o[1], o[0])

    def __ge__(self, o):
        return (self[1], self[0]) >= (o[1], o[0])

    def manhattan(self, o=(0, 0)) -> int:
        return abs(self[0] - o[0]) + abs(self[1] - o[1])

    def neighbors4(self):
        """N, E, S, W."""
        x, y = self
        return [_tnew(Point, (x, y - 1)), _tnew(Point, (x + 1, y)), _tnew(Point, (x, y + 1)),
                _tnew(Point, (x - 1, y))]

    def neighbors8(self):
        """N, NE, E, SE, S, SW, W, NW."""
        x, y = self
        return [_tnew(Point, (x + dx, y + dy)) for dx, dy in _D8]

    def step(self, d, n=1):
        """Move ``n`` steps in direction ``d`` (a :class:`Dir` or a ``(dx, dy)`` delta)."""
        dx, dy = d.delta() if isinstance(d, Dir) else d
        return _tnew(Point, (self[0] + dx * n, self[1] + dy * n))

    @property
    def pos(self):
        return self


_D8 = ((0, -1), (1, -1), (1, 0), (1, 1), (0, 1), (-1, 1), (-1, 0), (-1, -1))


def manhattan(a, b) -> int:
    """``|ax - bx| + |ay - by|``."""
    return abs(a[0] - b[0]) + abs(a[1] - b[1])


_DELTAS = ((0, -1), (1, 0), (0, 1), (-1, 0))
_FROM = {"^": 0, ">": 1, "v": 2, "<": 3, "U": 0, "R": 1, "D": 2, "L": 3, "N": 0, "E": 1, "S": 2,
         "W": 3}


class Dir(IntEnum):
    """One of ``N E S W`` (in clockwise order, so ``Dir((d + 1) % 4)`` turns right)."""

    N = 0
    E = 1
    S = 2
    W = 3

    def delta(self) -> Point:
        """N=(0,-1), E=(1,0), S=(0,1), W=(-1,0)."""
        return _DELTA_PTS[self]

    @property
    def dx(self) -> int:
        return _DELTAS[self][0]

    @property
    def dy(self) -> int:
        return _DELTAS[self][1]

    def turn_left(self) -> "Dir":
        return _DIRS[(self - 1) % 4]

    def turn_right(self) -> "Dir":
        return _DIRS[(self + 1) % 4]

    def reverse(self) -> "Dir":
        return _DIRS[(self + 2) % 4]

    @classmethod
    def from_char(cls, c: str) -> "Dir":
        """Accepts ``^>v<``, ``URDL`` and ``NESW`` (letters case-insensitive)."""
        i = _FROM.get(c)
        if i is None and len(c) == 1 and c.isalpha():
            i = _FROM.get(c.upper())
        if i is None:
            raise ValueError(f"not a direction: {c!r}")
        return _DIRS[i]

    @classmethod
    def try_from_char(cls, c: str):
        """Like :meth:`from_char`, but None for an invalid char."""
        try:
            return cls.from_char(c)
        except ValueError:
            return None

    def to_char(self) -> str:
        return "NESW"[self]

    def arrow(self) -> str:
        return "^>v<"[self]


_DIRS = (Dir.N, Dir.E, Dir.S, Dir.W)
_DELTA_PTS = tuple(Point(dx, dy) for dx, dy in _DELTAS)
DIRS4 = _DIRS
"""All four directions, N E S W."""
DIRS8 = tuple(Point(dx, dy) for dx, dy in _D8)
"""The eight neighbor deltas, N NE E SE S SW W NW."""
