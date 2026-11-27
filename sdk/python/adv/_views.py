"""View handles: one typed method per op of ``crates/adv-protocol/src/views.rs``.

Handles are created through :class:`adv.Ctx` (``ctx.grid(..)``, ``ctx.array(..)``, ...). Below
verbosity 2 (or in plain format) the constructors return :data:`NULL_VIEW`, whose methods are
all no-ops that return the handle itself, so solution code can call view methods
unconditionally at the cost of one method call.

Builders (``title``, ``prop``, ``palette``, ``sorted``, ``directed``, ``radix``, ...) return the
handle, so they chain: ``ctx.grid("map", rows).title("Map").palette({"#": "#666666"})``.
"""

from __future__ import annotations

from . import _emit as E

__all__ = [
    "View", "GridView", "ArrayView", "MapView", "TreeView", "GraphView", "CodeView",
    "MemoryView", "SeriesView", "TextView", "CustomView", "NULL_VIEW",
]


def _xy(p):
    return [int(p[0]), int(p[1])]


class View:
    """Common handle behavior: ``enabled``, ``id``, ``title()``, ``prop()``."""

    __slots__ = ("_em", "_s")
    enabled = True

    def __init__(self, em, slot):
        self._em = em
        self._s = slot

    @property
    def id(self):
        return self._s.id

    @property
    def kind(self):
        return self._s.kind

    def title(self, title):
        self._s.title = str(title)
        self._em.set_meta(self._s)
        return self

    def prop(self, key, value):
        s = self._s
        if s.props is None:
            s.props = {}
        s.props[key] = value
        self._em.set_meta(s)
        return self

    def _op(self, op):
        self._em.op(self._s, op)

    def clear_highlight(self, style=None):
        """Clear one style, or every highlight when ``style`` is None."""
        self._op(E._clear(style))

    def clear_highlights(self):
        self._op({"op": "clear_highlight"})


class TextView(View):
    __slots__ = ()

    def set(self, text):
        self._op({"op": "set", "text": str(text)})

    def append(self, text):
        self._op({"op": "append", "text": str(text)})

    def snapshot(self, text):
        self._em.replace(self._s, E.TextShadow(text))


def grid_rows(rows):
    """Normalize ``rows`` (a str with newlines, a list of str, or a list of cell lists) to cells."""
    if isinstance(rows, str):
        rows = rows.split("\n")
        if rows and rows[-1] == "":
            rows.pop()
        return [list(r.rstrip("\r")) for r in rows]
    out = []
    for r in rows:
        if isinstance(r, str):
            out.append(list(r))
        else:
            out.append([v if isinstance(v, str) else str(v) for v in r])
    return out


class GridView(View):
    """``grid`` view. Coordinates are ``x`` = column, ``y`` = row; points may be ``(x, y)`` tuples."""

    __slots__ = ()

    def palette(self, palette):
        """Cell value -> style or ``#rrggbb``: ``{"#": "#555555", "O": "good"}``."""
        return self.prop("palette", {str(k): str(v) for k, v in dict(palette).items()})

    def cell_width(self, w):
        return self.prop("cell_width", int(w))

    def rulers(self, on=True):
        return self.prop("rulers", bool(on))

    def set(self, *a):
        """``set(x, y, v)`` or ``set((x, y), v)``."""
        if len(a) == 2:
            (x, y), v = a
        else:
            x, y, v = a
        self._em.grid_set(self._s, x, y, v if isinstance(v, str) else str(v))

    def set_many(self, cells):
        """``[(x, y, v)]`` triples or ``[((x, y), v)]`` pairs."""
        out = []
        for c in cells:
            if len(c) == 2:
                (x, y), v = c
            else:
                x, y, v = c
            out.append([x, y, v if isinstance(v, str) else str(v)])
        self._op({"op": "set_many", "cells": out})

    def fill(self, v):
        self._op({"op": "fill", "v": str(v)})

    def resize(self, width, height, fill=None):
        op = {"op": "resize", "width": int(width), "height": int(height)}
        if fill is not None:
            op["fill"] = str(fill)
        self._op(op)

    def highlight(self, cells, style):
        """Highlight ``cells`` (``(x, y)`` points) with ``style`` until cleared."""
        self._op({"op": "highlight", "cells": [_xy(p) for p in cells], "style": style})

    def marker(self, *a, style=None):
        """``marker(x, y, label, style=None)`` or ``marker((x, y), label, style=None)``."""
        if len(a) == 2:
            (x, y), label = a
        elif len(a) == 3 and not isinstance(a[0], int):
            (x, y), label, style = a
        else:
            x, y, label = a[:3]
            if len(a) > 3:
                style = a[3]
        op = {"op": "marker", "x": int(x), "y": int(y), "label": str(label)}
        if style is not None:
            op["style"] = style
        self._op(op)

    def clear_markers(self):
        self._op({"op": "clear_markers"})

    def snapshot(self, rows):
        """Replace the whole grid (same shapes as ``ctx.grid``)."""
        self._em.replace(self._s, E.GridShadow(grid_rows(rows)))


