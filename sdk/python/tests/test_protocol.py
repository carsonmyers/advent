"""Protocol-layer tests: exact wire strings, invocation parsing, gating, verbosity-2 shadows,
patch coalescing, exit codes and kit instrumentation.

Run from the repo root: ``python -m unittest discover -s sdk/python/tests``.
"""

import io
import json
import os
import sys
import unittest

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))

import adv  # noqa: E402
from adv import Ctx, Invocation, InvocationError, kit, layout, parse_invocation, run_with  # noqa: E402
from adv._emit import Emitter  # noqa: E402


def run_lines(part1, part2=None, text="", **inv):
    inv.setdefault("format", "ndjson")
    out, err = io.StringIO(), io.StringIO()
    code = run_with(Invocation(**inv), text, part1, part2, out, err)
    return code, out.getvalue().splitlines(), err.getvalue()


def msgs(lines):
    return [json.loads(ln) for ln in lines]


def kinds(lines):
    return [m["$adv"] for m in msgs(lines)]


class FakeClock:
    def __init__(self):
        self.t = 0.0

    def __call__(self):
        return self.t


def ctx_at(verbosity, ndjson=True):
    out = io.StringIO()
    em = Emitter(verbosity, ndjson, out, io.StringIO(), clock=FakeClock())
    inv = Invocation(verbosity=verbosity, format="ndjson" if ndjson else "plain")
    return Ctx(inv, em), out


class WireTest(unittest.TestCase):
    def test_answer_and_hello(self):
        code, lines, _ = run_lines(lambda i, c: 7)
        self.assertEqual(code, 0)
        self.assertEqual(lines, ['{"$adv":"hello","protocol":1,"sdk":"python/0.1.0"}',
                                 '{"$adv":"answer","value":"7"}'])

    def test_str_result(self):
        _, lines, _ = run_lines(lambda i, c: "abé")
        self.assertEqual(lines[-1], '{"$adv":"answer","value":"abé"}')

    def test_messages(self):
        def p(i, c):
            c.log("a", 1)
            c.warn("w")
            c.progress(1, 2, "x")
            c.value("n", [1, 2])
            c.frame()
            c.frame("f")
            c.frame(lambda: "lazy")
            c.layout(layout.row("a", layout.column("b", "c", weights=[2, 1])))
            return 1
        _, lines, _ = run_lines(p, verbosity=2)
        self.assertEqual(lines[1:-1], [
            '{"$adv":"log","level":"info","msg":"a 1"}',
            '{"$adv":"log","level":"warn","msg":"w"}',
            '{"$adv":"progress","done":1,"total":2,"label":"x"}',
            '{"$adv":"value","name":"n","value":[1,2]}',
            '{"$adv":"frame"}',
            '{"$adv":"frame","label":"f"}',
            '{"$adv":"frame","label":"lazy"}',
            '{"$adv":"layout","root":{"split":"h","children":[{"view":"a"},{"split":"v",'
            '"children":[{"view":"b"},{"view":"c"}],"weights":[2.0,1.0]}]}}',
        ])

    def test_plain_mode(self):
        def p(i, c):
            c.log("to stderr")
            c.grid("g", ["ab"]).set(0, 0, "x")
            c.frame("f")
            return 42
        code, lines, err = run_lines(p, format="plain", verbosity=3)
        self.assertEqual(code, 0)
        self.assertEqual(lines, ["42"])
        self.assertEqual(err, "to stderr\n")

    def test_view_declaration_is_lazy(self):
        def p(i, c):
            c.grid("m", ["#.", ".#"]).title("Map").palette({"#": "#666666"})
            c.log("x")
            return 0
        _, lines, _ = run_lines(p, verbosity=2)
        self.assertEqual(lines[1:4], [
            '{"$adv":"view","id":"m","kind":"grid","title":"Map","props":{"palette":{"#":"#666666"}}}',
            '{"$adv":"snapshot","id":"m","data":{"rows":["#.",".#"]}}',
            '{"$adv":"log","level":"info","msg":"x"}',
        ])

    def test_grid_cells_when_not_single_chars(self):
        c, out = ctx_at(2)
        c.grid("g", [[1, 10], [2, 3]])
        c.frame()
        self.assertIn('{"$adv":"snapshot","id":"g","data":{"cells":[["1","10"],["2","3"]]}}',
                      out.getvalue().splitlines())


