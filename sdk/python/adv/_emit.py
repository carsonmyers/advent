"""The output side of the SDK: one shared :class:`Emitter` per run, plus per-kind view mirrors.

Output rules (identical to the Rust SDK, ``crates/adv-sdk/src/emit.rs``):

* Every message is one compact JSON line (``separators=(',', ':')``, no ASCII escaping) written to
  ``out``. The stream is flushed at most every 50 ms when a message completes, and always at the
  end (answer/error), never per line.
* Consecutive patch ops for the same view are **coalesced** into one ``patch`` line (up to 1024
  ops). Any other message closes the open line first, so the order is exact.
* Gating: ``log``/``progress``/``value`` at verbosity >= 1; ``view``/``snapshot``/``frame``/
  ``layout`` at >= 2 (ndjson only); every ``patch`` at >= 3. At verbosity 2 each view keeps a
  mirror (*shadow*) that every op updates; a data change re-sends a ``snapshot`` at the next
  ``frame()`` followed by one patch that re-applies the sticky decorations (highlights, markers,
  pointers, annotations); a decoration-only change sends one patch that clears the highlights and
  re-sends the current ones.
* Views are declared lazily: the ``view`` + initial ``snapshot`` lines are written right before
  the next output, so builder calls (``.title()``, ``.palette()``) are free.
* Progress is throttled to one message per 20 ms; the last suppressed one is sent at the end, and
  ``done >= total`` always goes out.
* I/O errors (the companion closed the pipe) are swallowed and output stops.
"""

from __future__ import annotations

import json
import time
from json.encoder import encode_basestring as _jstr

PROTOCOL_VERSION = 1
SDK_NAME = "python/0.1.0"

FLUSH_INTERVAL = 0.05
PROGRESS_INTERVAL = 0.02
MAX_OPS_PER_LINE = 1024


def _default(o):
    if isinstance(o, (set, frozenset)):
        try:
            return sorted(o)
        except TypeError:
            return list(o)
    to_json = getattr(o, "to_json", None)
    if callable(to_json):
        return to_json()
    if hasattr(o, "__iter__"):
        return list(o)
    return str(o)


_encoder = json.JSONEncoder(ensure_ascii=False, separators=(",", ":"), default=_default)
encode = _encoder.encode
"""Compact JSON encoding used for every message (``{"$adv":"answer","value":"7"}``)."""


# ----------------------------------------------------------------------------- highlight model


class Marks:
    """Latest style per target; ``clear(style)`` drops the targets whose style is ``style``."""

    __slots__ = ("map",)

    def __init__(self):
        self.map = {}

    def add(self, keys, style):
        m = self.map
        for k in keys:
            m[k] = style

    def clear(self, style=None):
        if style is None:
            self.map.clear()
        else:
            self.map = {k: s for k, s in self.map.items() if s != style}

    def groups(self):
        """``[(style, sorted targets)]`` sorted by style name."""
        by = {}
        for k, s in self.map.items():
            by.setdefault(s, []).append(k)
        out = []
        for s in sorted(by):
            ks = by[s]
            try:
                ks.sort()
            except TypeError:
                ks.sort(key=repr)
            out.append((s, ks))
        return out


def _pairs(items):
    return [tuple(c) for c in items]


def _clear(style):
    return {"op": "clear_highlight"} if style is None else {"op": "clear_highlight", "style": style}


# ----------------------------------------------------------------------------- shadows
# Each shadow implements: apply(op) -> True for a data change / False for decoration only,
# data() -> snapshot data, decorations(after_snapshot) -> [op], has_snapshot.


class TextShadow:
    has_snapshot = True

    def __init__(self, text=""):
        self.text = str(text)

    def apply(self, op):
        if op["op"] == "set":
            self.text = op["text"]
        elif op["op"] == "append":
            self.text += op["text"]
        return True

    def data(self):
        return {"text": self.text}

    def decorations(self, after_snapshot):
        return []


