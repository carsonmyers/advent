"""adv: the Python SDK for adv puzzle solutions (standard library only, Python 3.10+).

A solution is a script that calls :func:`run`::

    from adv import run

    def part1(inp, ctx):
        g = inp.grid()                       # kit.Grid of chars
        g.show(ctx, "map", title="Map")      # a grid view; g[p] = v patches it
        ...
        return total

    run(part1, part2)

The SDK speaks the protocol of ``crates/adv-protocol/GUIDE.md``: it parses the flags/``ADV_*``
env, reads stdin, calls the requested part on a big-stack thread and emits ``str(result)``.
The utility library lives in :mod:`adv.kit`.

Importing ``adv`` also appends the repo's ``lib/python`` (your own helpers, package ``user``)
to ``sys.path`` if it exists, so solutions only need ``sdk/python`` on ``PYTHONPATH``.
"""

from __future__ import annotations

import os
import sys
import threading
import traceback

from . import _emit
from ._emit import Emitter, encode, PROTOCOL_VERSION, SDK_NAME
from ._invocation import Invocation, InvocationError, parse_invocation
from ._views import (
    NULL_VIEW, ArrayView, CodeView, CustomView, GraphView, GridView, MapView, MemoryView,
    SeriesView, TextView, TreeView, View, grid_rows,
)
from . import kit

__version__ = "0.1.0"

__all__ = [
    "run", "run_with", "Ctx", "Input", "layout", "Invocation", "InvocationError",
    "parse_invocation", "View", "GridView", "ArrayView", "MapView", "TreeView", "GraphView",
    "CodeView", "MemoryView", "SeriesView", "TextView", "CustomView", "NULL_VIEW", "kit",
    "EXIT_OK", "EXIT_ERROR", "EXIT_USAGE", "EXIT_NOT_IMPLEMENTED", "STACK_SIZE",
    "RECURSION_LIMIT",
]


def _add_user_lib():
    here = os.path.dirname(os.path.abspath(__file__))
    candidates = []
    root = os.environ.get("ADV_ROOT")
    if root:
        candidates.append(os.path.join(root, "lib", "python"))
    candidates.append(os.path.normpath(os.path.join(here, "..", "..", "..", "lib", "python")))
    norm = {os.path.normcase(os.path.abspath(p)) for p in sys.path if p}
    for c in candidates:
        if os.path.isdir(c) and os.path.normcase(os.path.abspath(c)) not in norm:
            sys.path.append(c)
            return


_add_user_lib()

# ----------------------------------------------------------------------------- exit codes

EXIT_OK = 0
EXIT_ERROR = 1
"""The part raised an exception or returned None."""
EXIT_USAGE = 2
"""Bad invocation: an invalid flag value or an unknown part."""
EXIT_NOT_IMPLEMENTED = 3
"""The part raised ``NotImplementedError`` or returned ``NotImplemented`` (or was not given)."""

STACK_SIZE = (1 << 30) if sys.maxsize > 2**32 else (64 << 20)
"""Stack size of the thread that runs the part (only reserved address space)."""
RECURSION_LIMIT = 1_000_000 if sys.maxsize > 2**32 else 50_000


# ----------------------------------------------------------------------------- layout


class layout:
    """Layout tree helpers for :meth:`Ctx.layout`. ``h`` = side by side, ``v`` = stacked."""

    @staticmethod
    def view(id):
        return {"view": str(id)}

    @staticmethod
    def _node(c):
        return {"view": c} if isinstance(c, str) else c

    @staticmethod
    def hsplit(*children, weights=None):
        """Children side by side. ``children`` are view ids or nodes."""
        n = {"split": "h", "children": [layout._node(c) for c in children]}
        if weights:
            n["weights"] = [float(w) for w in weights]
        return n

    @staticmethod
    def vsplit(*children, weights=None):
        """Children stacked top to bottom."""
        n = {"split": "v", "children": [layout._node(c) for c in children]}
        if weights:
            n["weights"] = [float(w) for w in weights]
        return n

    row = hsplit
    column = vsplit


# ----------------------------------------------------------------------------- ctx


