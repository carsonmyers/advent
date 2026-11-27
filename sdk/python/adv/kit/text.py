"""Input shaping (KIT.md section 1): lines, blocks, words, chars, ints, uints, floats, int_rows,
grid, digit_grid, parse, parse_lines."""

from __future__ import annotations

import functools
import re
from typing import List, Optional, Union

__all__ = [
    "lines", "blocks", "sections", "words", "chars", "ints", "uints", "floats", "int_rows",
    "grid", "digit_grid", "parse", "parse_lines", "Pattern", "PatternError",
]


def lines(text: str) -> List[str]:
    """Split on ``\\n``, strip one trailing ``\\r`` per line, drop trailing empty lines."""
    out = text.split("\n")
    if "\r" in text:
        out = [ln[:-1] if ln.endswith("\r") else ln for ln in out]
    while out and out[-1] == "":
        out.pop()
    return out


def blocks(text: str) -> List[str]:
    """Blocks separated by one or more blank lines, each joined with ``\\n``. Empty blocks dropped."""
    out = []
    cur = []
    for ln in text.split("\n"):
        if ln.endswith("\r"):
            ln = ln[:-1]
        if ln == "":
            if cur:
                out.append("\n".join(cur))
                cur = []
        else:
            cur.append(ln)
    if cur:
        out.append("\n".join(cur))
    return out


sections = blocks


def words(text: str) -> List[str]:
    """Split on any whitespace."""
    return text.split()


def chars(s: str) -> List[str]:
    """The characters (code points) of ``s``."""
    return list(s)


# A '-' is a sign only if the character before it is not alphanumeric (or it starts the text).
_INT = re.compile(r"(?<![^\W_])-[0-9]+|[0-9]+")
_UINT = re.compile(r"[0-9]+")
_FLOAT = re.compile(r"(?<![^\W_])-[0-9]+(?:\.[0-9]+)?|[0-9]+(?:\.[0-9]+)?")


def ints(text: str) -> List[int]:
    """Every integer in ``text``; ``x=-3`` gives -3, ``5-8`` gives 5, 8."""
    return list(map(int, _INT.findall(text)))


def uints(text: str) -> List[int]:
    """Every run of digits (signs ignored)."""
    return list(map(int, _UINT.findall(text)))


def floats(text: str) -> List[float]:
    """Like :func:`ints` but matches ``\\d+(\\.\\d+)?``."""
    return list(map(float, _FLOAT.findall(text)))


def int_rows(text: str) -> List[List[int]]:
    """:func:`ints` of each of :func:`lines`; empty lines give ``[]``."""
    f = _INT.findall
    return [list(map(int, f(ln))) for ln in lines(text)]


def grid(text: str):
    """A ``Grid`` of single-char strings; short rows are padded with ``" "``."""
    from .grids import Grid
    return Grid.parse(text)


def digit_grid(text: str):
    """A ``Grid`` of digit values; non-digits become -1."""
    from .grids import Grid
    return Grid.parse_with(text, lambda c: ord(c) - 48 if "0" <= c <= "9" else -1, pad=" ")


# ----------------------------------------------------------------------------- parse


class PatternError(ValueError):
    """An invalid :func:`parse` pattern."""


_KINDS = {"": (r"(.*?)", str), "d": (r"(-?[0-9]+)", int), "f": (r"(-?[0-9]+(?:\.[0-9]+)?)", float),
          "w": (r"(\S+)", str)}


class Pattern:
    """A compiled :func:`parse` pattern; reuse it in hot loops (``Pattern(p).parse(s)``)."""

    __slots__ = ("re", "convs", "names", "source")

    def __init__(self, pattern: str):
        self.source = pattern
        out = []
        convs = []
        names = []
        lit = []
        i = 0
        n = len(pattern)
        while i < n:
            c = pattern[i]
            if c == "{" and pattern.startswith("{{", i):
                lit.append("{")
                i += 2
            elif c == "}" and pattern.startswith("}}", i):
                lit.append("}")
                i += 2
            elif c == "}":
                raise PatternError(f"unmatched '}}' in {pattern!r}")
            elif c == "{":
                j = pattern.find("}", i + 1)
                if j < 0:
                    raise PatternError(f"unclosed '{{' in {pattern!r}")
                spec = pattern[i + 1:j]
                name, _, ty = spec.partition(":")
                if ty not in _KINDS:
                    raise PatternError(f"unknown type {ty!r} in {{{spec}}}")
                if name and not all(ch.isalnum() or ch == "_" for ch in name):
                    raise PatternError(f"bad placeholder name {name!r}")
                out.append(re.escape("".join(lit)))
                lit = []
                rx, conv = _KINDS[ty]
                out.append(rx)
                convs.append(conv)
                names.append(name or None)
                i = j + 1
            else:
                lit.append(c)
                i += 1
        out.append(re.escape("".join(lit)))
        named = sum(1 for x in names if x)
        if named and named != len(names):
            raise PatternError(f"mixes named and unnamed placeholders: {pattern!r}")
        self.names = names if named else None
        self.convs = convs
        self.re = re.compile("".join(out), re.DOTALL)

    def parse(self, s: str) -> Optional[Union[list, dict]]:
        """Match the **whole** string: a list (unnamed) or dict (named) of typed values, or None."""
        m = self.re.fullmatch(s)
        if m is None:
            return None
        vals = [conv(v) for conv, v in zip(self.convs, m.groups())]
        if self.names is None:
            return vals
        return dict(zip(self.names, vals))

    __call__ = parse

    def __repr__(self):
        return f"Pattern({self.source!r})"


@functools.lru_cache(maxsize=256)
def _compiled(pattern: str) -> Pattern:
    return Pattern(pattern)


def parse(pattern: str, s: str):
    """scanf-style parse: ``parse("{:d},{:d} -> {x:d}", s)``. Placeholders: ``{}`` (lazy str),
    ``{:d}`` int, ``{:f}`` float, ``{:w}`` non-space word; ``{name:d}`` gives a dict.
    ``{{``/``}}`` are literal braces. The whole string must match, else None."""
    return _compiled(pattern).parse(s)


def parse_lines(pattern: str, text: str) -> list:
    """:func:`parse` applied to each of :func:`lines`."""
    p = _compiled(pattern).parse
    return [p(ln) for ln in lines(text)]