class InvocationTest(unittest.TestCase):
    def test_roundtrip(self):
        inv = Invocation("aoc", 2025, 3, 2, 2, "ndjson", "sample")
        self.assertEqual(parse_invocation(inv.to_args(), lambda k: None), inv)

    def test_env_fallback_equals_and_unknown(self):
        env = {"ADV_YEAR": "2024", "ADV_PART": "2"}.get
        inv = parse_invocation(["--day=7", "--unknown", "x"], env)
        self.assertEqual((inv.year, inv.day, inv.part, inv.verbosity), (2024, 7, 2, 0))
        self.assertEqual((inv.format, inv.event, inv.input), ("plain", "aoc", "real"))

    def test_defaults_for_manual_runs(self):
        inv = parse_invocation(["--part", "2"], lambda k: None)
        self.assertEqual((inv.year, inv.day, inv.part), (0, 0, 2))

    def test_flags_win_and_last_wins(self):
        env = {"ADV_PART": "1", "ADV_VERBOSITY": "3"}.get
        inv = parse_invocation(["--part", "1", "--part=2", "--verbosity", "1"], env)
        self.assertEqual((inv.part, inv.verbosity), (2, 1))

    def test_trailing_flag_is_absent(self):
        inv = parse_invocation(["--part"], {"ADV_PART": "2"}.get)
        self.assertEqual(inv.part, 2)

    def test_errors(self):
        for args in (["--year", "x"], ["--format", "json"], ["--input", "x"], ["--part", "-1"],
                     ["--part", "300"]):
            with self.assertRaises(InvocationError):
                parse_invocation(args, lambda k: None)
        try:
            parse_invocation(["--year", "x"], lambda k: None)
        except InvocationError as e:
            self.assertEqual(e.flag, "year")


class GatingTest(unittest.TestCase):
    def exercise(self, c):
        c.log("l")
        c.progress(1)
        c.value("v", 1)
        g = c.grid("g", ["..."])
        g.set(0, 0, "#")
        g.highlight([(1, 0)], "path")
        c.frame("f")
        g.set(1, 0, "#")

    def kinds_at(self, v):
        c, out = ctx_at(v)
        self.exercise(c)
        c.emitter.finish()
        return [json.loads(ln)["$adv"] for ln in out.getvalue().splitlines()]

    def test_levels(self):
        self.assertEqual(self.kinds_at(0), [])
        self.assertEqual(self.kinds_at(1), ["log", "progress", "value"])
        self.assertEqual(self.kinds_at(2), ["log", "progress", "value", "view", "snapshot",
                                            "snapshot", "patch", "frame", "snapshot", "patch"])
        self.assertEqual(self.kinds_at(3), ["log", "progress", "value", "view", "snapshot",
                                            "patch", "frame", "patch"])

    def test_null_view_below_2(self):
        c, out = ctx_at(1)
        for v in (c.grid("g", ["."]), c.array("a"), c.map("m"), c.tree("t"), c.graph("gr"),
                  c.code("c", ["x"]), c.memory("mem"), c.series("s"), c.text("t2"),
                  c.custom("asm", "k")):
            self.assertIs(v, adv.NULL_VIEW)
            self.assertFalse(v.enabled)
        g = c.grid("g", ["."]).title("x").palette({})
        g.set(0, 0, "#")
        g.highlight([(0, 0)], "path")
        c.map("m")["k"] = 1
        self.assertEqual(out.getvalue(), "")

    def test_progress_throttle(self):
        c, out = ctx_at(1)
        clock = c.emitter.clock
        c.progress(1, 10)
        c.progress(2, 10)  # suppressed (same instant)
        clock.t = 1.0
        c.progress(3, 10)
        c.progress(4, 10)  # suppressed, delivered at finish
        c.progress(10, 10)  # done >= total always goes out
        c.progress(5)  # suppressed, pending
        c.emitter.finish()
        done = [json.loads(ln)["done"] for ln in out.getvalue().splitlines()]
        self.assertEqual(done, [1, 3, 10, 5])