class ArrayView(View):
    __slots__ = ()

    def set(self, i, v):
        self._op({"op": "set", "i": i, "v": v})

    def push(self, v):
        self._op({"op": "push", "v": v})

    def pop(self):
        self._op({"op": "pop"})

    def insert(self, i, v):
        self._op({"op": "insert", "i": i, "v": v})

    def remove(self, i):
        self._op({"op": "remove", "i": i})

    def swap(self, i, j):
        self._op({"op": "swap", "i": i, "j": j})

    def pointer(self, name, i):
        """Named index pointer (``lo``, ``hi``); ``i=None`` removes it."""
        self._op({"op": "pointer", "name": str(name), "i": i})

    def highlight(self, indices, style):
        self._op({"op": "highlight", "indices": list(indices), "style": style})

    def snapshot(self, items):
        self._em.replace(self._s, E.ArrayShadow(items))


def _entries(entries):
    if entries is None:
        return []
    if hasattr(entries, "items"):
        entries = entries.items()
    return [(str(k), v) for k, v in entries]


class MapView(View):
    """``map`` view (also good for registers). Keys are stringified."""

    __slots__ = ()

    def sorted(self, on=True):
        return self.prop("sorted", bool(on))

    def set(self, k, v):
        self._op({"op": "set", "k": str(k), "v": v})

    __setitem__ = set

    def delete(self, k):
        self._op({"op": "del", "k": str(k)})

    __delitem__ = delete

    def clear(self):
        self._op({"op": "clear"})

    def update(self, entries):
        for k, v in _entries(entries):
            self.set(k, v)

    def highlight(self, keys, style):
        self._op({"op": "highlight", "keys": [str(k) for k in keys], "style": style})

    def snapshot(self, entries):
        """``entries``: a dict or ``(key, value)`` pairs."""
        self._em.replace(self._s, E.MapShadow(_entries(entries)))


def _tree_nodes(nodes):
    out = []
    for n in nodes or ():
        if isinstance(n, dict):
            d = {"id": str(n["id"]), "label": str(n.get("label", n["id"]))}
            if n.get("parent") is not None:
                d["parent"] = str(n["parent"])
        else:
            d = {"id": str(n[0]), "label": str(n[1])}
            if len(n) > 2 and n[2] is not None:
                d["parent"] = str(n[2])
        out.append(d)
    return out


class TreeView(View):
    __slots__ = ()

    def add_node(self, id, label=None, parent=None):
        op = {"op": "add_node", "id": str(id), "label": str(id if label is None else label)}
        if parent is not None:
            op["parent"] = str(parent)
        self._op(op)

    def set_label(self, id, label):
        self._op({"op": "set_label", "id": str(id), "label": str(label)})

    def remove(self, id):
        """Remove the node and its subtree."""
        self._op({"op": "remove", "id": str(id)})

    def highlight(self, ids, style):
        self._op({"op": "highlight", "ids": [str(i) for i in ids], "style": style})

    def snapshot(self, nodes):
        """``nodes``: dicts ``{"id", "label", "parent"?}`` or ``(id, label, parent?)`` tuples."""
        self._em.replace(self._s, E.TreeShadow(_tree_nodes(nodes)))


def _graph_node(id, label=None, x=None, y=None):
    n = {"id": str(id)}
    if label is not None:
        n["label"] = str(label)
    if x is not None:
        n["x"] = float(x)
    if y is not None:
        n["y"] = float(y)
    return n


def _graph_edge(f, t, label=None):
    e = {"from": str(f), "to": str(t)}
    if label is not None:
        e["label"] = str(label)
    return e


