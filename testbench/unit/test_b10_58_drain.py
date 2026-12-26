"""T-B10-58's drain on the emulator (drain_emu) against a fake whose fixture calls cost radio time: no drain under
5 ms, the restart timed from the stop's own radio time (no level read inside the pause), the start call's cost learned,
and a gap longer than the level at the stop named as the bench's. No network. MIT, Copyright (c) 2026 Joeri Van Dooren
(Guru-RF) and ON8ST."""
import unittest
from unittest import mock

from testbench import core, t_0142 as Z


class Bench:
    """A radio clock in us; every fixture call costs cost_us of radio time after its reply, time.wait its us too."""

    def __init__(self, cost_us: int, clock: bool = True):
        fx = ["duc.feed", "time.wait"] + (["hw.observe"] if clock else [])
        self.c = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": fx})
        self.t, self.cost, self.calls = 1_000_000, cost_us, []
        self.c.fixture = self.fixture
        h = mock.MagicMock()
        h.port = 48800
        self.feed = Z.DucGapFeed(self.c, h, 0.05)

    def fixture(self, op, **a):
        self.calls.append((op, a))
        if op == "time.wait":
            self.t += a["us"]
        r = {"t_us": self.t}
        if op == "duc.feed" and a.get("stop"):
            r["last_seq"] = 466
        self.t += self.cost
        return r

    def drain(self, levels):
        it = iter(levels)
        with self.feed:
            self.feed.gaps.clear()
            got = Z.drain_emu(self.c, mock.MagicMock(), self.feed, level=lambda: next(it))
        return got

    def waits(self):
        return [a["us"] for op, a in self.calls if op == "time.wait"]


class Drain(unittest.TestCase):
    def test_no_drain_under_5_ms(self):
        b = Bench(2_000)
        self.assertEqual(b.drain([4.99]), 4.99)
        self.assertEqual(b.feed.gaps, [])
        self.assertEqual(b.waits(), [])

    def test_restart_from_the_stop_time_within_the_level(self):
        b = Bench(2_000)  # calls of 2 ms of radio time each
        b.drain([8.0, 3.0])
        self.assertEqual(len(b.feed.gaps), 1)
        self.assertLessEqual(b.feed.gaps[0], 8_000, "the feed back before the FIFO ran dry")
        self.assertAlmostEqual(b.feed.gaps[0], 5_000, delta=2_000)
        self.assertFalse(b.c.notes)

    def test_the_start_cost_learned_and_taken_off(self):
        b = Bench(2_000)
        b.drain([60.0, 60.0, 3.0])  # two drains from 60 ms: the second knows the start call's 2 ms
        self.assertEqual(b.feed.start_cost_us, 4_000, "hw.observe's, time.wait's and the start's own 2 ms after the read")
        self.assertAlmostEqual(b.feed.gaps[1], 57_000, delta=500)
        self.assertLess(b.waits()[1], b.waits()[0])

    def test_a_dry_run_named_the_benchs(self):
        b = Bench(20_000)  # the calls alone outlast an 8 ms level
        b.drain([8.0, 3.0])
        self.assertEqual(b.waits(), [], "nothing left to wait")
        self.assertTrue(any("ran the DUC FIFO dry" in n and "not the image's" in n for n in b.c.notes), b.c.notes)

    def test_no_level_read_inside_the_pause(self):
        b = Bench(2_000)
        reads = []
        levels = iter([8.0, 3.0])

        def level():
            reads.append(b.t)
            return next(levels)
        with b.feed:
            Z.drain_emu(b.c, mock.MagicMock(), b.feed, level=level)
        self.assertEqual(len(reads), 2, "one read before the stop, one after the restart")

    def test_without_hw_observe_the_chain_cost_learned(self):
        b = Bench(2_000, clock=False)
        b.drain([10.0, 10.0, 3.0])
        w = b.waits()
        self.assertEqual(w[0], 7_000)
        self.assertEqual(b.feed.chain_cost_us, 4_000, "the stop's and the time.wait's own 2 ms each")
        self.assertEqual(w[1], 3_000)

    def test_a_long_drain_by_the_watch_then_from_a_fresh_read(self):
        b = Bench(2_000)
        w = mock.MagicMock()
        levels = iter([200.0, 63.5, 3.0])
        with b.feed:
            Z.drain_emu(b.c, w, b.feed, level=lambda: next(levels))
        self.assertAlmostEqual(w.run.call_args_list[0].args[0], (200 - 3 - 60) / 1000)
        self.assertAlmostEqual(b.waits()[0], 60_500 - 2_000 - 2_000, delta=10)  # the stop's cost too (gate 353 N1)


if __name__ == "__main__":
    unittest.main()
