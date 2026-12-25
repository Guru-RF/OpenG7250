"""T-B10-44 and the other primed rows (count of dedd9601): inside a transmission the first key-on is the element's
mark start (cw.log, else key.log), not rf.log's next key 1, which on the emulator is the next transmission's (1091 ms
after the press). Not primed: the start of the A3.9a key sequence from rf.log, as before. Fakes, no network.
MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST."""
import unittest

from testbench import core, t_cw

P, M0 = 1_000_000, 1_002_000  # the press; the first mark 2 ms after it
PERIOD = 120_000  # 20 wpm, weight 50: 60 ms mark, 60 ms space


class FakeLog:
    from_cw = True

    def __init__(self):
        self.marks = [(M0 + k * PERIOD, M0 + k * PERIOD + 60_000) for k in range(5)]

    def edge(self, i):
        return (P, P + 500_000)[i]

    def key_on(self, after):
        return P + 1_091_000  # rf.log's next key 1: the next transmission's

    def mark_lens(self):
        return [60_000.0] * 5

    def space_lens(self):
        return [60_000.0] * 4


class FakeCw:
    speed, weight = 20, 50

    def __init__(self, prime):
        self.prime = prime

    def idle(self, s):
        pass

    def play(self, sched, end_ms):
        return FakeLog()


def first_key_on(prime):
    ctx = core.Ctx({"kind": "emulator", "radio": {"ip": "x"}, "fixtures": []})
    t_cw.repeated(ctx, FakeCw(prime), "W 50", t_cw.DOT, 500, dash=False)
    return [c for c in ctx.checks if "first key-on" in c["name"]]


class KeyOnInside(unittest.TestCase):
    def test_primed_from_the_mark(self):
        (c,) = first_key_on(True)
        self.assertTrue(c["ok"], c)
        self.assertIn("inside a transmission: the element's start, cw.log", c["name"])
        self.assertIn("2.00 ms", c["detail"])

    def test_not_primed_from_rf_log(self):
        (c,) = first_key_on(False)
        self.assertFalse(c["ok"], c)
        self.assertIn("to the start of the key sequence", c["name"])


if __name__ == "__main__":
    unittest.main()
