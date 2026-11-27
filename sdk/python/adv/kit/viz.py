"""Search instrumentation (KIT.md section 4): :class:`Viz` draws ``frontier``/``visited``/``path``
highlights on a grid view."""

from __future__ import annotations

from .geom import Point

__all__ = ["Viz", "viz_pos"]

_tnew = tuple.__new__


def viz_pos(node):
    """The grid position of a search node, or None to skip drawing it.

    Understood: a ``Point`` or ``(x, y)`` int pair; a tuple whose first item is one (e.g.
    ``(point, dir)`` states); an object with a ``pos`` attribute (or ``pos()`` method).
    """
    if isinstance(node, tuple):
        if len(node) == 2 and type(node[0]) is int and type(node[1]) is int:
            return node
        if node and isinstance(node[0], tuple) and len(node[0]) == 2:
            return node[0]
        return None
    p = getattr(node, "pos", None)
    if callable(p):
        p = p()
    if isinstance(p, tuple) and len(p) == 2:
        return p
    return None


class Viz:
    """Where a search draws itself: grid view ``view_id`` (usually from ``grid.show(ctx, id)``)
    plus how often to emit a frame (every ``every`` BFS layers or priority-queue pops).

    Pass ``viz=Viz(ctx, "map", every=50)`` or simply ``viz=(ctx, "map")`` to ``bfs``,
    ``dijkstra``, ``astar`` and ``flood_fill``. Below verbosity 2, or if there is no grid view
    ``view_id``, :meth:`make` returns None and the search pays one ``is None`` check per step.
    """

    __slots__ = ("view", "ctx", "every", "ticks", "pos")

    def __init__(self, ctx, view_id="grid", every=1, pos=None):
        self.ctx = ctx
        self.view = None
        self.every = max(1, int(every))
        self.ticks = 0
        self.pos = pos or viz_pos
        if ctx is not None and getattr(ctx, "viz", False):
            v = ctx.find_view(view_id)
            if v is not None and v.kind == "grid":
                self.view = v
            else:
                ctx.warn(f"viz: no grid view {view_id!r}; call grid.show(ctx, {view_id!r}) first")

    @property
    def enabled(self) -> bool:
        return self.view is not None

    @staticmethod
    def make(viz):
        """Normalize a ``viz=`` argument (None, a Viz, ``(ctx, id)`` or ``(ctx, id, every)``) to an
        enabled Viz or None."""
        if viz is None:
            return None
        if not isinstance(viz, Viz):
            viz = Viz(*viz)
        return viz if viz.view is not None else None

    def highlight(self, nodes, style):
        pos = self.pos
        pts = [p for p in map(pos, nodes) if p is not None]
        if pts:
            self.view.highlight(pts, style)

    def clear(self, style):
        self.view.clear_highlight(style)

    def tick(self, label):
        """Count a step; emit a frame every ``every`` steps. ``label`` may be a callable."""
        self.ticks += 1
        if self.ticks % self.every == 0:
            self.ctx.frame(label)

    def finish(self, path):
        """Final frame: clear the frontier and mark ``path`` (if any)."""
        self.clear("frontier")
        if path:
            self.highlight(path, "path")
            self.ctx.frame("path")
        else:
            self.ctx.frame("done")