class GraphView(View):
    __slots__ = ()

    def directed(self, on=True):
        return self.prop("directed", bool(on))

    def add_node(self, id, label=None, x=None, y=None):
        self._op({"op": "add_node", "node": _graph_node(id, label, x, y)})

    def add_edge(self, frm, to, label=None):
        self._op({"op": "add_edge", "edge": _graph_edge(frm, to, label)})

    def remove_node(self, id):
        """Also removes incident edges."""
        self._op({"op": "remove_node", "id": str(id)})

    def remove_edge(self, frm, to):
        self._op({"op": "remove_edge", "from": str(frm), "to": str(to)})

    def set_label(self, id, label):
        self._op({"op": "set_label", "id": str(id), "label": str(label)})

    def highlight(self, nodes=(), edges=(), style="current"):
        self._op({"op": "highlight", "nodes": [str(n) for n in nodes],
                  "edges": [[str(a), str(b)] for a, b in edges], "style": style})

    def highlight_nodes(self, nodes, style):
        self.highlight(nodes, (), style)

    def highlight_edges(self, edges, style):
        self.highlight((), edges, style)

    def snapshot(self, nodes=(), edges=()):
        """``nodes``: ids, ``(id, label)`` tuples or node dicts; ``edges``: ``(from, to[, label])``."""
        ns = []
        for n in nodes:
            if isinstance(n, dict):
                ns.append(_graph_node(n["id"], n.get("label"), n.get("x"), n.get("y")))
            elif isinstance(n, (tuple, list)):
                ns.append(_graph_node(*n))
            else:
                ns.append(_graph_node(n))
        es = []
        for e in edges:
            if isinstance(e, dict):
                es.append(_graph_edge(e["from"], e["to"], e.get("label")))
            else:
                es.append(_graph_edge(*e))
        self._em.replace(self._s, E.GraphShadow(ns, es))


class CodeView(View):
    """``code`` view: a listing plus the current line (``pc``), for assembly-style puzzles."""

    __slots__ = ()

    def pc(self, line):
        self._op({"op": "pc", "line": line})

    def edit_line(self, line, text):
        self._op({"op": "edit_line", "line": line, "text": str(text)})

    def insert_line(self, line, text):
        self._op({"op": "insert_line", "line": line, "text": str(text)})

    def delete_line(self, line):
        self._op({"op": "delete_line", "line": line})

    def annotate(self, line, text):
        """Side annotation; empty text removes it."""
        self._op({"op": "annotate", "line": line, "text": str(text)})

    def highlight(self, lines, style):
        self._op({"op": "highlight", "lines": list(lines), "style": style})

    def snapshot(self, lines, pc=None):
        self._em.replace(self._s, E.CodeShadow([str(x) for x in lines], pc))


class MemoryView(View):
    __slots__ = ()

    def radix(self, radix):
        return self.prop("radix", int(radix))

    def width(self, width):
        return self.prop("width", int(width))

    def set(self, addr, v):
        self._op({"op": "set", "addr": int(addr), "v": int(v)})

    __setitem__ = set

    def pointer(self, name, addr):
        """Named address pointer (``ip``, ``sp``); ``addr=None`` removes it."""
        self._op({"op": "pointer", "name": str(name), "addr": addr})

    def highlight(self, addrs, style):
        self._op({"op": "highlight", "addrs": [int(a) for a in addrs], "style": style})

    def snapshot(self, cells, base=0):
        self._em.replace(self._s, E.MemoryShadow([int(c) for c in cells], int(base)))


class SeriesView(View):
    """Named numeric series plotted against their index."""

    __slots__ = ()

    def push(self, name, v):
        self._op({"op": "push", "name": str(name), "v": float(v)})

    def clear(self, name=None):
        self._op({"op": "clear"} if name is None else {"op": "clear", "name": str(name)})

    def clear_all(self):
        self.clear()

    def snapshot(self, series):
        self._em.replace(self._s, E.SeriesShadow(series))


class CustomView(View):
    """A custom kind (rendered by a plugin, JSON fallback otherwise). Data and ops are opaque."""

    __slots__ = ()

    def snapshot(self, data):
        self._em.replace(self._s, E.CustomShadow(data, True))

    def op(self, op):
        """Send one op (a dict). At verbosity 2 ops are queued and sent as one patch per frame."""
        self._op(op)

    patch = op


class _NullView:
    """Inert handle returned below verbosity 2: every method is a no-op returning the handle."""

    __slots__ = ()
    enabled = False
    id = None
    kind = None

    def __bool__(self):
        return False

    def __repr__(self):
        return "NULL_VIEW"


def _noop(self, *a, **k):
    return self


for _cls in (View, TextView, GridView, ArrayView, MapView, TreeView, GraphView, CodeView,
             MemoryView, SeriesView, CustomView):
    for _name, _val in vars(_cls).items():
        if callable(_val) and (not _name.startswith("_") or _name in ("__setitem__", "__delitem__")):
            setattr(_NullView, _name, _noop)
del _cls, _name, _val

NULL_VIEW = _NullView()
"""The shared inert handle."""
