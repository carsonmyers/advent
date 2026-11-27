"""adv.kit: the puzzle toolkit (``sdk/spec/KIT.md``), idiomatic Python, standard library only.

``from adv.kit import *`` brings in everything:

* input shaping: ``lines``, ``blocks``/``sections``, ``words``, ``chars``, ``ints``, ``uints``,
  ``floats``, ``int_rows``, ``grid``, ``digit_grid``, ``parse``, ``parse_lines``, ``Pattern``
* structures: ``Grid``, ``Point``, ``Dir``, ``manhattan``, ``Counter``, ``DefaultMap``,
  ``Interval``, ``IntervalSet``, ``UnionFind``
* algorithms: ``bfs``, ``dfs``, ``dijkstra``, ``astar``, ``flood_fill``, ``regions``,
  ``topo_sort``, ``find_cycle``, ``nth_state``, ``memoize``, ``gcd``, ``lcm``, ``crt``,
  ``shoelace``, ``lattice_points``, ``combinations``, ``permutations``, ``binary_search``
* instrumentation: ``Grid.show(ctx, id)``, ``Viz`` / ``viz=(ctx, id)`` on the searches

The kit never imports the protocol layer; instrumentation uses whatever ``ctx`` it is given.
"""

from .text import (
    lines, blocks, sections, words, chars, ints, uints, floats, int_rows, grid, digit_grid,
    parse, parse_lines, Pattern, PatternError,
)
from .geom import Point, Dir, manhattan, DIRS4, DIRS8
from .grids import Grid
from .colls import Counter, DefaultMap, Interval, IntervalSet, UnionFind
from .search import (
    SearchResult, AStarResult, bfs, dfs, dijkstra, astar, flood_fill, regions, topo_sort,
)
from .mathx import (
    gcd, lcm, egcd, mod_inv, crt, shoelace, lattice_points, LatticePoints, binary_search,
    find_cycle, nth_state, memoize, combinations, permutations,
)
from .viz import Viz, viz_pos

__all__ = [
    "lines", "blocks", "sections", "words", "chars", "ints", "uints", "floats", "int_rows",
    "grid", "digit_grid", "parse", "parse_lines", "Pattern", "PatternError",
    "Point", "Dir", "manhattan", "DIRS4", "DIRS8", "Grid",
    "Counter", "DefaultMap", "Interval", "IntervalSet", "UnionFind",
    "SearchResult", "AStarResult", "bfs", "dfs", "dijkstra", "astar", "flood_fill", "regions",
    "topo_sort",
    "gcd", "lcm", "egcd", "mod_inv", "crt", "shoelace", "lattice_points", "LatticePoints",
    "binary_search", "find_cycle", "nth_state", "memoize", "combinations", "permutations",
    "Viz", "viz_pos",
]