class GridShadow:
    has_snapshot = True

    def __init__(self, rows):
        rows = [list(r) for r in rows]
        self.h = len(rows)
        self.w = max((len(r) for r in rows), default=0)
        for r in rows:
            if len(r) < self.w:
                r.extend([" "] * (self.w - len(r)))
        self.cells = rows
        self.marks = Marks()
        self.markers = {}

    def set(self, x, y, v):
        if 0 <= x < self.w and 0 <= y < self.h:
            self.cells[y][x] = v

    def apply(self, op):
        o = op["op"]
        if o == "set":
            self.set(op["x"], op["y"], op["v"])
        elif o == "set_many":
            for x, y, v in op["cells"]:
                self.set(x, y, v)
        elif o == "fill":
            v = op["v"]
            self.cells = [[v] * self.w for _ in range(self.h)]
        elif o == "resize":
            w, h = op["width"], op["height"]
            fill = op.get("fill")
            fill = " " if fill is None else fill
            cells = [[fill] * w for _ in range(h)]
            for y in range(min(h, self.h)):
                row = self.cells[y]
                for x in range(min(w, self.w)):
                    cells[y][x] = row[x]
            self.w, self.h, self.cells = w, h, cells
        elif o == "highlight":
            self.marks.add(_pairs(op["cells"]), op["style"])
            return False
        elif o == "clear_highlight":
            self.marks.clear(op.get("style"))
            return False
        elif o == "marker":
            self.markers[(op["x"], op["y"])] = (op["label"], op.get("style"))
            return False
        elif o == "clear_markers":
            self.markers.clear()
            return False
        return True

    def data(self):
        cells = self.cells
        if all(len(c) == 1 for row in cells for c in row):
            return {"rows": ["".join(row) for row in cells]}
        return {"cells": [list(row) for row in cells]}

    def decorations(self, after_snapshot):
        ops = []
        if not after_snapshot:
            ops.append({"op": "clear_highlight"})
            ops.append({"op": "clear_markers"})
        for style, cells in self.marks.groups():
            ops.append({"op": "highlight", "cells": cells, "style": style})
        for (x, y) in sorted(self.markers):
            label, style = self.markers[(x, y)]
            op = {"op": "marker", "x": x, "y": y, "label": label}
            if style is not None:
                op["style"] = style
            ops.append(op)
        return ops


class ArrayShadow:
    has_snapshot = True

    def __init__(self, items=()):
        self.items = list(items)
        self.pointers = {}
        self.marks = Marks()

    def apply(self, op):
        o = op["op"]
        it = self.items
        if o == "set":
            i = op["i"]
            if 0 <= i < len(it):
                it[i] = op["v"]
        elif o == "push":
            it.append(op["v"])
        elif o == "pop":
            if it:
                it.pop()
        elif o == "insert":
            it.insert(min(op["i"], len(it)), op["v"])
        elif o == "remove":
            if 0 <= op["i"] < len(it):
                del it[op["i"]]
        elif o == "swap":
            i, j = op["i"], op["j"]
            if 0 <= i < len(it) and 0 <= j < len(it):
                it[i], it[j] = it[j], it[i]
        elif o == "pointer":
            if op["i"] is None:
                self.pointers.pop(op["name"], None)
            else:
                self.pointers[op["name"]] = op["i"]
        elif o == "highlight":
            self.marks.add(op["indices"], op["style"])
            return False
        elif o == "clear_highlight":
            self.marks.clear(op.get("style"))
            return False
        return True

    def data(self):
        return {"items": list(self.items)}

    def decorations(self, after_snapshot):
        ops = []
        if not after_snapshot:
            ops.append({"op": "clear_highlight"})
        else:
            for name in sorted(self.pointers):
                ops.append({"op": "pointer", "name": name, "i": self.pointers[name]})
        for style, idx in self.marks.groups():
            ops.append({"op": "highlight", "indices": idx, "style": style})
        return ops