class Verbosity2Test(unittest.TestCase):
    def test_sticky_highlights_resent_after_snapshot(self):
        c, out = ctx_at(2)
        g = c.grid("m", ["...", "..."])
        g.highlight([(0, 0), (1, 0)], "frontier")
        g.marker(2, 1, "G", style="good")
        c.frame("1")
        g.set(2, 0, "#")
        c.frame("2")
        lines = out.getvalue().splitlines()
        self.assertEqual(lines, [
            '{"$adv":"view","id":"m","kind":"grid"}',
            '{"$adv":"snapshot","id":"m","data":{"rows":["...","..."]}}',
            '{"$adv":"patch","id":"m","ops":[{"op":"clear_highlight"},{"op":"clear_markers"},'
            '{"op":"highlight","cells":[[0,0],[1,0]],"style":"frontier"},'
            '{"op":"marker","x":2,"y":1,"label":"G","style":"good"}]}',
            '{"$adv":"frame","label":"1"}',
            '{"$adv":"snapshot","id":"m","data":{"rows":["..#","..."]}}',
            '{"$adv":"patch","id":"m","ops":[{"op":"highlight","cells":[[0,0],[1,0]],"style":"frontier"},'
            '{"op":"marker","x":2,"y":1,"label":"G","style":"good"}]}',
            '{"$adv":"frame","label":"2"}',
        ])

    def test_latest_style_wins_and_clear(self):
        c, out = ctx_at(2)
        g = c.grid("m", ["..."])
        c.frame()
        g.highlight([(0, 0), (1, 0)], "frontier")
        g.highlight([(0, 0)], "visited")
        g.clear_highlight("frontier")
        c.frame()
        self.assertIn('{"$adv":"patch","id":"m","ops":[{"op":"clear_highlight"},{"op":"clear_markers"},'
                      '{"op":"highlight","cells":[[0,0]],"style":"visited"}]}',
                      out.getvalue().splitlines())

    def test_unchanged_views_not_resent(self):
        c, out = ctx_at(2)
        c.array("a", [1, 2])
        c.frame()
        c.frame()
        self.assertEqual(kinds(out.getvalue().splitlines()), ["view", "snapshot", "frame", "frame"])

    def test_view_kinds_mirror(self):
        c, out = ctx_at(2)
        a = c.array("a", [1, 2, 3])
        m = c.map("m", {"x": 1}).sorted()
        t = c.tree("t")
        gr = c.graph("g").directed()
        code = c.code("c", ["inc a", "jmp 0"])
        mem = c.memory("mem", [0, 0], base=10).radix(16)
        s = c.series("s")
        tx = c.text("tx", "hi")
        c.frame()
        out.truncate(0)
        out.seek(0)
        a.swap(0, 2)
        a.pointer("lo", 1)
        a.push(4)
        m["y"] = 2
        m.delete("x")
        t.add_node("r", "root")
        t.add_node("a", "A", parent="r")
        t.add_node("b", "B", parent="a")
        t.remove("a")
        gr.add_node("x")
        gr.add_node("y", "Y")
        gr.add_edge("x", "y")
        gr.remove_node("y")
        code.pc(1)
        code.annotate(0, "a=1")
        mem.set(8, 5)
        s.push("p", 1)
        s.push("p", 2.5)
        tx.append("!")
        c.frame()
        snaps = {m_["id"]: m_["data"] for m_ in msgs(out.getvalue().splitlines()) if m_["$adv"] == "snapshot"}
        self.assertEqual(snaps["a"], {"items": [3, 2, 1, 4]})
        self.assertEqual(snaps["m"], {"entries": [["y", 2]]})
        self.assertEqual(snaps["t"], {"nodes": [{"id": "r", "label": "root"}]})
        self.assertEqual(snaps["g"], {"nodes": [{"id": "x"}], "edges": []})
        self.assertEqual(snaps["c"], {"lines": ["inc a", "jmp 0"], "pc": 1})
        self.assertEqual(snaps["mem"], {"cells": [5, 0, 0, 0], "base": 8})
        self.assertEqual(snaps["s"], {"series": {"p": [1.0, 2.5]}})
        self.assertEqual(snaps["tx"], {"text": "hi!"})
        lines = out.getvalue().splitlines()
        self.assertIn('{"$adv":"patch","id":"a","ops":[{"op":"pointer","name":"lo","i":1}]}', lines)
        self.assertIn('{"$adv":"patch","id":"c","ops":[{"op":"annotate","line":0,"text":"a=1"}]}', lines)

    def test_custom_ops_queued_per_frame(self):
        c, out = ctx_at(2)
        v = c.custom("asm", "vm", {"w": 1}, data={"pc": 0})
        v.op({"op": "step"})
        v.op({"op": "step"})
        c.frame()
        self.assertEqual(out.getvalue().splitlines(), [
            '{"$adv":"view","id":"vm","kind":"asm","props":{"w":1}}',
            '{"$adv":"snapshot","id":"vm","data":{"pc":0}}',
            '{"$adv":"patch","id":"vm","ops":[{"op":"step"},{"op":"step"}]}',
            '{"$adv":"frame"}',
        ])

    def test_final_state_flushed_before_answer(self):
        def p(i, c):
            g = c.grid("g", ["."])
            c.frame()
            g.set(0, 0, "#")
            return 1
        _, lines, _ = run_lines(p, verbosity=2)
        self.assertEqual(kinds(lines), ["hello", "view", "snapshot", "frame", "snapshot", "answer"])