class Ctx:
    """Per-run context: logging, progress, values, frames, layout and view constructors.

    Everything is gated on the verbosity: ``log``/``progress``/``value`` at >= 1, views and
    frames at >= 2 (ndjson only), every patch at >= 3. Below the level each call returns after
    one integer/boolean check, and view constructors return the inert :data:`NULL_VIEW`.
    """

    def __init__(self, invocation: Invocation, emitter: Emitter):
        self.invocation = invocation
        self.verbosity = invocation.verbosity
        self.part = invocation.part
        self.is_sample = invocation.input == "sample"
        self._em = emitter
        self._log_on = emitter.verbosity >= 1
        #: True when views and frames are emitted (ndjson and verbosity >= 2).
        self.viz = emitter.views_on
        #: True when every patch is emitted (ndjson and verbosity >= 3).
        self.viz_patches = emitter.patches_on

    @classmethod
    def to_stream(cls, out, verbosity=3, err=None):
        """A Ctx writing ndjson to ``out`` (tests, notebooks)."""
        inv = Invocation(verbosity=verbosity, format="ndjson")
        return cls(inv, Emitter(verbosity, True, out, err or sys.stderr))

    @classmethod
    def silent(cls):
        """A Ctx that emits nothing (call kit functions that want a ctx outside a run)."""
        inv = Invocation()
        return cls(inv, Emitter(0, False, sys.stdout, sys.stderr))

    @property
    def emitter(self) -> Emitter:
        return self._em

    # -- logs

    def log(self, *args, level="info", sep=" "):
        """Log ``args`` joined like ``print``. Levels: trace, debug, info, warn, error."""
        if self._log_on:
            self._em.log(level, args[0] if len(args) == 1 and type(args[0]) is str
                         else sep.join(map(str, args)))

    def trace(self, *args):
        if self._log_on:
            self.log(*args, level="trace")

    def debug(self, *args):
        if self._log_on:
            self.log(*args, level="debug")

    def info(self, *args):
        if self._log_on:
            self.log(*args, level="info")

    def warn(self, *args):
        if self._log_on:
            self.log(*args, level="warn")

    def error(self, *args):
        if self._log_on:
            self.log(*args, level="error")

    def progress(self, done, total=None, label=None):
        """Progress bar (throttled to one message per 20 ms; ``done >= total`` always goes out)."""
        if self._log_on:
            self._em.progress(int(done), None if total is None else int(total),
                              None if label is None else str(label))

    def value(self, name, value):
        """A named watched value (any JSON-able value; others are stringified)."""
        if self._log_on:
            self._em.value(str(name), value)

    # -- frames and layout

    def frame(self, label=None):
        """End a timeline step. ``label`` may be a callable (only called at verbosity >= 2)."""
        if self.viz:
            if callable(label):
                label = label()
            self._em.frame(None if label is None else str(label))

    def layout(self, root):
        """Arrange views: a view id, or a node from :class:`layout` (``layout.row("a", "b")``)."""
        if self.viz:
            self._em.layout(layout._node(root))

    def flush(self):
        """Flush buffered output now."""
        self._em.flush()

    # -- views

    def _declare(self, cls, id, kind, shadow, title):
        s = self._em.declare(id, kind, shadow)
        if s is None:
            return NULL_VIEW
        if title is not None:
            s.title = str(title)
        return cls(self._em, s)

    def grid(self, id, rows=(), title=None):
        """A ``grid`` view. ``rows``: list of str (one char per cell), list of cell lists, or a
        str with newlines."""
        if not self.viz:
            return NULL_VIEW
        return self._declare(GridView, id, "grid", _emit.GridShadow(grid_rows(rows)), title)

    def array(self, id, items=(), title=None):
        if not self.viz:
            return NULL_VIEW
        return self._declare(ArrayView, id, "array", _emit.ArrayShadow(items), title)

    def map(self, id, entries=None, title=None):
        """A ``map`` view (key/value pairs; good for registers)."""
        if not self.viz:
            return NULL_VIEW
        from ._views import _entries
        return self._declare(MapView, id, "map", _emit.MapShadow(_entries(entries)), title)

    def tree(self, id, nodes=None, title=None):
        if not self.viz:
            return NULL_VIEW
        from ._views import _tree_nodes
        return self._declare(TreeView, id, "tree", _emit.TreeShadow(_tree_nodes(nodes)), title)

    def graph(self, id, title=None):
        if not self.viz:
            return NULL_VIEW
        return self._declare(GraphView, id, "graph", _emit.GraphShadow(), title)

    def code(self, id, lines=(), pc=None, title=None):
        if not self.viz:
            return NULL_VIEW
        return self._declare(CodeView, id, "code", _emit.CodeShadow([str(x) for x in lines], pc), title)

    def memory(self, id, cells=(), base=0, title=None):
        if not self.viz:
            return NULL_VIEW
        return self._declare(MemoryView, id, "memory",
                             _emit.MemoryShadow([int(c) for c in cells], int(base)), title)

    def series(self, id, title=None):
        if not self.viz:
            return NULL_VIEW
        return self._declare(SeriesView, id, "series", _emit.SeriesShadow(), title)

    def text(self, id, text="", title=None):
        if not self.viz:
            return NULL_VIEW
        return self._declare(TextView, id, "text", _emit.TextShadow(text), title)

    def custom(self, kind, id, props=None, data=None, title=None):
        """A custom-kind view (see ``adv-viz-custom``). ``data``, if given, is the first snapshot."""
        if not self.viz:
            return NULL_VIEW
        v = self._declare(CustomView, id, str(kind), _emit.CustomShadow(data, data is not None), title)
        if props:
            v._s.props = dict(props)
        return v

    def find_view(self, id):
        """The handle of a declared view ``id``, or None."""
        s = self._em.by_id.get(str(id))
        if s is None:
            return None
        cls = {"grid": GridView, "array": ArrayView, "map": MapView, "tree": TreeView,
               "graph": GraphView, "code": CodeView, "memory": MemoryView, "series": SeriesView,
               "text": TextView}.get(s.kind, CustomView)
        return cls(self._em, s)

    def send(self, msg):
        """Write a raw protocol message dict (ndjson only, no gating)."""
        self._em.send(msg)