class MapShadow:
    has_snapshot = True

    def __init__(self, entries=()):
        self.entries = {}
        for k, v in entries:
            self.entries[k] = v
        self.marks = Marks()

    def apply(self, op):
        o = op["op"]
        if o == "set":
            self.entries[op["k"]] = op["v"]
        elif o == "del":
            self.entries.pop(op["k"], None)
        elif o == "clear":
            self.entries.clear()
        elif o == "highlight":
            self.marks.add(op["keys"], op["style"])
            return False
        elif o == "clear_highlight":
            self.marks.clear(op.get("style"))
            return False
        return True

    def data(self):
        return {"entries": [[k, v] for k, v in self.entries.items()]}

    def decorations(self, after_snapshot):
        ops = [] if after_snapshot else [{"op": "clear_highlight"}]
        for style, keys in self.marks.groups():
            ops.append({"op": "highlight", "keys": keys, "style": style})
        return ops


class TreeShadow:
    has_snapshot = True

    def __init__(self, nodes=()):
        self.nodes = {}  # id -> [label, parent]
        for n in nodes:
            self.nodes[n["id"]] = [n["label"], n.get("parent")]
        self.marks = Marks()

    def apply(self, op):
        o = op["op"]
        if o == "add_node":
            self.nodes[op["id"]] = [op["label"], op.get("parent")]
        elif o == "set_label":
            n = self.nodes.get(op["id"])
            if n is not None:
                n[0] = op["label"]
        elif o == "remove":
            gone = {op["id"]}
            while True:
                before = len(gone)
                for nid, (_, parent) in self.nodes.items():
                    if parent is not None and parent in gone:
                        gone.add(nid)
                if len(gone) == before:
                    break
            self.nodes = {k: v for k, v in self.nodes.items() if k not in gone}
        elif o == "highlight":
            self.marks.add(op["ids"], op["style"])
            return False
        elif o == "clear_highlight":
            self.marks.clear(op.get("style"))
            return False
        return True

    def data(self):
        out = []
        for nid, (label, parent) in self.nodes.items():
            n = {"id": nid, "label": label}
            if parent is not None:
                n["parent"] = parent
            out.append(n)
        return {"nodes": out}

    def decorations(self, after_snapshot):
        ops = [] if after_snapshot else [{"op": "clear_highlight"}]
        for style, ids in self.marks.groups():
            ops.append({"op": "highlight", "ids": ids, "style": style})
        return ops


class GraphShadow:
    has_snapshot = True

    def __init__(self, nodes=(), edges=()):
        self.nodes = {}
        for n in nodes:
            self.nodes[n["id"]] = dict(n)
        self.edges = [dict(e) for e in edges]
        self.node_marks = Marks()
        self.edge_marks = Marks()

    def apply(self, op):
        o = op["op"]
        if o == "add_node":
            n = op["node"]
            self.nodes[n["id"]] = dict(n)
        elif o == "add_edge":
            self.edges.append(dict(op["edge"]))
        elif o == "remove_node":
            i = op["id"]
            self.nodes.pop(i, None)
            self.edges = [e for e in self.edges if e["from"] != i and e["to"] != i]
        elif o == "remove_edge":
            f, t = op["from"], op["to"]
            self.edges = [e for e in self.edges if not (e["from"] == f and e["to"] == t)]
        elif o == "set_label":
            n = self.nodes.get(op["id"])
            if n is not None:
                n["label"] = op["label"]
        elif o == "highlight":
            self.node_marks.add(op.get("nodes", ()), op["style"])
            self.edge_marks.add(_pairs(op.get("edges", ())), op["style"])
            return False
        elif o == "clear_highlight":
            self.node_marks.clear(op.get("style"))
            self.edge_marks.clear(op.get("style"))
            return False
        return True

    def data(self):
        return {"nodes": list(self.nodes.values()), "edges": list(self.edges)}

    def decorations(self, after_snapshot):
        ops = [] if after_snapshot else [{"op": "clear_highlight"}]
        by = {}
        for s, n in self.node_marks.groups():
            by.setdefault(s, [[], []])[0] = n
        for s, e in self.edge_marks.groups():
            by.setdefault(s, [[], []])[1] = e
        for s in sorted(by):
            ops.append({"op": "highlight", "nodes": by[s][0], "edges": by[s][1], "style": s})
        return ops