class Verbosity3Test(unittest.TestCase):
    def test_coalescing(self):
        c, out = ctx_at(3)
        g = c.grid("g", ["..."])
        a = c.array("a", [0])
        g.set(0, 0, "#")
        g.set((1, 0), "#")
        a.set(0, 1)
        g.highlight([kit.Point(2, 0)], "path")
        g.clear_highlight()
        c.frame()
        self.assertEqual(out.getvalue().splitlines()[4:], [
            '{"$adv":"patch","id":"g","ops":[{"op":"set","x":0,"y":0,"v":"#"},{"op":"set","x":1,"y":0,"v":"#"}]}',
            '{"$adv":"patch","id":"a","ops":[{"op":"set","i":0,"v":1}]}',
            '{"$adv":"patch","id":"g","ops":[{"op":"highlight","cells":[[2,0]],"style":"path"},'
            '{"op":"clear_highlight"}]}',
            '{"$adv":"frame"}',
        ])

    def test_line_cap(self):
        c, out = ctx_at(3)
        g = c.grid("g", ["." * 3000])
        for x in range(3000):
            g.set(x, 0, "#")
        c.emitter.finish()
        patches = [m for m in msgs(out.getvalue().splitlines()) if m["$adv"] == "patch"]
        self.assertEqual([len(p["ops"]) for p in patches], [1024, 1024, 952])

    def test_snapshot_at_v3_is_immediate(self):
        c, out = ctx_at(3)
        a = c.array("a", [1])
        c.log("x")
        a.snapshot([5, 6])
        self.assertEqual(out.getvalue().splitlines()[-1], '{"$adv":"snapshot","id":"a","data":{"items":[5,6]}}')


class ExitCodeTest(unittest.TestCase):
    def test_not_implemented(self):
        def p(i, c):
            raise NotImplementedError
        code, lines, _ = run_lines(lambda i, c: 1, p, part=2)
        self.assertEqual(code, 3)
        self.assertTrue(msgs(lines)[-1]["msg"].startswith("part 2 is not implemented yet"))
        self.assertEqual(run_lines(lambda i, c: NotImplemented)[0], 3)
        self.assertEqual(run_lines(lambda i, c: 1, None, part=2)[0], 3)

    def test_exception(self):
        def p(i, c):
            raise ValueError("boom")
        code, lines, err = run_lines(p)
        self.assertEqual(code, 1)
        m = msgs(lines)[-1]
        self.assertEqual(m["$adv"], "error")
        self.assertTrue(m["msg"].startswith("part 1 raised ValueError: boom (at test_protocol.py:"))
        self.assertIn("Traceback", err)

    def test_none_and_unknown_part(self):
        self.assertEqual(run_lines(lambda i, c: None)[0], 1)
        code, lines, _ = run_lines(lambda i, c: 1, part=3)
        self.assertEqual(code, 2)
        self.assertEqual(lines[-1], '{"$adv":"error","msg":"unknown part 3 (expected 1 or 2)"}')

    def test_input_methods(self):
        code, lines, _ = run_lines(lambda i, c: sum(i.ints()) + len(i.lines()), text="1 2\r\n-3\n")
        self.assertEqual((code, lines[-1]), (0, '{"$adv":"answer","value":"2"}'))


