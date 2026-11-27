"""``Grid[T]`` (KIT.md section 2) with self-visualization (section 4)."""

from __future__ import annotations

from typing import Callable, Generic, Iterator, List, Optional, Tuple, TypeVar

from .geom import Point, _D8

__all__ = ["Grid"]

T = TypeVar("T")
U = TypeVar("U")
_tnew = tuple.__new__


class Grid(Generic[T]):
    """A rectangular grid of cells, stored row-major as ``cells[y][x]``.

    Points are ``(x, y)`` (``Point`` or plain tuples). Indexing: ``g[p]`` / ``g[x, y]`` (raises
    ``IndexError`` outside), ``g.get(p)`` / ``g.get(x, y)`` (None outside), ``g[p] = v`` /
    ``g.set(p, v)`` / ``g.set(x, y, v)``. ``p in g`` tests the bounds.

    After ``g.show(ctx, "map")`` every ``set``/``fill`` also patches the view (sent at verbosity 3;
    at verbosity 2 the view is re-sent at the next ``ctx.frame()``). Mutating ``g.cells``
    directly bypasses that.
    """

    __slots__ = ("cells", "width", "height", "_view")

    def __init__(self, cells: List[List[T]]):
        """Wrap ``cells`` (a list of equal-length rows; not copied)."""
        self.cells = cells
        self.height = len(cells)
        self.width = len(cells[0]) if cells else 0
        self._view = None

    # -- construction

    @classmethod
    def new(cls, width: int, height: int, fill: T = ".") -> "Grid[T]":
        return cls([[fill] * width for _ in range(height)])

    @classmethod
    def from_rows(cls, rows, pad=" ") -> "Grid":
        """From any iterable of row iterables (strings give chars); short rows are padded."""
        cells = [list(r) for r in rows]
        w = max((len(r) for r in cells), default=0)
        for r in cells:
            if len(r) < w:
                r.extend([pad] * (w - len(r)))
        return cls(cells)

    @classmethod
    def parse(cls, text: str) -> "Grid[str]":
        """A char grid from ``lines(text)``; short rows padded with ``" "``."""
        from .text import lines
        return cls.from_rows(lines(text), " ")

    @classmethod
    def parse_with(cls, text: str, f: Callable[[str], U], pad=" ") -> "Grid[U]":
        """Like :meth:`parse`, mapping each char (padding included) through ``f``."""
        from .text import lines
        ls = lines(text)
        w = max((len(r) for r in ls), default=0)
        return cls([[f(c) for c in (r + pad * (w - len(r)) if len(r) < w else r)] for r in ls])

    def copy(self) -> "Grid[T]":
        """A copy (not linked to any view)."""
        return Grid([list(r) for r in self.cells])

    # -- access

    def in_bounds(self, x, y=None) -> bool:
        if y is None:
            x, y = x
        return 0 <= x < self.width and 0 <= y < self.height

    def __contains__(self, p) -> bool:
        x, y = p
        return 0 <= x < self.width and 0 <= y < self.height

    def get(self, x, y=None, default=None) -> Optional[T]:
        """The cell at ``(x, y)`` (or point ``x``), or ``default`` outside the grid."""
        if y is None:
            x, y = x
        if 0 <= x < self.width and 0 <= y < self.height:
            return self.cells[y][x]
        return default

    def get_wrap(self, x, y=None) -> T:
        """The cell with both coordinates taken modulo the size (negatives wrap)."""
        if y is None:
            x, y = x
        return self.cells[y % self.height][x % self.width]

    def __getitem__(self, p) -> T:
        x, y = p
        if 0 <= x < self.width and 0 <= y < self.height:
            return self.cells[y][x]
        raise IndexError(f"({x}, {y}) is outside the {self.width}x{self.height} grid")

    def __setitem__(self, p, v: T) -> None:
        x, y = p
        if not (0 <= x < self.width and 0 <= y < self.height):
            raise IndexError(f"({x}, {y}) is outside the {self.width}x{self.height} grid")
        self.cells[y][x] = v
        if self._view is not None:
            self._view.set(x, y, v)

    def set(self, *a) -> None:
        """``set(x, y, v)`` or ``set(p, v)``. Raises ``IndexError`` outside the grid."""
        if len(a) == 2:
            self[a[0]] = a[1]
        else:
            self[a[0], a[1]] = a[2]

    def fill(self, v: T) -> None:
        self.cells = [[v] * self.width for _ in range(self.height)]
        if self._view is not None:
            self._view.fill(v)

    # -- queries

    def find(self, v) -> Optional[Point]:
        """The first ``(x, y)`` holding ``v`` in row-major order, or None."""
        for y, row in enumerate(self.cells):
            if v in row:
                return _tnew(Point, (row.index(v), y))
        return None

    def find_all(self, v) -> List[Point]:
        """Every ``(x, y)`` holding ``v``, row-major."""
        return [_tnew(Point, (x, y)) for y, row in enumerate(self.cells) for x, c in enumerate(row) if c == v]

    def count(self, v) -> int:
        return sum(row.count(v) for row in self.cells)

    def neighbors4(self, x, y=None) -> List[Point]:
        """In-bounds neighbors in the order N, E, S, W."""
        if y is None:
            x, y = x
        w, h = self.width, self.height
        out = []
        if y > 0:
            out.append(_tnew(Point, (x, y - 1)))
        if x + 1 < w:
            out.append(_tnew(Point, (x + 1, y)))
        if y + 1 < h:
            out.append(_tnew(Point, (x, y + 1)))
        if x > 0:
            out.append(_tnew(Point, (x - 1, y)))
        return out

    def neighbors8(self, x, y=None) -> List[Point]:
        """In-bounds neighbors in the order N, NE, E, SE, S, SW, W, NW."""
        if y is None:
            x, y = x
        w, h = self.width, self.height
        return [_tnew(Point, (x + dx, y + dy)) for dx, dy in _D8
                if 0 <= x + dx < w and 0 <= y + dy < h]

    def positions(self) -> List[Point]:
        """Every ``(x, y)``, row-major."""
        return [_tnew(Point, (x, y)) for y in range(self.height) for x in range(self.width)]

    def items(self) -> Iterator[Tuple[Point, T]]:
        """``(point, value)`` for every cell, row-major."""
        for y, row in enumerate(self.cells):
            for x, c in enumerate(row):
                yield _tnew(Point, (x, y)), c

    __iter__ = None  # ambiguous: use rows(), positions() or items()

    def rows(self) -> List[List[T]]:
        return [list(r) for r in self.cells]

    def cols(self) -> List[List[T]]:
        return [list(c) for c in zip(*self.cells)] if self.cells else []

    def row(self, y: int) -> List[T]:
        return list(self.cells[y])

    def col(self, x: int) -> List[T]:
        return [r[x] for r in self.cells]

    # -- transforms (new grids)

    def transpose(self) -> "Grid[T]":
        return Grid(self.cols())

    def rotate_cw(self) -> "Grid[T]":
        return Grid([list(c) for c in zip(*self.cells[::-1])] if self.cells else [])

    def rotate_ccw(self) -> "Grid[T]":
        return Grid([list(c) for c in zip(*self.cells)][::-1] if self.cells else [])

    def flip_h(self) -> "Grid[T]":
        return Grid([r[::-1] for r in self.cells])

    def flip_v(self) -> "Grid[T]":
        return Grid([list(r) for r in self.cells[::-1]])

    def map(self, f: Callable[[T], U]) -> "Grid[U]":
        return Grid([[f(c) for c in r] for r in self.cells])

    # -- display

    def to_string(self) -> str:
        """Rows joined with ``\\n``, each row's cells concatenated as strings."""
        return "\n".join("".join(map(str, r)) for r in self.cells)

    __str__ = to_string

    def __repr__(self):
        return f"Grid({self.width}x{self.height})"

    def __eq__(self, o):
        return isinstance(o, Grid) and self.cells == o.cells

    __hash__ = None

    # -- instrumentation

    def show(self, ctx, id: str = "grid", title=None, palette=None):
        """Declare a ``grid`` view ``id`` showing this grid and link it, so later ``set``/``fill``
        patch it. Below verbosity 2 this does nothing. Returns the view handle (``highlight``,
        ``marker``, ``palette``, ...)."""
        view = ctx.grid(id, [[c if isinstance(c, str) else str(c) for c in r] for r in self.cells], title=title)
        if view.enabled:
            self._view = view
            if palette:
                view.palette(palette)
        return view

    @property
    def view(self):
        """The linked view handle, or None."""
        return self._view

    def unlink(self) -> None:
        """Stop patching the shown view."""
        self._view = None
