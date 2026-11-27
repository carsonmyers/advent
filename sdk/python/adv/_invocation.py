"""How a solution is invoked: flags with ``ADV_*`` env fallback.

An exact port of ``crates/adv-protocol/src/invocation.rs``:

* ``--flag value`` or ``--flag=value``; the last occurrence wins; a trailing ``--flag`` with no
  value counts as absent; unknown flags are ignored.
* ``ADV_<FLAG>`` is the fallback; flags win.
* ``--year``/``--day`` default to 0 (unknown, for manual runs), ``--part`` to 1, ``--verbosity``
  to 0, ``--format`` to ``plain``, ``--input`` to ``real``, ``--event`` to ``aoc``.
"""

from __future__ import annotations

import os
from dataclasses import dataclass
from typing import Callable, Iterable, Optional

__all__ = ["Invocation", "InvocationError", "parse_invocation"]


class InvocationError(ValueError):
    """A flag has an invalid value (exit code 2)."""

    def __init__(self, flag: str, value: str):
        super().__init__(f"invalid value {value!r} for --{flag}")
        self.flag = flag
        self.value = value


@dataclass
class Invocation:
    event: str = "aoc"
    year: int = 0
    day: int = 0
    part: int = 1
    verbosity: int = 0
    format: str = "plain"  # "plain" | "ndjson"
    input: str = "real"  # "real" | "sample"

    @property
    def ndjson(self) -> bool:
        return self.format == "ndjson"

    def to_args(self) -> list:
        return [
            "--event", self.event, "--year", str(self.year), "--day", str(self.day),
            "--part", str(self.part), "--verbosity", str(self.verbosity),
            "--format", self.format, "--input", self.input,
        ]

    def to_env(self) -> dict:
        return {
            "ADV_EVENT": self.event, "ADV_YEAR": str(self.year), "ADV_DAY": str(self.day),
            "ADV_PART": str(self.part), "ADV_VERBOSITY": str(self.verbosity),
            "ADV_FORMAT": self.format, "ADV_INPUT": self.input,
        }


def _num(flag: str, v: str, lo: int, hi: int) -> int:
    s = v.strip()
    # Rust's `str::parse::<uN>` accepts an optional leading '+' and ASCII digits only.
    body = s[1:] if s.startswith("+") else s
    if not body or not body.isascii() or not body.isdigit():
        raise InvocationError(flag, v)
    n = int(body)
    if not lo <= n <= hi:
        raise InvocationError(flag, v)
    return n


def parse_invocation(
    args: Iterable[str],
    env: Optional[Callable[[str], Optional[str]]] = None,
) -> Invocation:
    """Parse ``args`` (without argv[0]) with ``env`` (default ``os.environ.get``) as fallback."""
    args = list(args)
    if env is None:
        env = os.environ.get

    def get(flag: str) -> Optional[str]:
        long = "--" + flag
        eq = long + "="
        found = None
        i = 0
        while i < len(args):
            a = args[i]
            if a == long:
                found = args[i + 1] if i + 1 < len(args) else None
                i += 1
            elif a.startswith(eq):
                found = a[len(eq):]
            i += 1
        if found is None:
            found = env("ADV_" + flag.upper())
        return found

    inv = Invocation()
    v = get("year")
    if v is not None:
        inv.year = _num("year", v, 0, 2**32 - 1)
    v = get("day")
    if v is not None:
        inv.day = _num("day", v, 0, 2**32 - 1)
    v = get("part")
    if v is not None:
        inv.part = _num("part", v, 0, 255)
    v = get("verbosity")
    if v is not None:
        inv.verbosity = _num("verbosity", v, 0, 255)
    v = get("format")
    if v is not None:
        if v not in ("plain", "ndjson"):
            raise InvocationError("format", v)
        inv.format = v
    v = get("input")
    if v is not None:
        if v not in ("real", "sample"):
            raise InvocationError("input", v)
        inv.input = v
    v = get("event")
    if v is not None:
        inv.event = v
    return inv