# ----------------------------------------------------------------------------- input


class Input(str):
    """The puzzle input: a ``str`` with the kit's input-shaping functions as methods."""

    __slots__ = ()

    def lines(self):
        return kit.lines(self)

    def blocks(self):
        return kit.blocks(self)

    def sections(self):
        return kit.blocks(self)

    def words(self):
        return kit.words(self)

    def chars(self):
        return kit.chars(self)

    def ints(self):
        return kit.ints(self)

    def uints(self):
        return kit.uints(self)

    def floats(self):
        return kit.floats(self)

    def int_rows(self):
        return kit.int_rows(self)

    def grid(self, f=None):
        """``kit.Grid`` of chars, or of ``f(char)`` when ``f`` is given."""
        return kit.grid(self) if f is None else kit.Grid.parse_with(self, f)

    def digit_grid(self):
        return kit.digit_grid(self)

    def parse(self, pattern):
        return kit.parse(pattern, self)

    def parse_lines(self, pattern):
        return kit.parse_lines(pattern, self)


# ----------------------------------------------------------------------------- run


def _where(tb):
    if tb is None:
        return ""
    while tb.tb_next is not None:
        tb = tb.tb_next
    return f" (at {os.path.basename(tb.tb_frame.f_code.co_filename)}:{tb.tb_lineno})"