class CodeShadow:
    has_snapshot = True

    def __init__(self, lines=(), pc=None):
        self.lines = list(lines)
        self.pc = pc
        self.annotations = {}
        self.marks = Marks()

    def apply(self, op):
        o = op["op"]
        ls = self.lines
        if o == "pc":
            self.pc = op["line"]
        elif o == "edit_line":
            if 0 <= op["line"] < len(ls):
                ls[op["line"]] = op["text"]
        elif o == "insert_line":
            ls.insert(min(op["line"], len(ls)), op["text"])
        elif o == "delete_line":
            if 0 <= op["line"] < len(ls):
                del ls[op["line"]]
        elif o == "annotate":
            if op["text"]:
                self.annotations[op["line"]] = op["text"]
            else:
                self.annotations.pop(op["line"], None)
        elif o == "highlight":
            self.marks.add(op["lines"], op["style"])
            return False
        elif o == "clear_highlight":
            self.marks.clear(op.get("style"))
            return False
        return True

    def data(self):
        d = {"lines": list(self.lines)}
        if self.pc is not None:
            d["pc"] = self.pc
        return d

    def decorations(self, after_snapshot):
        ops = []
        if not after_snapshot:
            ops.append({"op": "clear_highlight"})
        else:
            for line in sorted(self.annotations):
                ops.append({"op": "annotate", "line": line, "text": self.annotations[line]})
        for style, lines in self.marks.groups():
            ops.append({"op": "highlight", "lines": lines, "style": style})
        return ops


class MemoryShadow:
    has_snapshot = True

    def __init__(self, cells=(), base=0):
        self.cells = list(cells)
        self.base = base
        self.pointers = {}
        self.marks = Marks()

    def apply(self, op):
        o = op["op"]
        if o == "set":
            addr, v = op["addr"], op["v"]
            c = self.cells
            if not c:
                self.base = addr
            if addr < self.base:
                c[0:0] = [0] * (self.base - addr)
                self.base = addr
            i = addr - self.base
            if i >= len(c):
                c.extend([0] * (i + 1 - len(c)))
            c[i] = v
        elif o == "pointer":
            if op["addr"] is None:
                self.pointers.pop(op["name"], None)
            else:
                self.pointers[op["name"]] = op["addr"]
        elif o == "highlight":
            self.marks.add(op["addrs"], op["style"])
            return False
        elif o == "clear_highlight":
            self.marks.clear(op.get("style"))
            return False
        return True

    def data(self):
        return {"cells": list(self.cells), "base": self.base}

    def decorations(self, after_snapshot):
        ops = []
        if not after_snapshot:
            ops.append({"op": "clear_highlight"})
        else:
            for name in sorted(self.pointers):
                ops.append({"op": "pointer", "name": name, "addr": self.pointers[name]})
        for style, addrs in self.marks.groups():
            ops.append({"op": "highlight", "addrs": addrs, "style": style})
        return ops


class SeriesShadow:
    has_snapshot = True

    def __init__(self, series=None):
        self.series = {k: [float(x) for x in v] for k, v in (series or {}).items()}

    def apply(self, op):
        o = op["op"]
        if o == "push":
            self.series.setdefault(op["name"], []).append(op["v"])
        elif o == "clear":
            name = op.get("name")
            if name is None:
                self.series.clear()
            else:
                self.series.pop(name, None)
        return True

    def data(self):
        return {"series": {k: list(self.series[k]) for k in sorted(self.series)}}

    def decorations(self, after_snapshot):
        return []


class CustomShadow:
    """Opaque: the last snapshot plus the ops queued since the last frame (verbosity 2)."""

    def __init__(self, data=None, has_data=False):
        self.value = data
        self.has_snapshot = has_data
        self.pending = []

    def apply(self, op):
        self.pending.append(op)
        return False

    def data(self):
        return self.value

    def decorations(self, after_snapshot):
        return []


# ----------------------------------------------------------------------------- emitter


