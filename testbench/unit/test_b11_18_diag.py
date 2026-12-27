"""T-B11-18's diagnostics (openg7250, 27 Dec): a case whose rx_late or rx_lost rose past what it forced gets the
hw.trace drdy_late entries and EXTI IMR1 writes in its window, as information only. No network. MIT, Copyright (c)
2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import json
import os
import tempfile
import unittest

from testbench import core, t_rx_loss as R


def ctx():
    return core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})


class Diag(unittest.TestCase):
    def test_no_excess_no_line(self):
        c = ctx()
        R.note_excess(c, "case", 0, 10, {"rx_lost": 5, "rx_late": 3}, {"rx_lost": 5, "rx_late": 3})
        R.diag_lines(c)
        self.assertEqual(c.checks, [])

    def test_excess_read_by_cause(self):
        c = ctx()
        ev = [dict(seq=79, t_us=500, kind="drdy_late", edge_t_us=476.8, delay_us=23.2, edges_missed=1,
                   pc_edge="0x08041324", pc_read="0x0805DF1C"),  # emu's example's fields
              dict(seq=80, t_us=700, kind="drdy_late", edge_t_us=660.0, delay_us=40.0, edges_missed=0),
              dict(seq=81, t_us=5000, kind="drdy_late", edge_t_us=4990, delay_us=10, edges_missed=0)]  # outside
        with tempfile.TemporaryDirectory() as d:
            f = os.path.join(d, "t.jsonl")
            with open(f, "w") as fh:
                fh.write("\n".join(json.dumps(e) for e in ev))
            c.trace_file = f
            R.note_excess(c, "3 forced late reads", 0, 1000, {"rx_lost": 9, "rx_late": 4}, {"rx_lost": 9, "rx_late": 3})
            R.diag_lines(c)
        k = c.checks[-1]
        self.assertTrue(k["ok"] and "information (not judged)" in k["name"])
        self.assertIn("'rx_late': (4, 3)", k["detail"])
        self.assertIn("2 drdy_late in the window", k["detail"])
        self.assertIn("1 edges missed", k["detail"])
        self.assertIn("edge_t_us 476.8, delay_us 23.2, edges_missed 1, pc_edge 0x08041324, pc_read 0x0805DF1C",
                      k["detail"])
        self.assertNotIn("IMR1", k["detail"])

    def test_without_trace_named(self):
        c = ctx()
        R.note_excess(c, "overrun", None, None, {"rx_lost": 12, "rx_late": 0}, {"rx_lost": 10, "rx_late": 0})
        R.diag_lines(c)
        self.assertIn("no hw.trace", c.checks[-1]["detail"])



class ConsoleOverlap(unittest.TestCase):
    """openg7250, 27 Dec: beside each drdy_late, whether a console line's output lies within 1 ms before it, and its
    kind (net: load, other): console::pump's cause across rows (T-B11-18, T-B10-55)."""

    SPANS = [(100.0, 400.0, "net: load"), (1_500.0, 1_600.0, "other"), (3_000.0, 3_100.0, "other")]

    def test_a_load_line_just_before(self):
        self.assertEqual(R.console_overlap({"edge_t_us": 476.8}, self.SPANS), "console: net: load (output to 77 us before)")

    def test_being_output(self):
        self.assertEqual(R.console_overlap({"edge_t_us": 1_550}, self.SPANS), "console: other (being output)")

    def test_none_within_1_ms(self):
        self.assertEqual(R.console_overlap({"edge_t_us": 4_200}, self.SPANS), "console: none within 1 ms")
        self.assertEqual(R.console_overlap({"edge_t_us": 4_101}, self.SPANS), "console: none within 1 ms")
        self.assertEqual(R.console_overlap({"edge_t_us": 4_100}, self.SPANS), "console: other (output to 1000 us before)")

    def test_no_console_log(self):
        self.assertEqual(R.console_overlap({"edge_t_us": 476.8}, None), "")
        self.assertIn("no console.log here", R.late_with_console([{"t_us": 500, "edge_t_us": 476.8}], None))

    def test_counts_per_kind(self):
        late = [{"t_us": 500, "edge_t_us": 476.8}, {"t_us": 1_560, "edge_t_us": 1_550}, {"t_us": 9_000, "edge_t_us": 8_990}]
        d = R.late_with_console(late, self.SPANS)
        self.assertIn("{'net: load': 1, 'other': 1, 'none': 1} (of 3)", d)

    def test_spans_from_console_log(self):
        c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": ["console.log"], "usart1_timed": True})
        lines = [{"t_us": 1_000, "line": "net: load rx=1 tx=2", "boot": 1}, {"t_us": 9_000, "line": "x", "boot": 2},
                 {"t_us": 2_000, "t_first_us": 1_800, "line": "hello", "boot": 2}]
        from unittest import mock
        with mock.patch("testbench.t_emu_measure.console_all", lambda ctx: lines):
            sp = R.console_spans(c)
        self.assertEqual(sp, [(9_000 - 3 * 86.8, 9_000.0, "other"), (1_800.0, 2_000.0, "other")])

    def test_drdy_late_info_t_b10_55(self):
        c = ctx()
        ev = [dict(seq=1, t_us=500, kind="drdy_late", edge_t_us=476.8, delay_us=23.2, edges_missed=0)]
        with tempfile.TemporaryDirectory() as d:
            f = os.path.join(d, "t.jsonl")
            with open(f, "w") as fh:
                fh.write("\n".join(json.dumps(e) for e in ev))
            c.trace_file = f
            R.drdy_late_info(c, "T-B10-55: the late sample-ready services over the row")
        k = c.checks[-1]
        self.assertTrue(k["ok"] and "1 drdy_late in hw.trace" in k["name"], k)
        self.assertIn("no console.log here", k["detail"])


if __name__ == "__main__":
    unittest.main()