def run_with(inv: Invocation, text: str, part1, part2=None, out=None, err=None) -> int:
    """The testable core of :func:`run` (no argv, stdin or thread). Returns the exit code."""
    out = sys.stdout if out is None else out
    err = sys.stderr if err is None else err
    em = Emitter(inv.verbosity, inv.ndjson, out, err)
    em.hello()
    ctx = Ctx(inv, em)
    part = inv.part
    if part not in (1, 2):
        em.finish()
        em.error(f"unknown part {part} (expected 1 or 2)")
        return EXIT_USAGE
    fn = part1 if part == 1 else part2
    if fn is None:
        em.finish()
        em.error(f"part {part} is not implemented yet")
        return EXIT_NOT_IMPLEMENTED
    try:
        result = fn(Input(text), ctx)
    except NotImplementedError as e:
        em.finish()
        detail = f": {e}" if str(e) else ""
        em.error(f"part {part} is not implemented yet{detail}{_where(e.__traceback__)}")
        return EXIT_NOT_IMPLEMENTED
    except SystemExit as e:
        em.finish()
        code = e.code if isinstance(e.code, int) else (0 if e.code is None else EXIT_ERROR)
        if code:
            em.error(f"part {part} called sys.exit({e.code!r})")
        else:
            em.flush()
        return code
    except BaseException as e:  # noqa: BLE001 - report everything, including RecursionError
        em.finish()
        try:
            # A RecursionError traceback can be a million frames deep: keep the innermost ones.
            limit = -40 if isinstance(e, RecursionError) else None
            err.write("".join(traceback.format_exception(type(e), e, e.__traceback__, limit=limit)))
        except (OSError, ValueError):
            pass
        msg = f"part {part} raised {type(e).__name__}"
        if str(e):
            msg += f": {e}"
        em.error(msg + _where(e.__traceback__))
        return EXIT_ERROR
    if result is NotImplemented:
        em.finish()
        em.error(f"part {part} is not implemented yet")
        return EXIT_NOT_IMPLEMENTED
    if result is None:
        em.finish()
        em.error(f"part {part} returned None (missing return?)")
        return EXIT_ERROR
    em.finish()
    em.answer(str(result))
    return EXIT_OK


def _setup_streams():
    for s in (sys.stdout, sys.stderr):
        try:
            s.reconfigure(encoding="utf-8", errors="backslashreplace", newline="\n")
        except (AttributeError, ValueError, OSError):
            pass


def _silence_stdout():
    """After a broken pipe, point fd 1 at devnull so interpreter shutdown doesn't complain."""
    try:
        devnull = os.open(os.devnull, os.O_WRONLY)
        os.dup2(devnull, sys.stdout.fileno())
    except (OSError, ValueError, AttributeError):
        pass


def run(part1, part2=None):
    """Run a solution: parse the invocation, read stdin, call the requested part, emit its answer.

    * ``--format ndjson`` (the companion): ``hello``, gated logs/views, then ``answer``.
    * ``--format plain`` (default; manual runs): only the answer on stdout; logs go to stderr at
      verbosity >= 1. ``--year``/``--day`` default to 0.
    * Exit codes: 0 ok, 1 the part raised (or returned None), 2 bad flags / unknown part,
      3 not implemented (``NotImplementedError``, ``NotImplemented``, or ``part2`` omitted).

    The part runs on a thread with a :data:`STACK_SIZE` stack and the recursion limit raised to
    :data:`RECURSION_LIMIT`, because deep recursion is common in AoC.
    """
    try:
        inv = parse_invocation(sys.argv[1:])
    except InvocationError as e:
        print(f"adv: {e}", file=sys.stderr)
        sys.exit(EXIT_USAGE)
    _setup_streams()
    try:
        data = sys.stdin.buffer.read()
    except (OSError, AttributeError, ValueError) as e:
        print(f"adv: reading stdin: {e}", file=sys.stderr)
        data = b""
    text = data.decode("utf-8", errors="replace")
    if text.startswith("﻿"):
        text = text[1:]

    result = [EXIT_ERROR]

    def worker():
        result[0] = run_with(inv, text, part1, part2, sys.stdout, sys.stderr)

    if sys.getrecursionlimit() < RECURSION_LIMIT:
        sys.setrecursionlimit(RECURSION_LIMIT)
    old = threading.stack_size()
    t = None
    # Windows caps thread stacks below 256 MiB; POSIX accepts the full STACK_SIZE.
    for size in (STACK_SIZE, 512 << 20, (256 << 20) - (64 << 10), 64 << 20):
        try:
            threading.stack_size(size)
            t = threading.Thread(target=worker, name="solution", daemon=True)
            t.start()
            break
        except (ValueError, RuntimeError, MemoryError):
            t = None
    try:
        threading.stack_size(old)
    except ValueError:
        pass
    if t is None:
        worker()
    else:
        try:
            t.join()
        except KeyboardInterrupt:
            os._exit(130)
    code = result[0]
    try:
        sys.stdout.flush()
    except (OSError, ValueError):
        _silence_stdout()
    sys.exit(code)