class Slot:
    __slots__ = ("id", "kind", "title", "props", "shadow", "declared", "data_dirty", "deco_dirty",
                 "prefix", "id_json")

    def __init__(self, id, kind, shadow):
        self.id = id
        self.kind = kind
        self.title = None
        self.props = None
        self.shadow = shadow
        self.declared = False
        self.data_dirty = False
        self.deco_dirty = False
        self.id_json = _jstr(id)
        self.prefix = '{"$adv":"patch","id":' + self.id_json + ',"ops":['


_LEVEL_PREFIX = {"info": "", "trace": "[trace] ", "debug": "[debug] ", "warn": "[warn] ",
                 "error": "[error] "}


class Emitter:
    """Shared output handle. ``out``/``err`` are text streams (``write``/``flush``)."""

    def __init__(self, verbosity, ndjson, out, err, clock=time.monotonic):
        self.verbosity = verbosity
        self.ndjson = ndjson
        self.views_on = ndjson and verbosity >= 2
        self.patches_on = ndjson and verbosity >= 3
        self.out = out
        self.err = err
        self.clock = clock
        self.slots = []
        self.by_id = {}
        self.pending_decl = False
        self.open_slot = None
        self.ops = []
        self.last_flush = clock()
        self.last_progress = None
        self.pending_progress = None
        self.broken = False

    # -- low level

    def _write(self, s):
        if self.broken:
            return
        try:
            self.out.write(s)
        except (OSError, ValueError):
            self.broken = True

    def flush_now(self):
        self.last_flush = self.clock()
        if self.broken:
            return
        try:
            self.out.flush()
        except (OSError, ValueError):
            self.broken = True

    def _maybe_flush(self):
        if self.clock() - self.last_flush >= FLUSH_INTERVAL:
            self.flush_now()

    def close_patch(self):
        s = self.open_slot
        if s is not None:
            self.open_slot = None
            ops = self.ops
            self.ops = []
            self._write(s.prefix + ",".join(ops) + "]}\n")

    def _begin(self):
        self.close_patch()
        if self.pending_decl:
            self._declare_pending()

    def write_msg(self, msg):
        if self.broken:
            return
        self._begin()
        self._write(encode(msg) + "\n")
        self._maybe_flush()

    def flush(self):
        self.close_patch()
        self.flush_now()

    def _declare_pending(self):
        self.pending_decl = False
        for s in self.slots:
            if s.declared:
                continue
            s.declared = True
            s.data_dirty = s.deco_dirty = False
            m = {"$adv": "view", "id": s.id, "kind": s.kind}
            if s.title is not None:
                m["title"] = s.title
            if s.props:
                m["props"] = s.props
            self._write(encode(m) + "\n")
            if s.shadow.has_snapshot:
                self._write_snapshot(s)

    def _write_snapshot(self, s):
        self._write('{"$adv":"snapshot","id":' + s.id_json + ',"data":' + encode(s.shadow.data()) + "}\n")
        self._write_patch_line(s, s.shadow.decorations(True))

    def _write_patch_line(self, s, ops):
        if ops:
            self._write(s.prefix + ",".join(map(encode, ops)) + "]}\n")

    def _write_op(self, s, op_json):
        if self.open_slot is not s:
            self._begin()
            self.open_slot = s
        ops = self.ops
        ops.append(op_json)
        if len(ops) >= MAX_OPS_PER_LINE:
            self.close_patch()
            self._maybe_flush()

    def _sync_dirty(self):
        self._begin()
        for s in self.slots:
            if not s.declared or not (s.data_dirty or s.deco_dirty):
                continue
            data = s.data_dirty
            s.data_dirty = s.deco_dirty = False
            sh = s.shadow
            if isinstance(sh, CustomShadow):
                pending, sh.pending = sh.pending, []
                if sh.has_snapshot and data:
                    self._write_snapshot(s)
                self._write_patch_line(s, pending)
                continue
            if data:
                self._write_snapshot(s)
            else:
                self._write_patch_line(s, sh.decorations(False))

    # -- messages

    def hello(self):
        if self.ndjson:
            self.write_msg({"$adv": "hello", "protocol": PROTOCOL_VERSION, "sdk": SDK_NAME})

    def send(self, msg):
        """Write a raw protocol message (ndjson only, no gating)."""
        if self.ndjson:
            self.write_msg(msg)

    def log(self, level, msg):
        if self.verbosity < 1:
            return
        if self.ndjson:
            self.write_msg({"$adv": "log", "level": level, "msg": msg})
        else:
            try:
                self.err.write(_LEVEL_PREFIX.get(level, "") + msg + "\n")
            except (OSError, ValueError):
                pass

    def progress(self, done, total=None, label=None):
        if self.verbosity < 1 or not self.ndjson:
            return
        m = {"$adv": "progress", "done": done}
        if total is not None:
            m["total"] = total
        if label is not None:
            m["label"] = label
        now = self.clock()
        last = total is not None and done >= total
        if not last and self.last_progress is not None and now - self.last_progress < PROGRESS_INTERVAL:
            self.pending_progress = m
            return
        self.last_progress = now
        self.pending_progress = None
        self.write_msg(m)

    def value(self, name, value):
        if self.verbosity >= 1 and self.ndjson:
            self.write_msg({"$adv": "value", "name": name, "value": value})

    def frame(self, label=None):
        if not self.views_on:
            return
        self._sync_dirty()
        self.write_msg({"$adv": "frame"} if label is None else {"$adv": "frame", "label": label})

    def layout(self, root):
        if self.views_on:
            self.write_msg({"$adv": "layout", "root": root})

    # -- views

    def declare(self, id, kind, shadow):
        """Declare (or re-declare) a view; returns its :class:`Slot`, or None if views are off."""
        if not self.views_on:
            return None
        id = str(id)
        s = Slot(id, kind, shadow)
        old = self.by_id.get(id)
        if old is not None:
            if self.open_slot is old:
                self.close_patch()
            self.slots[self.slots.index(old)] = s
        else:
            self.slots.append(s)
        self.by_id[id] = s
        self.pending_decl = True
        return s

    def set_meta(self, s):
        """Title/props changed: re-declare (with a snapshot of the mirror) before the next output."""
        if self.open_slot is s:
            self.close_patch()
        s.declared = False
        self.pending_decl = True

    def op(self, s, op):
        if self.pending_decl:
            self.close_patch()
            self._declare_pending()
        if self.patches_on:
            self._write_op(s, encode(op))
            if not isinstance(s.shadow, CustomShadow):
                s.shadow.apply(op)
        elif s.shadow.apply(op):
            s.data_dirty = True
        else:
            s.deco_dirty = True

    def grid_set(self, s, x, y, v):
        """Fast path for the hottest op (``Grid.set`` on a shown grid)."""
        if self.pending_decl:
            self.close_patch()
            self._declare_pending()
        sh = s.shadow
        if 0 <= x < sh.w and 0 <= y < sh.h:
            sh.cells[y][x] = v
        if self.patches_on:
            self._write_op(s, '{"op":"set","x":%d,"y":%d,"v":%s}' % (x, y, _jstr(v)))
        else:
            s.data_dirty = True

    def replace(self, s, shadow):
        """Replace the view's whole state (explicit snapshot)."""
        if self.open_slot is s:
            self.close_patch()
        s.shadow = shadow
        if not s.declared:
            return  # the pending declaration carries the new snapshot
        if self.patches_on:
            self._begin()
            self._write_snapshot(s)
        else:
            s.data_dirty = True

    def finish(self):
        """End of the part: declare pending views, send changed views (no frame), last progress."""
        if self.views_on:
            self._sync_dirty()
        if self.pending_progress is not None:
            m, self.pending_progress = self.pending_progress, None
            self.write_msg(m)
        self.close_patch()

    def answer(self, value):
        if self.ndjson:
            self.write_msg({"$adv": "answer", "value": value})
        else:
            self.close_patch()
            self._write(value + "\n")
        self.flush_now()

    def error(self, msg):
        if self.ndjson:
            self.write_msg({"$adv": "error", "msg": msg})
        self.flush_now()
        try:
            self.err.write("error: " + msg + "\n")
            self.err.flush()
        except (OSError, ValueError):
            pass