class KitInstrumentationTest(unittest.TestCase):
    def test_grid_show_autopatch(self):
        c, out = ctx_at(3)
        g = kit.grid("ab\ncd\n")
        g.show(c, "map", title="Map")
        g[1, 1] = "#"
        g.set(0, 0, "x")
        c.frame()
        self.assertEqual(out.getvalue().splitlines(), [
            '{"$adv":"view","id":"map","kind":"grid","title":"Map"}',
            '{"$adv":"snapshot","id":"map","data":{"rows":["ab","cd"]}}',
            '{"$adv":"patch","id":"map","ops":[{"op":"set","x":1,"y":1,"v":"#"},{"op":"set","x":0,"y":0,"v":"x"}]}',
            '{"$adv":"frame"}',
        ])

    def test_grid_show_inert_below_2(self):
        c, out = ctx_at(1)
        g = kit.grid("ab\n")
        self.assertIs(g.show(c, "map"), adv.NULL_VIEW)
        self.assertIsNone(g.view)
        g[0, 0] = "#"
        self.assertEqual(out.getvalue(), "")

    def test_bfs_viz_frames(self):
        c, out = ctx_at(2)
        g = kit.grid("S..\n.#.\n..E\n")
        g.show(c, "map")
        start, goal = g.find("S"), g.find("E")
        r = kit.bfs(start, lambda p: [q for q in g.neighbors4(p) if g[q] != "#"], goal, viz=(c, "map"))
        self.assertEqual(r.goal_dist, 4)
        frames = [m.get("label") for m in msgs(out.getvalue().splitlines()) if m["$adv"] == "frame"]
        self.assertEqual(frames, ["bfs depth 0", "bfs depth 1", "bfs depth 2", "bfs depth 3",
                                  "bfs depth 4", "path"])
        last_patch = [m for m in msgs(out.getvalue().splitlines()) if m["$adv"] == "patch"][-1]
        styles = {op.get("style") for op in last_patch["ops"]}
        self.assertIn("path", styles)

    def test_dijkstra_viz_every(self):
        c, out = ctx_at(2)
        g = kit.digit_grid("19\n11\n")
        g.show(c, "map")
        r = kit.dijkstra((0, 0), lambda p: [(q, g[q]) for q in g.neighbors4(p)], (1, 1),
                         viz=kit.Viz(c, "map", every=2))
        self.assertEqual(r.goal_dist, 2)
        frames = [m.get("label") for m in msgs(out.getvalue().splitlines()) if m["$adv"] == "frame"]
        self.assertEqual(frames, ["pop 2", "path"])

    def test_viz_off_below_2(self):
        c, out = ctx_at(1)
        r = kit.bfs(0, lambda n: [n + 1] if n < 5 else [], 5, viz=(c, "map"))
        self.assertEqual(r.path, [0, 1, 2, 3, 4, 5])
        self.assertEqual(out.getvalue(), "")


class KitExtrasTest(unittest.TestCase):
    def test_memoize_deep_recursion(self):
        import threading
        res = []

        @kit.memoize
        def f(n):
            return 0 if n == 0 else 1 + f(n - 1)

        def go():
            old = sys.getrecursionlimit()
            sys.setrecursionlimit(100_000)
            try:
                res.append(f(20_000))
            finally:
                sys.setrecursionlimit(old)
        t = threading.Thread(target=go)
        t.start()
        t.join()
        self.assertEqual(res, [20_000])
        f.cache_clear()

    def test_point_and_dir(self):
        p = kit.Point(1, 2)
        self.assertEqual(p + (1, 1), (2, 3))
        self.assertEqual(p * 2, kit.Point(2, 4))
        self.assertEqual(p.step(kit.Dir.N, 2), (1, 0))
        self.assertTrue(kit.Point(5, 0) < kit.Point(0, 1))
        self.assertEqual(json.dumps(p), "[1, 2]")
        self.assertEqual(kit.Dir.from_char("<").turn_right(), kit.Dir.N)

    def test_parse_named_and_errors(self):
        self.assertEqual(kit.parse("{a:d}-{b:w}", "3-x"), {"a": 3, "b": "x"})
        with self.assertRaises(kit.PatternError):
            kit.parse("{a:d} {:d}", "1 2")

    def test_interval_set_and_counter(self):
        s = kit.IntervalSet([(1, 3), (5, 6)])
        s.add(4, 4)
        self.assertEqual([iv.as_tuple() for iv in s], [(1, 6)])
        self.assertTrue(5 in s and 7 not in s)
        c = kit.Counter("bba")
        c.add("a", 1)
        self.assertEqual(c.most_common(), [("a", 2), ("b", 2)])
        self.assertEqual(c.get("z"), 0)


if __name__ == "__main__":
    unittest.main()
