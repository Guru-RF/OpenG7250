"""T-B11-18 under spec 19d16964: T-B6-09's GET_STATS edge rule over the counter windows, and the stop and restart
that raises neither counter and sets no byte 30 bit [0]. No network. MIT, Copyright (c) 2026 Joeri Van Dooren
(Guru-RF) and ON8ST."""
import struct
import unittest
from unittest import mock

from testbench import core, p2, t_rx_loss as R


def ddc0(*seqs):
    return [(p2.PORT_DDC0, struct.pack(">I", n) + bytes(4), 0.0) for n in seqs]


def status(flag):
    return [(p2.PORT_DDC, bytes(30) + bytes([flag]) + bytes(29), 0.0)]


class Brackets(unittest.TestCase):
    def test_brackets_hold_the_answer_drains_and_one_period(self):
        class W:
            def __init__(self):
                self.drains = [ddc0(1), ddc0(10, 11), ddc0(30, 31, 32)]

            def recv(self, s, port=None):
                return self.drains.pop(0)
        vals = iter([{"rx_lost": 0, "rx_late": 0}] * 2)
        with mock.patch.object(R, "counters", lambda ctx: next(vals)):
            c0, c1, got, br = R.counted_window_b(None, W(), lambda: ddc0(12, 13, 20, 21))
        self.assertEqual(br, [(0, 3), (6, 10)], "2 queued at the first answer + 1; body 4; 3 queued at the second + 1")


class EdgeJudged(unittest.TestCase):
    br = [(0, 3), (8, 12)]

    def test_inside_exactly(self):
        self.assertTrue(R.edge_judged(5, [(5, 5)], self.br)[0])
        self.assertFalse(R.edge_judged(4, [(5, 5)], self.br)[0])

    def test_an_edge_skip_counts_in_either_window(self):
        for dl in (5, 12):  # 7 at the first bracket's edge: in this window or the one before
            self.assertTrue(R.edge_judged(dl, [(2, 7), (5, 5)], self.br)[0], dl)
        self.assertFalse(R.edge_judged(9, [(2, 7), (5, 5)], self.br)[0])
        ok, detail = R.edge_judged(12, [(2, 7), (5, 5), (9, 3)], self.br)
        self.assertTrue(ok)
        self.assertIn("10 in 2 skips at a GET_STATS edge", detail)

    def test_the_packet_one_period_after_the_answer_is_an_edge(self):
        # the skip after index 3 (the first packet past the drain, inside the bracket's one period): an edge
        self.assertTrue(R.edge_judged(0, [(3, 4)], self.br)[0])
        self.assertFalse(R.edge_judged(0, [(4, 4)], self.br)[0], "one packet later: inside, counted")


class Marked(unittest.TestCase):
    def test_skips_with_their_mark_and_index(self):
        got = ddc0(1, 2, 6) + status(0) + ddc0(7, 12) + status(1) + ddc0(13, 15)
        self.assertEqual(R.skips_marked(got), [(2, 3, False), (4, 4, True), (6, 1, None)])  # eab90671: none after


class H:
    """A session: DDC0 numbers per recv_alive call, status packets with the bit where flagged."""

    def __init__(self, script):
        self.script, self.sent = list(script), []

    def recv_alive(self, s, port=None):
        return self.script.pop(0) if self.script else []

    def recv(self, s, port=None):
        return []

    def send(self, port, data):
        self.sent.append((port, data[7]))


class StopRestart(unittest.TestCase):
    def go(self, after, stats):
        ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
        h = H([ddc0(1, 2) + status(0), ddc0(3), after, ddc0(60, 61) + status(0)])
        vals = iter(stats)
        with mock.patch.object(R, "counters", lambda c: next(vals)):
            R.stop_restart(ctx, h, 96)
        self.assertEqual(h.sent, [(p2.PORT_DDC, 0), (p2.PORT_DDC, 1)], "byte 7 bit [0] cleared, then set")
        return ctx

    def test_neither_counter_and_no_bit(self):
        ctx = self.go(ddc0(4, 5) + status(0), [{"rx_lost": 0, "rx_late": 0}] * 2)
        self.assertEqual([c["ok"] for c in ctx.checks], [True, True, True], ctx.checks)

    def test_a_late_read_at_the_restart_fails(self):
        ctx = self.go(ddc0(4, 5) + status(1), [{"rx_lost": 0, "rx_late": 0}, {"rx_lost": 0, "rx_late": 1}])
        self.assertEqual([c["ok"] for c in ctx.checks], [False, False, True], ctx.checks)

    def test_the_restarts_skip_unflagged_counts_0(self):  # 3 -> 40: the stop's planned discard, no bit
        ctx = self.go(ddc0(4, 5) + status(0), [{"rx_lost": 0, "rx_late": 0}, {"rx_lost": 36, "rx_late": 0}])
        self.assertFalse(ctx.checks[0]["ok"], "rx_lost raised with no skip")

    def test_gate_367_a_skip_across_the_stop_without_the_bit_fails(self):
        ctx = self.go(ddc0(40, 41) + status(0), [{"rx_lost": 0, "rx_late": 0}] * 2)
        self.assertEqual([c["ok"] for c in ctx.checks], [True, True, False], ctx.checks)
        self.assertIn("last before the restart [3], first after [40]", ctx.checks[2]["detail"])



class SessionEndEab90671(unittest.TestCase):
    """spec eab90671: a skip with no status packet after it is counted without the mark: either way in rx_lost."""

    def test_either_counts_or_not(self):
        br = [(0, 1), (10, 11)]
        self.assertTrue(R.edge_judged(4, [(5, 4)], br, [(12, 1)])[0])
        self.assertTrue(R.edge_judged(5, [(5, 4)], br, [(12, 1)])[0])
        self.assertFalse(R.edge_judged(6, [(5, 4)], br, [(12, 1)])[0])
        self.assertIn("1 of them with no status packet after them", R.edge_judged(5, [(5, 4)], br, [(12, 1)])[1])


if __name__ == "__main__":
    unittest.main()
