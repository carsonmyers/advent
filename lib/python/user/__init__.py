"""user: your personal shared utility library.

Helpers you write while solving go here (or in modules next to this file) and are importable
from every Python solution as ``from user import ...``. Importing the ``adv`` SDK puts
``lib/python`` on ``sys.path``, so nothing else needs configuring. Unlike ``adv.kit`` (the
cross-language toolkit with a spec and conformance tests), this package is yours to change
freely.
"""

__all__ = ["chunks"]


def chunks(items, n):
    """Split ``items`` into consecutive lists of length ``n`` (the last may be shorter).

    >>> chunks([1, 2, 3, 4, 5], 2)
    [[1, 2], [3, 4], [5]]
    """
    items = list(items)
    return [items[i:i + n] for i in range(0, len(items), n)]
