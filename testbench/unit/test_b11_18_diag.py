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


if __name__ == "__main__":
    unittest.main()
